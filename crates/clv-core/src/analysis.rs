//! Disk space analysis (phase 1).
//!
//! One bounded walk of a directory tree, measured once, then navigated by
//! drill-down. Deliberately **no treemap**: the list + share bar + breadcrumb
//! carries the same information for a "near-technical" user at a fraction of
//! the cost (the plan document explains the trade-off).
//!
//! Honesty rules:
//! - A directory whose contents could not be fully read is marked
//!   [`DirNode::partial`] and counted in [`AnalysisCoverage`]; its size is a
//!   lower bound, never presented as exact.
//! - Symlinks / junctions / mount points are never followed (they would double
//!   count and could escape the analyzed root).
//! - The recovery area (`.clv-trash`) is skipped silently: it is CLV's own
//!   bookkeeping, not the user's disk usage.
//! - Hard links are counted once per path; the walk does not resolve file ids.
//!   Documented here so the UI never claims "exact" for unusual trees.

use crate::models::format_bytes;
use crate::paths;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// How many directory levels below the root are measured. Depth 0 is the root
/// itself; a node at `ANALYSIS_MAX_DEPTH` is measured (its files count) but its
/// subdirectories are not descended into.
pub const ANALYSIS_MAX_DEPTH: usize = 6;

/// How many children one node keeps in the navigable tree. The rest are folded
/// into the parent's total (which stays exact) and reported as
/// `hidden_children`, so "share of this folder" never silently lies.
pub const ANALYSIS_MAX_CHILDREN: usize = 64;

/// How many direct files one node keeps for display, largest first. The walk
/// still counts every direct file in `direct_files` / `direct_bytes`; only the
/// individually clickable rows are capped, with the rest reported as
/// `hidden_files`. Same ceiling as directories so a folder view stays scannable.
pub const ANALYSIS_MAX_FILES: usize = 64;

/// Upper bound on measured directories. Prevents an accidental whole-volume
/// walk from hanging the UI; hitting it flips `partial` / coverage instead of
/// quietly truncating the numbers.
pub const ANALYSIS_MAX_DIRS: usize = 40_000;

/// What the walk could not see, aggregated by reason. Mirrors the coverage
/// vocabulary the scan report already uses so both dialogs can share wording.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisCoverage {
    pub permission_denied: usize,
    pub read_errors: usize,
    pub links_or_mounts: usize,
    /// Directories whose child list was cut at [`ANALYSIS_MAX_CHILDREN`].
    pub listings_truncated: usize,
    /// Directories left unmeasured because of the depth cap.
    pub depth_truncated: usize,
    /// Anything skipped for another stated reason (protected system path,
    /// socket / FIFO, …).
    pub other: usize,
    /// The global directory budget was exhausted.
    pub budget_exceeded: bool,
}

impl AnalysisCoverage {
    /// A comparable count for "未计入 · N" — budget exhaustion is a single
    /// omission, not a count, but it still earns the chip.
    pub fn total(&self) -> usize {
        self.permission_denied
            + self.read_errors
            + self.links_or_mounts
            + self.listings_truncated
            + self.depth_truncated
            + self.other
    }

    pub fn has_omissions(&self) -> bool {
        self.budget_exceeded || self.total() > 0
    }

    /// Things the walk **tried** to read and could not, plus entries skipped
    /// because they are not a plain directory.
    ///
    /// This — not [`Self::total`] — is what the header chip reports. A deep
    /// walk always truncates (the child cap and the depth cap together reach
    /// into the thousands on a normal `~`), and calling that "6 637 not
    /// counted" reads as a broken analysis instead of a bounded one. The page
    /// already says the sizes are lower bounds; the caps belong in the detail
    /// dialog.
    pub fn not_counted(&self) -> usize {
        self.permission_denied + self.read_errors + self.other
    }

    /// Incompleteness caused by the walk's own limits: sizes are lower bounds,
    /// nothing actually failed.
    pub fn has_truncation(&self) -> bool {
        self.budget_exceeded
            || self.links_or_mounts > 0
            || self.listings_truncated > 0
            || self.depth_truncated > 0
    }
}

/// One regular file directly inside a measured directory. The analysis tree
/// keeps direct files next to subfolders so drilling into a folder shows its
/// real contents instead of an unexplained "no subfolders" state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
}

/// One measured directory. `size_bytes` is the sum of every regular file below
/// it that the walk could see; `partial` says whether that sum is a lower
/// bound.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirNode {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    /// Bytes in files directly inside this directory (not recursive).
    pub direct_bytes: u64,
    /// Number of files directly inside this directory.
    pub direct_files: usize,
    /// Navigable children, largest first. Capped at [`ANALYSIS_MAX_CHILDREN`].
    pub children: Vec<DirNode>,
    /// Children that exist but were folded into `size_bytes` without a row.
    pub hidden_children: usize,
    /// Direct files, largest first. Capped at [`ANALYSIS_MAX_FILES`].
    #[serde(default)]
    pub files: Vec<FileNode>,
    /// Direct files beyond the listed top [`ANALYSIS_MAX_FILES`].
    #[serde(default)]
    pub hidden_files: usize,
    /// Some content below this node could not be measured.
    pub partial: bool,
}

impl DirNode {
    pub fn is_empty_dir(&self) -> bool {
        self.direct_files == 0 && self.children.is_empty() && self.hidden_children == 0
    }

    /// Share of `total`, clamped to 0..=1 so a rounding artefact can never
    /// paint a bar outside its track.
    pub fn share_of(&self, total: u64) -> f32 {
        if total == 0 {
            0.
        } else {
            (self.size_bytes as f64 / total as f64).clamp(0., 1.) as f32
        }
    }

    /// Human size for the row; `—` when a directory is completely unmeasured,
    /// because `0 B` would be a false statement.
    pub fn size_human(&self) -> String {
        if self.size_bytes == 0 && self.partial {
            "—".into()
        } else {
            format_bytes(self.size_bytes)
        }
    }
}

/// Result of one analysis run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub root: DirNode,
    pub scanned_at: DateTime<Utc>,
    pub dirs_visited: usize,
    pub files_seen: usize,
    pub coverage: AnalysisCoverage,
    /// The walk was stopped by the cancel flag before it finished.
    pub cancelled: bool,
}

impl AnalysisReport {
    /// Root path. Kept as a shortcut so the UI does not have to know the tree
    /// shape to render the header.
    pub fn root_path(&self) -> &Path {
        &self.root.path
    }

    /// Node addressed by a trail of child indices (`[]` is the root).
    pub fn node_at(&self, trail: &[usize]) -> Option<&DirNode> {
        let mut node = &self.root;
        for index in trail {
            node = node.children.get(*index)?;
        }
        Some(node)
    }

    /// Root..=node for the breadcrumb. Empty when `trail` is not reachable.
    pub fn ancestors(&self, trail: &[usize]) -> Vec<&DirNode> {
        let mut nodes = Vec::with_capacity(trail.len() + 1);
        if self.node_at(trail).is_none() {
            return nodes;
        }
        nodes.push(&self.root);
        for depth in 1..=trail.len() {
            if let Some(node) = self.node_at(&trail[..depth]) {
                nodes.push(node);
            }
        }
        nodes
    }

    /// Find the child-index trail that addresses `path` in the current tree.
    /// Used after pruning deleted nodes, because removing a child shifts the
    /// indices of every sibling after it.
    pub fn trail_for_path(&self, path: &Path) -> Option<Vec<usize>> {
        fn walk(node: &DirNode, path: &Path, trail: &mut Vec<usize>) -> bool {
            if paths::is_under(&node.path, path) && paths::is_under(path, &node.path) {
                return true;
            }
            for (index, child) in node.children.iter().enumerate() {
                trail.push(index);
                if walk(child, path, trail) {
                    return true;
                }
                trail.pop();
            }
            false
        }
        let mut trail = Vec::new();
        walk(&self.root, path, &mut trail).then_some(trail)
    }

    /// Drop nodes and listed files that were successfully deleted, subtracting
    /// their measured sizes from every ancestor so the view updates without a
    /// fresh disk walk. Returns how many entries in `removed` were found in the
    /// tree (including entries covered by a removed ancestor folder).
    pub fn remove_paths(&mut self, removed: &[PathBuf]) -> usize {
        if removed.is_empty() {
            return 0;
        }
        let mut matched = vec![false; removed.len()];
        prune_node(&mut self.root, removed, &mut matched);
        matched.iter().filter(|hit| **hit).count()
    }
}

/// Mark every requested removal covered by a pruned path: the removed entry
/// itself, an ancestor removal that contains it, or a nested removal it takes
/// with it.
fn mark_covered(matched: &mut [bool], removed: &[PathBuf], path: &Path) {
    for (index, target) in removed.iter().enumerate() {
        if paths::paths_overlap(path, target) {
            matched[index] = true;
        }
    }
}

/// Prune `node` in place and return the bytes removed from its subtree so
/// every ancestor can subtract the same amount from its recursive total.
fn prune_node(node: &mut DirNode, removed: &[PathBuf], matched: &mut [bool]) -> u64 {
    let mut removed_bytes = 0u64;
    let mut kept_files = Vec::with_capacity(node.files.len());
    for file in node.files.drain(..) {
        if removed
            .iter()
            .any(|target| paths::is_under(&file.path, target))
        {
            removed_bytes = removed_bytes.saturating_add(file.size_bytes);
            node.direct_bytes = node.direct_bytes.saturating_sub(file.size_bytes);
            node.direct_files = node.direct_files.saturating_sub(1);
            mark_covered(matched, removed, &file.path);
        } else {
            kept_files.push(file);
        }
    }
    node.files = kept_files;

    let mut kept_children = Vec::with_capacity(node.children.len());
    for child in node.children.drain(..) {
        if removed
            .iter()
            .any(|target| paths::is_under(&child.path, target))
        {
            removed_bytes = removed_bytes.saturating_add(child.size_bytes);
            mark_covered(matched, removed, &child.path);
        } else {
            let mut child = child;
            removed_bytes = removed_bytes.saturating_add(prune_node(&mut child, removed, matched));
            kept_children.push(child);
        }
    }
    node.children = kept_children;
    node.size_bytes = node.size_bytes.saturating_sub(removed_bytes);
    node.hidden_files = node.direct_files.saturating_sub(node.files.len());
    removed_bytes
}

/// Analyze `root` synchronously. Callers run this on a background thread /
/// background executor; the cancel flag is polled at every directory and entry.
pub fn analyze(root: &Path, cancel: &AtomicBool) -> io::Result<AnalysisReport> {
    analyze_excluding(root, cancel, &[])
}

/// `analyze` with the caller's analysis-scope exclusions. They are skipped
/// exactly like CLV's own config / data trees: silently, without shrinking the
/// coverage line, because the user asked for them to be left out rather than
/// being unable to read them.
pub fn analyze_excluding(
    root: &Path,
    cancel: &AtomicBool,
    excludes: &[PathBuf],
) -> io::Result<AnalysisReport> {
    let mut skip = paths::app_owned_roots();
    for exclude in excludes {
        if !skip.iter().any(|known| known == exclude) {
            skip.push(exclude.clone());
        }
    }
    analyze_skipping(root, cancel, &skip)
}

/// `analyze` with an explicit list of subtrees to leave out. Only tests pass a
/// list of their own; production always uses CLV's real config / data roots.
fn analyze_skipping(
    root: &Path,
    cancel: &AtomicBool,
    skip: &[PathBuf],
) -> io::Result<AnalysisReport> {
    let metadata = fs::metadata(root)?;
    if !metadata.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "analysis root is not a directory",
        ));
    }

    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| root.to_string_lossy().to_string());

    let mut walker = Walker {
        cancel,
        skip,
        dirs: Vec::new(),
        coverage: AnalysisCoverage::default(),
        files_seen: 0,
        cancelled: false,
    };
    let root_index = walker.dir(root.to_path_buf(), name, 0);
    let mut coverage = walker.coverage;
    let root_node = walker.build_tree(root_index, &mut coverage);
    let dirs_visited = walker.dirs.len();

    Ok(AnalysisReport {
        root: root_node,
        scanned_at: Utc::now(),
        dirs_visited,
        files_seen: walker.files_seen,
        coverage,
        cancelled: walker.cancelled,
    })
}

/// Flat record kept during the walk; the nested [`DirNode`] tree is built once
/// at the end so measuring never needs to re-borrow the tree.
struct Measured {
    path: PathBuf,
    name: String,
    size_bytes: u64,
    direct_bytes: u64,
    direct_files: usize,
    /// Largest direct files, already trimmed to [`ANALYSIS_MAX_FILES`].
    files: Vec<FileNode>,
    children: Vec<usize>,
    partial: bool,
}

struct Walker<'a> {
    cancel: &'a AtomicBool,
    skip: &'a [PathBuf],
    dirs: Vec<Measured>,
    coverage: AnalysisCoverage,
    files_seen: usize,
    cancelled: bool,
}

impl Walker<'_> {
    /// Measure `path` and (recursively) its subdirectories. Returns the index
    /// of the new record.
    fn dir(&mut self, path: PathBuf, name: String, depth: usize) -> usize {
        let index = self.dirs.len();
        self.dirs.push(Measured {
            path,
            name,
            size_bytes: 0,
            direct_bytes: 0,
            direct_files: 0,
            files: Vec::new(),
            children: Vec::new(),
            partial: false,
        });

        if self.cancelled || self.cancel_requested() {
            self.cancelled = true;
            self.dirs[index].partial = true;
            return index;
        }
        if depth > ANALYSIS_MAX_DEPTH {
            // Files at this level are not measured either: the parent already
            // descended once too deep and is marked partial by its parent's
            // check below.
            self.coverage.depth_truncated += 1;
            self.dirs[index].partial = true;
            return index;
        }
        if self.dirs.len() > ANALYSIS_MAX_DIRS {
            self.coverage.budget_exceeded = true;
            self.dirs[index].partial = true;
            return index;
        }

        let entries = match fs::read_dir(&self.dirs[index].path) {
            Ok(entries) => entries,
            Err(error) => {
                self.count_io_error(&error);
                self.dirs[index].partial = true;
                return index;
            }
        };

        let mut child_indices: Vec<usize> = Vec::new();
        let mut direct_file_entries: Vec<FileNode> = Vec::new();
        let mut total_bytes = 0u64;
        let mut direct_files = 0usize;
        let mut partial = false;

        for entry in entries {
            if self.cancel_requested() {
                self.cancelled = true;
                partial = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    self.count_io_error(&error);
                    partial = true;
                    continue;
                }
            };
            let child_path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(error) => {
                    self.count_io_error(&error);
                    partial = true;
                    continue;
                }
            };
            if is_link(&file_type) {
                // Following a link would count another subtree's bytes twice
                // and could walk outside the analyzed root.
                self.coverage.links_or_mounts += 1;
                continue;
            }
            if file_type.is_dir() {
                if paths::path_has_trash_component(&child_path) {
                    continue;
                }
                // CLV's own config and data trees (the recovery area lives in
                // data) are the app's bookkeeping, not the user's disk usage,
                // and deleting one would take this app's settings and history
                // with it. Skipped silently, exactly like `.clv-trash`: the
                // sizes stay honest and nothing was "unreadable".
                if self
                    .skip
                    .iter()
                    .any(|owned| paths::is_under(&child_path, owned))
                {
                    continue;
                }
                if paths::is_protected_system_path(&child_path) {
                    self.coverage.other += 1;
                    partial = true;
                    continue;
                }
                if self.dirs.len() > ANALYSIS_MAX_DIRS {
                    self.coverage.budget_exceeded = true;
                    partial = true;
                    break;
                }
                let child_name = entry.file_name().to_string_lossy().to_string();
                let child_index = self.dir(child_path, child_name, depth + 1);
                total_bytes += self.dirs[child_index].size_bytes;
                child_indices.push(child_index);
                if self.dirs[child_index].partial {
                    partial = true;
                }
            } else if file_type.is_file() {
                match entry.metadata() {
                    Ok(metadata) => {
                        let size = metadata.len();
                        total_bytes += size;
                        direct_files += 1;
                        self.files_seen += 1;
                        direct_file_entries.push(FileNode {
                            name: entry.file_name().to_string_lossy().to_string(),
                            path: child_path,
                            size_bytes: size,
                        });
                    }
                    Err(error) => {
                        self.count_io_error(&error);
                        partial = true;
                    }
                }
            } else {
                // Sockets, FIFOs, device nodes: no meaningful size to add.
                self.coverage.other += 1;
            }
        }

        // Keep only the largest direct files per directory for display; the
        // exact count and bytes stay in `direct_files` / `direct_bytes`.
        direct_file_entries.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        direct_file_entries.truncate(ANALYSIS_MAX_FILES);

        let children_total = sum_children(&self.dirs, &child_indices);
        let record = &mut self.dirs[index];
        record.direct_bytes = total_bytes.saturating_sub(children_total);
        record.direct_files = direct_files;
        record.files = direct_file_entries;
        record.size_bytes = total_bytes;
        record.children = child_indices;
        record.partial |= partial;
        index
    }

    fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn count_io_error(&mut self, error: &io::Error) {
        match error.kind() {
            io::ErrorKind::PermissionDenied => self.coverage.permission_denied += 1,
            _ => self.coverage.read_errors += 1,
        }
    }

    fn build_tree(&self, index: usize, coverage: &mut AnalysisCoverage) -> DirNode {
        let record = &self.dirs[index];
        let mut kids: Vec<usize> = record.children.clone();
        kids.sort_by(|a, b| {
            self.dirs[*b]
                .size_bytes
                .cmp(&self.dirs[*a].size_bytes)
                .then_with(|| self.dirs[*a].name.cmp(&self.dirs[*b].name))
        });
        let total = kids.len();
        let keep = total.min(ANALYSIS_MAX_CHILDREN);
        if total > keep {
            coverage.listings_truncated += 1;
        }
        let children = kids[..keep]
            .iter()
            .map(|child| self.build_tree(*child, coverage))
            .collect();
        let hidden_files = record.direct_files.saturating_sub(record.files.len());
        DirNode {
            path: record.path.clone(),
            name: record.name.clone(),
            size_bytes: record.size_bytes,
            direct_bytes: record.direct_bytes,
            direct_files: record.direct_files,
            children,
            hidden_children: total - keep,
            files: record.files.clone(),
            hidden_files,
            partial: record.partial || total > keep,
        }
    }
}

fn sum_children(dirs: &[Measured], children: &[usize]) -> u64 {
    children.iter().map(|child| dirs[*child].size_bytes).sum()
}

fn is_link(file_type: &fs::FileType) -> bool {
    if file_type.is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::FileTypeExt;
        // Junctions (mount points) report as directories on Windows and are
        // not `is_symlink()`, but they are still links: following one would
        // double count and can escape the root.
        if file_type.is_symlink_dir() || file_type.is_symlink_file() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn write_file(path: &Path, bytes: usize) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, vec![0u8; bytes]).unwrap();
    }

    fn run(root: &Path) -> AnalysisReport {
        analyze(root, &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn sizes_are_summed_and_children_are_sorted_by_size() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("root.bin"), 10);
        write_file(&temp.path().join("small/a.bin"), 100);
        write_file(&temp.path().join("large/b.bin"), 300);

        let report = run(temp.path());
        assert_eq!(report.root.size_bytes, 410);
        assert_eq!(report.root.direct_bytes, 10);
        assert_eq!(report.root.direct_files, 1);
        assert_eq!(report.files_seen, 3);
        let names: Vec<&str> = report
            .root
            .children
            .iter()
            .map(|child| child.name.as_str())
            .collect();
        assert_eq!(names, vec!["large", "small"]);
        assert_eq!(report.root.children[0].size_bytes, 300);
        assert!(!report.root.partial);
        assert!(!report.coverage.has_omissions());
    }

    #[test]
    fn share_of_clamps_an_empty_total() {
        let node = DirNode {
            path: PathBuf::from("/tmp/x"),
            name: "x".into(),
            size_bytes: 0,
            direct_bytes: 0,
            direct_files: 0,
            children: Vec::new(),
            hidden_children: 0,
            files: Vec::new(),
            hidden_files: 0,
            partial: false,
        };
        assert_eq!(node.share_of(0), 0.);
        assert_eq!(node.share_of(10), 0.);
    }

    #[test]
    fn child_cap_folds_the_smallest_and_keeps_parent_total_exact() {
        let temp = tempfile::tempdir().unwrap();
        for index in 0..(ANALYSIS_MAX_CHILDREN + 3) {
            write_file(
                &temp.path().join(format!("dir-{index:03}/file.bin")),
                1024 + index,
            );
        }

        let report = run(temp.path());
        assert_eq!(report.root.children.len(), ANALYSIS_MAX_CHILDREN);
        assert_eq!(report.root.hidden_children, 3);
        assert_eq!(report.coverage.listings_truncated, 1);
        assert!(report.root.partial);
        let expected: usize = (0..(ANALYSIS_MAX_CHILDREN + 3))
            .map(|index| 1024 + index)
            .sum();
        assert_eq!(report.root.size_bytes, expected as u64);
        // The largest children survive the fold.
        assert!(report.root.children[0].size_bytes >= report.root.children[1].size_bytes);
    }

    #[test]
    fn depth_cap_marks_the_boundary_node_partial() {
        let temp = tempfile::tempdir().unwrap();
        // One file at each level, plus one beyond the cap.
        let mut path = temp.path().to_path_buf();
        for depth in 0..=(ANALYSIS_MAX_DEPTH + 1) {
            path.push(format!("d{depth}"));
            write_file(&path.join("file.bin"), 10);
        }

        let report = run(temp.path());
        assert_eq!(report.coverage.depth_truncated, 1);
        assert!(report.root.partial);
        // Directories at relative depth 1..=6 are measured, each holding one
        // file; the directory at depth 7 is refused before its file is read.
        assert_eq!(report.root.size_bytes, 10 * ANALYSIS_MAX_DEPTH as u64);
    }

    #[test]
    fn recovery_area_is_skipped_without_counting_it_as_an_omission() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("keep/a.bin"), 5);
        write_file(&temp.path().join(".clv-trash/20260101-x/b.bin"), 999);

        let report = run(temp.path());
        assert_eq!(report.root.size_bytes, 5);
        assert!(!report.coverage.has_omissions());
    }

    #[test]
    fn app_owned_subtrees_are_skipped_like_the_recovery_area() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("keep/a.bin"), 5);
        write_file(&temp.path().join("config/settings.json"), 700);
        write_file(&temp.path().join("data/trash/20260101-x/b.bin"), 299);

        let skip = vec![temp.path().join("config"), temp.path().join("data")];
        let report = analyze_skipping(temp.path(), &AtomicBool::new(false), &skip).unwrap();
        assert_eq!(report.root.size_bytes, 5);
        assert_eq!(report.root.children.len(), 1);
        assert!(
            !report.coverage.has_omissions(),
            "our own bookkeeping is skipped, not unreadable"
        );
    }

    /// An analysis-scope exclusion is the user asking to leave a tree out, not
    /// a read failure, so it disappears quietly: no "not counted" line.
    #[test]
    fn user_exclusions_are_skipped_without_a_coverage_note() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("keep/a.bin"), 5);
        write_file(&temp.path().join("movies/big.mkv"), 4096);

        let excludes = vec![temp.path().join("movies")];
        let report = analyze_excluding(temp.path(), &AtomicBool::new(false), &excludes).unwrap();
        assert_eq!(report.root.size_bytes, 5);
        assert_eq!(report.root.children.len(), 1);
        assert!(!report.coverage.has_omissions());
        assert_eq!(report.files_seen, 1);
    }

    #[test]
    fn cancel_flag_stops_the_walk_and_says_so() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("a/b.bin"), 1);
        let cancel = AtomicBool::new(true);
        let report = analyze(temp.path(), &cancel).unwrap();
        assert!(report.cancelled);
        assert!(report.root.partial);
    }

    #[test]
    fn direct_files_are_listed_largest_first_and_capped() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("small.txt"), 10);
        write_file(&temp.path().join("big.bin"), 300);
        write_file(&temp.path().join("middle.dat"), 100);

        let report = run(temp.path());
        let names: Vec<&str> = report
            .root
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, vec!["big.bin", "middle.dat", "small.txt"]);
        assert_eq!(report.root.files[0].size_bytes, 300);
        assert_eq!(report.root.hidden_files, 0);
        assert_eq!(report.root.direct_files, 3);

        let many = tempfile::tempdir().unwrap();
        for index in 0..(ANALYSIS_MAX_FILES + 3) {
            write_file(&many.path().join(format!("f{index:03}.bin")), 16 + index);
        }
        let report = run(many.path());
        assert_eq!(report.root.files.len(), ANALYSIS_MAX_FILES);
        assert_eq!(report.root.hidden_files, 3);
        assert_eq!(report.root.direct_files, ANALYSIS_MAX_FILES + 3);
    }

    #[test]
    fn remove_paths_prunes_deleted_nodes_and_files_and_fixes_totals() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("keep/a.bin"), 10);
        write_file(&temp.path().join("drop/b.bin"), 100);
        write_file(&temp.path().join("root.bin"), 5);
        let mut report = run(temp.path());
        assert_eq!(report.root.size_bytes, 115);

        let drop_dir = temp.path().join("drop");
        let root_file = temp.path().join("root.bin");
        let matched = report.remove_paths(&[drop_dir.clone(), root_file.clone()]);
        assert_eq!(matched, 2);
        assert_eq!(report.root.size_bytes, 10);
        assert_eq!(report.root.direct_bytes, 0);
        assert_eq!(report.root.direct_files, 0);
        assert!(report.root.files.is_empty());
        assert_eq!(report.root.children.len(), 1);
        assert_eq!(report.root.children[0].name, "keep");
        // Removing the larger sibling moved `keep` from index 1 to index 0:
        // the trail lookup must follow the new index, not the old one.
        assert_eq!(
            report.trail_for_path(&temp.path().join("keep")),
            Some(vec![0])
        );
        assert!(report.trail_for_path(&drop_dir).is_none());

        // Removing a direct file inside a kept folder updates that folder and
        // every ancestor; the sibling file stays listed and addressable.
        let nested_temp = tempfile::tempdir().unwrap();
        write_file(&nested_temp.path().join("keep/nested/x.bin"), 40);
        write_file(&nested_temp.path().join("keep/nested/y.bin"), 7);
        let mut report = run(nested_temp.path());
        let keep_trail = report
            .trail_for_path(&nested_temp.path().join("keep"))
            .unwrap();
        let nested_trail = report
            .trail_for_path(&nested_temp.path().join("keep/nested"))
            .unwrap();
        assert_eq!(report.node_at(&nested_trail).unwrap().files.len(), 2);
        let removed_x = nested_temp.path().join("keep/nested/x.bin");
        assert_eq!(report.remove_paths(&[removed_x]), 1);
        let nested = report.node_at(&nested_trail).unwrap();
        assert_eq!(nested.size_bytes, 7);
        assert_eq!(nested.direct_bytes, 7);
        assert_eq!(nested.direct_files, 1);
        assert_eq!(nested.files.len(), 1);
        assert_eq!(nested.files[0].name, "y.bin");
        assert_eq!(report.node_at(&keep_trail).unwrap().size_bytes, 7);
        assert_eq!(report.root.size_bytes, 7);
        // Removing an entry twice in the same batch must not double-subtract.
        let again = report.remove_paths(&[nested_temp.path().join("keep/nested/x.bin")]);
        assert_eq!(again, 0);
        assert_eq!(report.root.size_bytes, 7);
    }

    #[test]
    fn node_at_and_ancestors_walk_the_trail() {
        let temp = tempfile::tempdir().unwrap();
        write_file(&temp.path().join("a/b/c.bin"), 1);
        let report = run(temp.path());
        let a = report.node_at(&[0]).unwrap();
        assert_eq!(a.name, "a");
        assert_eq!(report.node_at(&[0, 0]).unwrap().name, "b");
        assert!(report.node_at(&[9]).is_none());
        assert!(report.node_at(&[0, 0, 0]).is_none());
        let crumbs: Vec<&str> = report
            .ancestors(&[0, 0])
            .iter()
            .map(|node| node.name.as_str())
            .collect();
        assert_eq!(crumbs, vec![report.root.name.as_str(), "a", "b"]);
        assert!(report.ancestors(&[9]).is_empty());
    }
}

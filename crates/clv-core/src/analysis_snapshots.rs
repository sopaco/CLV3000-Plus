//! Space-analysis snapshots: what one finished analysis measured, kept so the
//! next run can say "since N days ago, +1.2 GB".
//!
//! Only the root and its direct children are stored (at most
//! [`SNAPSHOT_MAX_CHILDREN`] rows per snapshot, at most
//! [`SNAPSHOT_MAX_PER_ROOT`] snapshots per root). The full tree is never
//! persisted: it is large, it goes stale immediately, and the delta only needs
//! the totals plus the top-level blocks.
//!
//! The file lives in [`crate::paths::app_data_dir`], so `CLV_DATA_DIR`
//! isolates it like the recovery area. A corrupt file follows
//! `history.rs`'s precedent: quarantine the original bytes under a new name
//! first, then start over — never overwrite unreadable data silently.

use crate::analysis::AnalysisReport;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Snapshots kept per root. Ten manual analyses is roughly a month of history
/// for this page, while the file stays a few dozen kilobytes.
pub const SNAPSHOT_MAX_PER_ROOT: usize = 10;

/// Direct children stored per snapshot. The analysis tree itself is capped at
/// [`crate::analysis::ANALYSIS_MAX_CHILDREN`], and the per-item diff is folded
/// into the totals beyond this point.
pub const SNAPSHOT_MAX_CHILDREN: usize = 64;

/// One top-level folder as it stood at `scanned_at`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotChild {
    pub name: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub partial: bool,
}

/// One completed analysis, reduced to what a comparison needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisSnapshot {
    pub scanned_at: DateTime<Utc>,
    /// Stored as a string so the JSON is readable and portable; comparisons
    /// are case-insensitive (Windows paths are).
    pub root_path: String,
    pub total_bytes: u64,
    pub dirs_visited: usize,
    pub files_seen: usize,
    /// The walk hit its own caps: sizes are lower bounds.
    #[serde(default)]
    pub truncated: bool,
    /// Some content below the root could not be measured: sizes are lower
    /// bounds.
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub children: Vec<SnapshotChild>,
}

impl AnalysisSnapshot {
    /// Reduce a finished report to its comparable facts. Cheap: only the root
    /// and its direct children are touched, never the tree below them.
    pub fn from_report(report: &AnalysisReport) -> Self {
        let children = report
            .root
            .children
            .iter()
            .take(SNAPSHOT_MAX_CHILDREN)
            .map(|child| SnapshotChild {
                name: child.name.clone(),
                size_bytes: child.size_bytes,
                partial: child.partial,
            })
            .collect();
        Self {
            scanned_at: report.scanned_at,
            root_path: report.root.path.to_string_lossy().to_string(),
            total_bytes: report.root.size_bytes,
            dirs_visited: report.dirs_visited,
            files_seen: report.files_seen,
            truncated: report.coverage.has_truncation(),
            partial: report.root.partial,
            children,
        }
    }

    fn same_root(&self, root_path: &str) -> bool {
        self.root_path.eq_ignore_ascii_case(root_path)
    }

    /// Either reason makes every size here a lower bound.
    fn is_lower_bound(&self) -> bool {
        self.truncated || self.partial
    }
}

/// One child's change between two snapshots. Signed: negative means the folder
/// shrank, and a folder that appeared/disappeared counts as its whole size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildDelta {
    pub name: String,
    pub delta_bytes: i64,
}

/// The difference between two analyses of the same root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceDelta {
    /// When the baseline was measured.
    pub since: DateTime<Utc>,
    pub total_delta: i64,
    pub grew: bool,
    pub shrank: bool,
    /// Children present now but not in the baseline.
    pub added: Vec<String>,
    /// Children present in the baseline but not now.
    pub removed: Vec<String>,
    /// True when either side is a lower bound (truncated or partial), so the
    /// difference is a lower bound too. The name follows the plan's field
    /// list; the meaning is "at least" for both directions.
    pub both_truncated: bool,
    /// Child-level changes, largest absolute change first.
    pub children: Vec<ChildDelta>,
}

/// Compare a baseline with the newest run. Same-name children match
/// case-insensitively; folders folded into the total by the child cap are not
/// compared row by row (only the total carries them).
pub fn diff_snapshots(prev: &AnalysisSnapshot, curr: &AnalysisSnapshot) -> SpaceDelta {
    let total_delta = i64::try_from(curr.total_bytes as i128 - prev.total_bytes as i128).unwrap_or(
        if curr.total_bytes >= prev.total_bytes {
            i64::MAX
        } else {
            i64::MIN
        },
    );
    let mut added = Vec::new();
    let mut children = Vec::new();
    let mut seen: Vec<bool> = vec![false; prev.children.len()];

    for child in &curr.children {
        let key = child.name.to_lowercase();
        let previous = prev
            .children
            .iter()
            .enumerate()
            .find(|(index, candidate)| !seen[*index] && candidate.name.to_lowercase() == key);
        match previous {
            Some((index, before)) => {
                seen[index] = true;
                children.push(ChildDelta {
                    name: child.name.clone(),
                    delta_bytes: i64::try_from(
                        child.size_bytes as i128 - before.size_bytes as i128,
                    )
                    .unwrap_or(0),
                });
            }
            None => {
                added.push(child.name.clone());
                // A new folder is a change of its whole size.
                children.push(ChildDelta {
                    name: child.name.clone(),
                    delta_bytes: i64::try_from(child.size_bytes).unwrap_or(i64::MAX),
                });
            }
        }
    }

    let mut removed = Vec::new();
    for (index, before) in prev.children.iter().enumerate() {
        if seen[index] {
            continue;
        }
        let key = before.name.to_lowercase();
        if curr
            .children
            .iter()
            .any(|child| child.name.to_lowercase() == key)
        {
            continue;
        }
        removed.push(before.name.clone());
        children.push(ChildDelta {
            name: before.name.clone(),
            delta_bytes: -i64::try_from(before.size_bytes).unwrap_or(i64::MAX),
        });
    }

    children.sort_by(|a, b| b.delta_bytes.abs().cmp(&a.delta_bytes.abs()));

    SpaceDelta {
        since: prev.scanned_at,
        total_delta,
        grew: total_delta > 0,
        shrank: total_delta < 0,
        added,
        removed,
        both_truncated: prev.is_lower_bound() || curr.is_lower_bound(),
        children,
    }
}

/// The whole file: every snapshot of every root, oldest first.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotStore {
    #[serde(default)]
    pub snapshots: Vec<AnalysisSnapshot>,
    /// Where an unreadable file was moved before this build started with an
    /// empty list. In memory only; it exists so the app can log where the old
    /// bytes went, never so they can be written back.
    #[serde(skip)]
    pub recovery_backup: Option<PathBuf>,
    /// Set when the file could not be read **and** could not be moved aside:
    /// those bytes are then the only copy, so this session refuses to write
    /// over them.
    #[serde(skip)]
    pub write_blocked: bool,
}

impl SnapshotStore {
    pub fn load() -> Self {
        let Some(path) = snapshots_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }
        match fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| serde_json::from_str::<Self>(&text).map_err(|error| error.to_string()))
        {
            Ok(store) => store,
            Err(reason) => {
                let backup = quarantine(path);
                tracing::warn!(
                    "analysis snapshots are unreadable ({reason}); moved to {}",
                    backup
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "nowhere (copy failed)".into())
                );
                Self {
                    snapshots: Vec::new(),
                    // With no backup the bytes on disk are the only copy.
                    write_blocked: backup.is_none(),
                    recovery_backup: backup,
                }
            }
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let Some(path) = snapshots_path() else {
            return Ok(());
        };
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        if self.write_blocked {
            anyhow::bail!(
                "analysis snapshots are unreadable and could not be backed up; refusing to overwrite them"
            );
        }
        let json = serde_json::to_string_pretty(self)?;
        crate::cleanup::atomic_write(path, &json)
    }

    /// Append one snapshot, keeping the newest [`SNAPSHOT_MAX_PER_ROOT`] for
    /// its root. Returns the previous snapshot for that root — the baseline the
    /// caller should diff against.
    pub fn record(&mut self, snapshot: AnalysisSnapshot) -> Option<AnalysisSnapshot> {
        let baseline = self.previous_for(&snapshot.root_path);
        let root = snapshot.root_path.clone();
        self.snapshots.push(snapshot);
        self.trim_root(&root);
        baseline
    }

    /// Newest snapshot for `root_path` that is already stored, if any.
    pub fn previous_for(&self, root_path: &str) -> Option<AnalysisSnapshot> {
        self.snapshots
            .iter()
            .filter(|snapshot| snapshot.same_root(root_path))
            .max_by_key(|snapshot| snapshot.scanned_at)
            .cloned()
    }

    fn trim_root(&mut self, root_path: &str) {
        loop {
            let mut indexes: Vec<usize> = self
                .snapshots
                .iter()
                .enumerate()
                .filter(|(_, snapshot)| snapshot.same_root(root_path))
                .map(|(index, _)| index)
                .collect();
            if indexes.len() <= SNAPSHOT_MAX_PER_ROOT {
                return;
            }
            indexes.sort_by_key(|index| self.snapshots[*index].scanned_at);
            let oldest = indexes[0];
            self.snapshots.remove(oldest);
        }
    }
}

/// Record one finished analysis and return its delta against the previous run
/// for the same root, if a baseline exists.
///
/// Blocking file IO: call from a background task. A write failure is logged
/// and swallowed — the analysis result must not depend on this bookkeeping.
pub fn record_analysis(snapshot: AnalysisSnapshot) -> Option<SpaceDelta> {
    let mut store = SnapshotStore::load();
    let baseline = store.record(snapshot.clone());
    if let Err(error) = store.save() {
        tracing::warn!("could not save analysis snapshots: {error}");
    }
    baseline.map(|previous| diff_snapshots(&previous, &snapshot))
}

fn snapshots_path() -> Option<PathBuf> {
    crate::paths::app_data_dir().map(|dir| dir.join("analysis_snapshots.json"))
}

/// Move an unreadable file out of the way, keeping its exact bytes. Rename
/// first (then it is impossible to overwrite by accident); if that is refused,
/// copy instead so the bytes survive even though the original stays.
fn quarantine(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy().to_string();
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let backup = path.with_file_name(format!("{name}.corrupt-{stamp}"));
    if fs::rename(path, &backup).is_ok() {
        return Some(backup);
    }
    fs::copy(path, &backup).ok().map(|_| backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{AnalysisCoverage, DirNode};
    use chrono::Duration;
    use std::path::Path;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("clv-snapshots-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn child(name: &str, size_bytes: u64) -> SnapshotChild {
        SnapshotChild {
            name: name.into(),
            size_bytes,
            partial: false,
        }
    }

    fn snapshot(days_ago: i64, total_bytes: u64, children: Vec<SnapshotChild>) -> AnalysisSnapshot {
        AnalysisSnapshot {
            scanned_at: Utc::now() - Duration::days(days_ago),
            root_path: "/home/qa".into(),
            total_bytes,
            dirs_visited: 10,
            files_seen: 20,
            truncated: false,
            partial: false,
            children,
        }
    }

    #[test]
    fn same_name_children_match_ignoring_case() {
        let prev = snapshot(3, 1000, vec![child("node_modules", 400)]);
        let curr = snapshot(0, 1600, vec![child("Node_Modules", 1000)]);
        let delta = diff_snapshots(&prev, &curr);
        assert_eq!(delta.total_delta, 600);
        assert!(delta.grew);
        assert!(!delta.shrank);
        assert!(delta.added.is_empty());
        assert!(delta.removed.is_empty());
        assert_eq!(
            delta.children,
            vec![ChildDelta {
                name: "Node_Modules".into(),
                delta_bytes: 600
            }]
        );
    }

    #[test]
    fn added_and_removed_children_are_named() {
        let prev = snapshot(1, 500, vec![child("old", 200), child("kept", 100)]);
        let curr = snapshot(0, 900, vec![child("kept", 100), child("new", 600)]);
        let delta = diff_snapshots(&prev, &curr);
        assert_eq!(delta.added, vec!["new".to_string()]);
        assert_eq!(delta.removed, vec!["old".to_string()]);
        assert_eq!(delta.total_delta, 400);
        // Both are changes of their whole size, biggest first.
        assert_eq!(delta.children[0].name, "new");
        assert_eq!(delta.children[0].delta_bytes, 600);
        assert_eq!(delta.children[1].name, "old");
        assert_eq!(delta.children[1].delta_bytes, -200);
    }

    #[test]
    fn shrinking_is_a_negative_delta() {
        let prev = snapshot(2, 1000, vec![child("cache", 800)]);
        let curr = snapshot(0, 300, vec![child("cache", 100)]);
        let delta = diff_snapshots(&prev, &curr);
        assert_eq!(delta.total_delta, -700);
        assert!(delta.shrank);
        assert!(!delta.grew);
    }

    #[test]
    fn truncation_on_either_side_makes_the_delta_a_lower_bound() {
        let base = snapshot(1, 100, vec![]);
        let mut truncated = snapshot(0, 200, vec![]);
        truncated.truncated = true;
        assert!(diff_snapshots(&base, &truncated).both_truncated);

        let mut partial = snapshot(0, 200, vec![]);
        partial.partial = true;
        assert!(diff_snapshots(&partial, &base).both_truncated);

        assert!(!diff_snapshots(&base, &snapshot(0, 200, vec![])).both_truncated);
    }

    #[test]
    fn no_previous_snapshot_means_no_delta() {
        let mut store = SnapshotStore::default();
        assert!(store.record(snapshot(0, 100, vec![])).is_none());
        // The second run for the same root gets the first as its baseline.
        let baseline = store.record(snapshot(0, 300, vec![])).unwrap();
        assert_eq!(baseline.total_bytes, 100);
    }

    #[test]
    fn every_root_keeps_only_its_ten_newest_snapshots() {
        let mut store = SnapshotStore::default();
        for days in (0..12).rev() {
            store.record(snapshot(days, days as u64 * 100, vec![]));
        }
        let mine: Vec<_> = store
            .snapshots
            .iter()
            .filter(|snapshot| snapshot.same_root("/home/qa"))
            .collect();
        assert_eq!(mine.len(), SNAPSHOT_MAX_PER_ROOT);
        // The two oldest (11 and 10 days ago) were dropped.
        assert_eq!(mine.first().unwrap().total_bytes, 900);

        let mut other = snapshot(0, 42, vec![]);
        other.root_path = "/Volumes/Archive".into();
        store.record(other);
        assert_eq!(
            store
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.same_root("/Volumes/Archive"))
                .count(),
            1
        );
        assert_eq!(
            store
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.same_root("/home/qa"))
                .count(),
            SNAPSHOT_MAX_PER_ROOT
        );
    }

    #[test]
    fn a_corrupt_file_is_kept_next_to_the_new_one() {
        let dir = temp_dir("corrupt");
        let path = dir.join("analysis_snapshots.json");
        fs::write(&path, b"{ not json").unwrap();

        let mut store = SnapshotStore::load_from(&path);
        assert!(store.snapshots.is_empty());
        assert!(!store.write_blocked, "the bytes were moved aside");
        let backup = store.recovery_backup.clone().expect("backup recorded");
        assert!(backup.exists());
        assert_eq!(fs::read(&backup).unwrap(), b"{ not json");
        assert!(!path.exists(), "the original name is free again");

        store.record(snapshot(0, 100, vec![]));
        store.save_to(&path).unwrap();
        let reloaded = SnapshotStore::load_from(&path);
        assert_eq!(reloaded.snapshots.len(), 1);
    }

    #[test]
    fn a_saved_file_round_trips_every_field() {
        let dir = temp_dir("round-trip");
        let path = dir.join("analysis_snapshots.json");
        let mut store = SnapshotStore::default();
        store.record(snapshot(3, 1234, vec![child("a", 1), child("b", 2)]));
        store.save_to(&path).unwrap();

        let reloaded = SnapshotStore::load_from(&path);
        assert_eq!(reloaded.snapshots.len(), 1);
        let only = &reloaded.snapshots[0];
        assert_eq!(only.total_bytes, 1234);
        assert_eq!(only.dirs_visited, 10);
        assert_eq!(only.files_seen, 20);
        assert_eq!(only.children, vec![child("a", 1), child("b", 2)]);
    }

    #[test]
    fn a_report_reduces_to_its_root_and_direct_children() {
        let mut children: Vec<DirNode> = (0..70)
            .map(|index| DirNode {
                path: Path::new("/home/qa").join(format!("d{index}")),
                name: format!("d{index}"),
                size_bytes: index as u64,
                direct_bytes: 0,
                direct_files: 0,
                children: Vec::new(),
                hidden_children: 0,
                files: Vec::new(),
                hidden_files: 0,
                partial: false,
            })
            .collect();
        children.truncate(SNAPSHOT_MAX_CHILDREN + 6);
        let root = DirNode {
            path: PathBuf::from("/home/qa"),
            name: "qa".into(),
            size_bytes: 5000,
            direct_bytes: 0,
            direct_files: 4,
            children,
            hidden_children: 6,
            files: Vec::new(),
            hidden_files: 0,
            partial: true,
        };
        let report = AnalysisReport {
            root,
            scanned_at: Utc::now(),
            dirs_visited: 7,
            files_seen: 8,
            coverage: AnalysisCoverage {
                depth_truncated: 2,
                ..Default::default()
            },
            cancelled: false,
        };

        let snapshot = AnalysisSnapshot::from_report(&report);
        assert_eq!(snapshot.total_bytes, 5000);
        assert_eq!(snapshot.children.len(), SNAPSHOT_MAX_CHILDREN);
        assert!(snapshot.partial);
        assert!(snapshot.truncated);
    }
}

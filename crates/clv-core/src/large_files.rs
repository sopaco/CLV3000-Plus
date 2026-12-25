use crate::models::format_bytes;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::Metadata;
use std::path::{Path, PathBuf};

/// Minimum file size to appear in the large-files view.
pub const LARGE_FILE_THRESHOLD_BYTES: u64 = 100 * 1024 * 1024;

/// Maximum large files kept in a scan report.
pub const MAX_LARGE_FILES: usize = 80;

pub const LARGE_FILE_MAX_DEPTH: usize = 6;

/// Tunables for large-file discovery. The scanner builds one from settings
/// (e.g. tying `max_depth` to `max_scan_depth`) while standalone callers keep
/// the module-constant defaults.
#[derive(Debug, Clone, Copy)]
pub struct LargeFileConfig {
    pub threshold_bytes: u64,
    pub max_files: usize,
    pub max_depth: usize,
}

impl Default for LargeFileConfig {
    fn default() -> Self {
        Self {
            threshold_bytes: LARGE_FILE_THRESHOLD_BYTES,
            max_files: MAX_LARGE_FILES,
            max_depth: LARGE_FILE_MAX_DEPTH,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargeFileEntry {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub last_modified: Option<DateTime<Utc>>,
}

impl LargeFileEntry {
    pub fn size_human(&self) -> String {
        format_bytes(self.size_bytes)
    }
}

/// Walks scan roots and collects individual files above [`LARGE_FILE_THRESHOLD_BYTES`].
#[cfg(test)]
fn scan_large_files(roots: &[PathBuf]) -> Vec<LargeFileEntry> {
    let mut entries = Vec::new();

    for root in roots {
        if !root.exists() {
            continue;
        }
        collect_large_files_in_root(root, &mut entries);
        if entries.len() >= MAX_LARGE_FILES {
            break;
        }
    }

    finalize_large_files(entries)
}

pub fn finalize_large_files(mut entries: Vec<LargeFileEntry>) -> Vec<LargeFileEntry> {
    entries.sort_by_key(|e| std::cmp::Reverse(e.size_bytes));
    entries.truncate(MAX_LARGE_FILES);
    entries
}

/// Record a file during a unified scan walk. Returns true if `out` is full.
/// Kept for callers that want the module-constant defaults.
pub fn consider_large_file(
    path: &Path,
    meta: &Metadata,
    depth: usize,
    out: &mut Vec<LargeFileEntry>,
) -> bool {
    consider_large_file_with(path, meta, depth, out, &LargeFileConfig::default())
}

/// Configurable variant used by the scanner. Returns true once `out` holds
/// `cfg.max_files` entries so the caller can stop walking that branch early.
pub fn consider_large_file_with(
    path: &Path,
    meta: &Metadata,
    depth: usize,
    out: &mut Vec<LargeFileEntry>,
    cfg: &LargeFileConfig,
) -> bool {
    if out.len() >= cfg.max_files {
        return true;
    }
    if depth > cfg.max_depth || !meta.is_file() {
        return false;
    }
    let size = meta.len();
    if size < cfg.threshold_bytes {
        return false;
    }
    if path.ancestors().any(should_skip_dir) {
        return false;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    let last_modified = meta.modified().ok().map(DateTime::<Utc>::from);
    out.push(LargeFileEntry {
        path: path.to_path_buf(),
        name,
        size_bytes: size,
        last_modified,
    });
    out.len() >= cfg.max_files
}

#[cfg(test)]
fn collect_large_files_in_root(root: &Path, out: &mut Vec<LargeFileEntry>) {
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .max_depth(LARGE_FILE_MAX_DEPTH)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_dir() {
                !should_skip_dir(e.path())
            } else {
                true
            }
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = path.metadata() else {
            continue;
        };
        if consider_large_file(path, &meta, entry.depth(), out) {
            return;
        }
    }
}

pub fn should_skip_dir(path: &Path) -> bool {
    crate::paths::is_large_file_skip_dir(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scan_large_files_includes_files_not_only_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let big = root.join("movie.bin");
        fs::File::create(&big)
            .unwrap()
            .set_len(LARGE_FILE_THRESHOLD_BYTES + 8)
            .unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::File::create(root.join("node_modules/skipped.bin"))
            .unwrap()
            .set_len(LARGE_FILE_THRESHOLD_BYTES + 8)
            .unwrap();
        // The recovery area lives at a volume root and can hold arbitrarily
        // large payloads; offering them as "large files" would invite
        // deleting the user's undo copy.
        fs::create_dir_all(root.join(".clv-trash")).unwrap();
        fs::File::create(root.join(".clv-trash/backup.bin"))
            .unwrap()
            .set_len(LARGE_FILE_THRESHOLD_BYTES + 8)
            .unwrap();

        let found = scan_large_files(&[root.to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, big);
        assert!(
            !found
                .iter()
                .any(|f| f.path.starts_with(root.join(".clv-trash"))),
            "recovery area must not be suggested as a large file"
        );
    }

    #[test]
    fn consider_large_file_signals_full_and_stops_accepting() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("big.bin");
        fs::File::create(&file)
            .unwrap()
            .set_len(LARGE_FILE_THRESHOLD_BYTES + 8)
            .unwrap();
        let meta = fs::metadata(&file).unwrap();

        let cfg = LargeFileConfig {
            max_files: 2,
            ..Default::default()
        };
        let mut out = Vec::new();
        assert!(!consider_large_file_with(&file, &meta, 1, &mut out, &cfg));
        // Second insert fills the buffer and reports `true` to the caller.
        assert!(consider_large_file_with(&file, &meta, 1, &mut out, &cfg));
        assert_eq!(out.len(), 2);
        // A full buffer is signalled again without growing.
        assert!(consider_large_file_with(&file, &meta, 1, &mut out, &cfg));
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn config_overrides_threshold_and_depth() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("tiny.bin");
        fs::File::create(&file).unwrap().set_len(16).unwrap();
        let meta = fs::metadata(&file).unwrap();
        let cfg = LargeFileConfig {
            threshold_bytes: 8,
            max_depth: 1,
            ..Default::default()
        };
        let mut out = Vec::new();
        assert!(!consider_large_file_with(&file, &meta, 1, &mut out, &cfg));
        assert_eq!(out.len(), 1);
        // Depth beyond the configured ceiling is rejected.
        let mut out2 = Vec::new();
        assert!(!consider_large_file_with(&file, &meta, 2, &mut out2, &cfg));
        assert!(out2.is_empty());
    }
}

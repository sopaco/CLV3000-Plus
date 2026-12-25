//! Per-child discovery for the system temp root.
//!
//! The fixed `$TEMP` / `%LOCALAPPDATA%\Temp` rules previously produced a
//! single item covering the whole temp tree. That is both too coarse to act
//! on (one 5 GB test-artifact folder hid inside a 43 MB reported total when a
//! stale size was reused) and impossible to prune safely. This module emits
//! one item per significant first-level child instead: callers replace the
//! whole-temp item with these children, so `drop_nested_items` cannot prune
//! them and the user sees exactly which folder is large.
//!
//! Safety follows `system_caches`: skip symlinks, never guess a size, cap the
//! number of directories, and mark every entry Caution so nothing is
//! pre-selected. A child written within `RECENT_WRITE_DAYS` is still listed
//! but stays Caution, which is the only risk level used here.

use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, ScanItem, TechStack};
use crate::scanner::{
    MIN_SCAN_ITEM_BYTES, dir_size, is_symlink_or_unreadable, latest_change_bounded,
};
use chrono::{DateTime, Utc};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

/// Maximum first-level children inspected under a temp root.
const MAX_CHILDREN: usize = 500;

/// Deep scan budget for finding the latest write inside a child.
const CHANGE_DEPTH: usize = 3;
const CHANGE_ENTRIES: usize = 2_000;

/// Names that identify archive/extraction test residue rather than an
/// in-use application temp directory. Kept deliberately narrow: a generic
/// `temp-*` folder must not be re-labelled as test output.
fn is_archive_test_residue(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let archive_word = ["archive", "extract", "unzip", "zip"]
        .iter()
        .any(|w| lower.contains(w));
    let test_word = ["test", "progress", "fixture"]
        .iter()
        .any(|w| lower.contains(w));
    archive_word && test_word
}

/// Discover significant first-level children of a system temp root.
///
/// The caller must skip emitting the whole-root item when this returns any
/// children, so the reports stay de-duplicated and visible after pruning.
pub fn discover_temp_hotspots(
    temp_root: &Path,
    cancel: &AtomicBool,
    now: DateTime<Utc>,
) -> Vec<ScanItem> {
    let mut items = Vec::new();
    if is_symlink_or_unreadable(temp_root) {
        return items;
    }
    let Ok(read) = std::fs::read_dir(temp_root) else {
        return items;
    };

    for entry in read.filter_map(|e| e.ok()).take(MAX_CHILDREN) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let path = entry.path();
        if !path.is_dir() || is_symlink_or_unreadable(&path) {
            continue;
        }
        let (size, truncated) = dir_size(&path, cancel);
        if size < MIN_SCAN_ITEM_BYTES {
            continue;
        }
        let modified = latest_change_bounded(&path, CHANGE_DEPTH, CHANGE_ENTRIES);
        let name = entry.file_name().to_string_lossy().to_string();
        let description = if is_archive_test_residue(&name) {
            RuleDescription::R218
        } else {
            RuleDescription::R212
        };
        // `now` is accepted for API symmetry with other discovery sources;
        // risk stays Caution for every child regardless of write recency.
        let _ = now;
        items.push(ScanItem {
            id: Uuid::new_v4().to_string(),
            path: path.clone(),
            name,
            size_bytes: size,
            stack: TechStack::System,
            // Every temp child is Caution: contents may still be in use.
            risk: RiskLevel::Caution,
            category: CleanupCategory::SystemTemp,
            description,
            project_root: None,
            last_modified: modified,
        });
        if truncated {
            // A very large child was only partially measured. Keep the item
            // with the lower-bound size; never claim a guessed total.
        }
    }

    items.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    items
}

/// True when a cleanup rule targets the whole system temp root rather than a
/// nested path. Used by the scanner to decide between the whole-root item and
/// per-child discovery.
pub fn is_temp_root_rule_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name.eq_ignore_ascii_case("Temp") || name.eq_ignore_ascii_case("tmp")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big_file(dir: &Path, bytes: usize) {
        std::fs::write(dir.join("payload.bin"), vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn lists_large_children_with_caution_risk() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Temp");
        let big = root.join("big-artifact");
        let small = root.join("tiny");
        std::fs::create_dir_all(&big).unwrap();
        std::fs::create_dir_all(&small).unwrap();
        big_file(&big, 2 * 1024 * 1024);
        std::fs::write(small.join("x.bin"), vec![0u8; 16]).unwrap();

        let items = discover_temp_hotspots(&root, &AtomicBool::new(false), Utc::now());
        assert_eq!(items.len(), 1, "only the >= 1MB child is reported");
        assert_eq!(items[0].path, big);
        assert_eq!(items[0].risk, RiskLevel::Caution);
        assert_eq!(items[0].description, RuleDescription::R212);
        assert!(items[0].last_modified.is_some());
    }

    #[test]
    fn archive_test_residue_gets_a_specific_description() {
        assert!(is_archive_test_residue("computer-archive-progress"));
        assert!(is_archive_test_residue("zip-test-fixtures"));
        assert!(!is_archive_test_residue("my-project"));
        assert!(!is_archive_test_residue("archive"));

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Temp");
        let dir = root.join("computer-archive-progress");
        std::fs::create_dir_all(&dir).unwrap();
        big_file(&dir, 2 * 1024 * 1024);

        let items = discover_temp_hotspots(&root, &AtomicBool::new(false), Utc::now());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].description, RuleDescription::R218);
    }

    #[test]
    fn cancellation_stops_discovery() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Temp");
        for name in ["a", "b"] {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            big_file(&dir, 1024 * 1024);
        }
        let cancel = AtomicBool::new(true);
        let items = discover_temp_hotspots(&root, &cancel, Utc::now());
        assert!(items.is_empty());
    }
}

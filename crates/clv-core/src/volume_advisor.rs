//! Advisory-only discovery of volume-level space consumers.
//!
//! The main scanner is scoped to user-configured project roots and named
//! cache paths. It cannot see the largest items on a system volume: the
//! hibernation file, the page file, the WinSxS component store, or stray
//! multi-hundred-MB files outside any project. This module surfaces them as
//! **advisory** `ScanItem`s so the user can diagnose a full disk, but the
//! executor refuses to delete them (`CleanupCategory::SystemAdvisor` gate):
//! each needs an OS-level tool, not a file removal.
//!
//! Nothing here is pre-selected (all items are `RiskLevel::Protected`) and
//! `ScanReport::total_reclaimable` deliberately excludes them.

use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, ScanItem, TechStack};
use crate::scanner::{MIN_SCAN_ITEM_BYTES, is_symlink_or_unreadable, latest_change_bounded};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

/// Bounded walk limits for large-file discovery on a volume.
const LARGE_FILE_MAX_ENTRIES: usize = 20_000;
const MAX_LARGE_FILE_ITEMS: usize = 10;
/// Never walk into these when looking for stray large files.
fn skip_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "windows" | "program files" | "program files (x86)" | "$recycle.bin" | ".clv-trash"
    )
}

fn advisory(
    path: PathBuf,
    name: String,
    size_bytes: u64,
    description: RuleDescription,
) -> ScanItem {
    ScanItem {
        id: Uuid::new_v4().to_string(),
        path: path.clone(),
        name,
        size_bytes,
        stack: TechStack::System,
        risk: RiskLevel::Protected,
        category: CleanupCategory::SystemAdvisor,
        description,
        project_root: None,
        last_modified: latest_change_bounded(&path, 2, 500),
    }
}

/// Discover advisory items for the volume that hosts the user's home.
///
/// `home` is injected for testability; production passes `user_home_dir()`.
pub fn discover_volume_advisories(home: &Path, cancel: &AtomicBool) -> Vec<ScanItem> {
    let mut items = Vec::new();

    #[cfg(target_os = "windows")]
    {
        let system_root = std::env::var_os("SystemRoot")
            .or_else(|| std::env::var_os("windir"))
            .map(PathBuf::from);

        if let Some(root) = system_root {
            for (file_name, desc) in [
                ("hiberfil.sys", RuleDescription::R213),
                ("pagefile.sys", RuleDescription::R214),
            ] {
                if cancel.load(Ordering::Relaxed) {
                    return items;
                }
                let path = root.join(file_name);
                if let Ok(meta) = std::fs::metadata(&path)
                    && meta.is_file()
                    && meta.len() >= MIN_SCAN_ITEM_BYTES
                {
                    items.push(advisory(
                        path,
                        file_name.to_string(),
                        meta.len(),
                        desc,
                    ));
                }
            }

            // WinSxS is a directory; measure it with the shared bounded walker.
            let winsxs = root.join("WinSxS");
            if !cancel.load(Ordering::Relaxed)
                && winsxs.is_dir()
                && !is_symlink_or_unreadable(&winsxs)
            {
                let (size, _truncated) = crate::scanner::dir_size(&winsxs, cancel);
                if size >= MIN_SCAN_ITEM_BYTES {
                    items.push(advisory(
                        winsxs,
                        "WinSxS".to_string(),
                        size,
                        RuleDescription::R215,
                    ));
                }
            }
        }
    }

    // Stray large files under the user's home, outside any single project.
    // Bounded by both entry count and depth so this stays cheap.
    if !cancel.load(Ordering::Relaxed) && home.is_dir() && !is_symlink_or_unreadable(home) {
        let mut stack = vec![home.to_path_buf()];
        let mut entries = 0usize;
        let mut found: Vec<ScanItem> = Vec::new();
        while let Some(dir) = stack.pop() {
            if cancel.load(Ordering::Relaxed) || entries >= LARGE_FILE_MAX_ENTRIES {
                break;
            }
            let Ok(read) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in read.filter_map(|e| e.ok()) {
                entries += 1;
                if entries >= LARGE_FILE_MAX_ENTRIES {
                    break;
                }
                let path = entry.path();
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if file_type.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if !skip_dir(&name) && !is_symlink_or_unreadable(&path) {
                        stack.push(path);
                    }
                } else if file_type.is_file()
                    && let Ok(meta) = entry.metadata()
                    && meta.len() >= crate::large_files::LARGE_FILE_THRESHOLD_BYTES
                {
                    found.push(advisory(
                        path.clone(),
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        meta.len(),
                        RuleDescription::R216,
                    ));
                }
            }
        }
        found.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
        items.extend(found.into_iter().take(MAX_LARGE_FILE_ITEMS));
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_files_are_advisory_and_protected() {
        let temp = tempfile::tempdir().unwrap();
        let payload = temp.path().join("huge.bin");
        std::fs::write(&payload, vec![0u8; 101 * 1024 * 1024]).unwrap();

        let items = discover_volume_advisories(temp.path(), &AtomicBool::new(false));
        assert!(
            items
                .iter()
                .any(|i| i.path == payload && i.category == CleanupCategory::SystemAdvisor)
        );
        assert!(items.iter().all(|i| i.risk == RiskLevel::Protected));
    }

    #[test]
    fn cancellation_yields_no_items() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("huge.bin"), vec![0u8; 101 * 1024 * 1024]).unwrap();
        let cancel = AtomicBool::new(true);
        assert!(discover_volume_advisories(temp.path(), &cancel).is_empty());
    }

    #[test]
    fn recovery_area_is_never_advised() {
        let temp = tempfile::tempdir().unwrap();
        let area = temp.path().join(".clv-trash");
        std::fs::create_dir_all(&area).unwrap();
        let payload = area.join("backup.bin");
        std::fs::File::create(&payload)
            .unwrap()
            .set_len(101 * 1024 * 1024)
            .unwrap();

        let items = discover_volume_advisories(temp.path(), &AtomicBool::new(false));
        assert!(
            !items.iter().any(|i| i.path == payload),
            "a recovery-area payload must never appear as a suggestion"
        );
    }
}

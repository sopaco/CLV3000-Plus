use clv_core::{
    AppSettings, CleanupCategory, ScanItem, TrashedEntry, TrashedEntryKind,
    cleanup::{CleanupExecutor, CleanupProgress, CleanupReport},
};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

pub enum CleanupEvent {
    Progress(CleanupProgress),
    /// `(report, removed_paths, actual free-disk change in bytes)`.
    Done(CleanupReport, Vec<PathBuf>, Option<i64>),
}

pub struct CleanupSpawn {
    pub rx: mpsc::Receiver<CleanupEvent>,
}

pub enum CleanupPoll {
    Progress(CleanupProgress),
    Done(CleanupReport, Vec<PathBuf>, Option<i64>),
    Disconnected,
    Idle,
}

fn primary_disk_free_bytes() -> Option<u64> {
    clv_platform::primary_disk_usage().map(|(total, used)| total.saturating_sub(used))
}

fn free_bytes_delta(before: u64, after: u64) -> i64 {
    if after >= before {
        i64::try_from(after - before).unwrap_or(i64::MAX)
    } else {
        -i64::try_from(before - after).unwrap_or(i64::MAX)
    }
}

pub fn spawn_cleanup(
    settings: AppSettings,
    items: Vec<ScanItem>,
    cancel: Arc<AtomicBool>,
) -> CleanupSpawn {
    let (tx, rx) = mpsc::sync_channel::<CleanupEvent>(64);

    std::thread::spawn(move || {
        // Registry keys cannot go through the recycle-area file pipeline:
        // they are exported with `reg export` first (M2 safety rule). Split
        // them out; everything else keeps the normal executor path.
        let (registry_items, file_items): (Vec<ScanItem>, Vec<ScanItem>) = items
            .into_iter()
            .partition(|item| item.category == CleanupCategory::RegistryLeftover);

        // `CleanupExecutor` consumes `settings`; measure free space around the
        // real run so the completion message can contrast it with the
        // scan-scope total.
        let disk_free_before = primary_disk_free_bytes();
        let allowed_roots = clv_core::cleanup::cleanup_allowed_roots(&settings);
        let locator = clv_platform::trash_volumes();
        let executor = CleanupExecutor::new(settings)
            .with_allowed_roots(allowed_roots)
            .with_elevated(clv_platform::is_elevated())
            // Each item is soft-deleted into the recovery area of its own
            // volume; an unusable volume refuses the item instead of copying it
            // onto the system drive.
            .with_trash_locator(locator.clone())
            // Installer packages are proven from records that can change
            // between scan and click, so every one is re-asked immediately
            // before it is removed. Non-Windows builds refuse the category.
            .with_installer_verifier(clv_platform::verify_installer_item);
        let mut result = executor.execute_cancellable(&file_items, &cancel, |progress| {
            let _ = tx.try_send(CleanupEvent::Progress(progress));
        });

        if !registry_items.is_empty() && !cancel.load(Ordering::Relaxed) {
            let registry = clv_platform::clean_registry_keys(&registry_items);
            // HKLM keys need an elevated token; propagate the flag so the
            // result can offer "restart as administrator".
            result.elevation_required |= registry.elevation_required;
            for backup in registry.succeeded {
                result.success_count += 1;
                result
                    .successful_paths
                    .push(PathBuf::from(&backup.key_path));
                result.trashed.push(backup.backup_path.clone());
                result.trashed_entries.push(TrashedEntry {
                    original: PathBuf::from(&backup.key_path),
                    trash_path: backup.backup_path,
                    size_bytes: 0,
                    name: backup.name,
                    kind: TrashedEntryKind::RegistryKey,
                });
            }
            for (path, error) in registry.failed {
                result.failed.push((PathBuf::from(path), error));
            }
        }

        // Write undo information here, on the worker thread, immediately after
        // the filesystem operations. The UI callback may never run if the
        // window closes or the process exits.
        if let Err(e) = clv_core::cleanup::persist_cleanup_history(&result, locator.as_ref()) {
            tracing::warn!("cleanup history could not be persisted: {e}");
        }

        let disk_free_delta = match (disk_free_before, primary_disk_free_bytes()) {
            (Some(before), Some(after)) => Some(free_bytes_delta(before, after)),
            _ => None,
        };
        let cleaned_paths = result.successful_paths.clone();
        let _ = tx.send(CleanupEvent::Done(result, cleaned_paths, disk_free_delta));
    });

    CleanupSpawn { rx }
}

pub fn poll_cleanup(rx: &mpsc::Receiver<CleanupEvent>) -> CleanupPoll {
    let mut latest_progress = None;
    loop {
        match rx.try_recv() {
            Ok(CleanupEvent::Progress(progress)) => latest_progress = Some(progress),
            Ok(CleanupEvent::Done(report, paths, disk_free_delta)) => {
                return CleanupPoll::Done(report, paths, disk_free_delta);
            }
            Err(mpsc::TryRecvError::Empty) => {
                return latest_progress
                    .map(CleanupPoll::Progress)
                    .unwrap_or(CleanupPoll::Idle);
            }
            Err(mpsc::TryRecvError::Disconnected) => return CleanupPoll::Disconnected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::free_bytes_delta;

    #[test]
    fn free_bytes_delta_is_signed() {
        assert_eq!(free_bytes_delta(100, 140), 40);
        assert_eq!(free_bytes_delta(100, 100), 0);
        assert_eq!(free_bytes_delta(140, 100), -40);
    }

    /// Real-deletion smoke test: two 2 MiB samples through the *production*
    /// `spawn_cleanup` pipeline (allowed roots, trash locator, history write,
    /// free-space delta), once permanently and once into the recovery area.
    ///
    /// Ignored by default because it deletes files. Run it manually after
    /// touching the pipeline:
    /// `cargo test -p clv-app real_cleanup -- --ignored --nocapture`
    ///
    /// The whole run is isolated: `CLV_CONFIG_DIR` / `CLV_DATA_DIR` point at a
    /// temp directory, so settings, `cleanup_history.json` and the recovery
    /// area are never the real ones. (Pointing `APPDATA` at a temp dir does not
    /// work — `directories` resolves Windows known folders directly.) The guard
    /// removes the temp tree on drop, i.e. also when an assertion panics, so a
    /// failed run cannot leave phantom history rows or a recovery-area entry.
    #[test]
    #[ignore = "deletes files; run manually"]
    fn real_cleanup_deletes_a_sample_and_reports_both_metrics() {
        use super::{CleanupPoll, poll_cleanup, spawn_cleanup};
        use clv_core::{
            AppSettings, CleanupCategory, Language, RiskLevel, RuleDescription, ScanItem, TechStack,
        };
        use std::fs;
        use std::time::{Duration, Instant};

        /// Removes the isolated config/data tree even if the test panics.
        struct IsolatedRoot {
            base: std::path::PathBuf,
        }

        impl Drop for IsolatedRoot {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.base);
            }
        }

        let base = std::env::temp_dir().join(format!("clv-real-cleanup-{}", std::process::id()));
        let isolated = IsolatedRoot { base: base.clone() };
        // SAFETY: this test is `#[ignore]` and is run alone
        // (`cargo test -p clv-app real_cleanup -- --ignored`), so no other test
        // thread can observe the environment while it is being mutated.
        unsafe {
            std::env::set_var("CLV_CONFIG_DIR", base.join("config"));
            std::env::set_var("CLV_DATA_DIR", base.join("data"));
        }

        let i18n = crate::i18n::I18n { lang: Language::Zh };

        let sample = |name: &str| {
            let root = base.join(name);
            let target = root.join("target");
            fs::create_dir_all(target.join("deps")).unwrap();
            fs::write(
                target.join("deps").join("junk.bin"),
                vec![7u8; 2 * 1024 * 1024],
            )
            .unwrap();
            let item = ScanItem {
                id: format!("smoke-{name}"),
                path: target.clone(),
                name: "target".into(),
                size_bytes: 2 * 1024 * 1024,
                stack: TechStack::Rust,
                risk: RiskLevel::Safe,
                category: CleanupCategory::CompileCache,
                description: RuleDescription::R001,
                project_root: Some(root.clone()),
                last_modified: None,
            };
            let settings: AppSettings = AppSettings {
                scan_paths: vec![root.clone()],
                ..Default::default()
            };
            (target, item, settings)
        };

        let run = |settings: AppSettings, item: ScanItem| {
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let spawn = spawn_cleanup(settings, vec![item], cancel);
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                match poll_cleanup(&spawn.rx) {
                    CleanupPoll::Done(report, paths, delta) => return (report, paths, delta),
                    CleanupPoll::Disconnected => panic!("cleanup worker disconnected"),
                    _ if Instant::now() >= deadline => panic!("cleanup did not finish in 60s"),
                    _ => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        };

        // 1) Permanent delete (the shipped default: soft_delete = false).
        let (target, item, mut settings) = sample("permanent");
        settings.soft_delete = false;
        let (report, paths, delta) = run(settings, item);
        assert!(!target.exists(), "the sample directory must be gone");
        assert_eq!(report.success_count, 1, "failed: {:?}", report.failed);
        assert!(report.failed.is_empty(), "failed: {:?}", report.failed);
        assert!(report.freed_bytes >= 2 * 1024 * 1024);
        assert!(
            report.trashed_entries.is_empty(),
            "no soft delete was requested"
        );
        let message = i18n.cleanup_summary(&report, false, delta);
        println!("[permanent] removed={paths:?} delta={delta:?}\n  {message}");
        assert!(message.contains("共清理 1 项"), "{message}");
        assert!(message.contains("磁盘可用空间实际变化"), "{message}");

        // 2) Soft delete: the file must leave its place and land in the
        // recovery area with a restorable record.
        let (target, item, mut settings) = sample("soft");
        settings.soft_delete = true;
        let (report, _paths, delta) = run(settings, item);
        assert!(
            !target.exists(),
            "the sample must move into the recovery area"
        );
        assert_eq!(report.success_count, 1, "failed: {:?}", report.failed);
        assert_eq!(
            report.trashed_entries.len(),
            1,
            "{:?}",
            report.trashed_entries
        );
        let entry = &report.trashed_entries[0];
        assert!(
            entry.trash_path.exists(),
            "recovery copy missing: {:?}",
            entry.trash_path
        );
        let message = i18n.cleanup_summary(&report, true, delta);
        println!(
            "[soft] original={:?}\n  trash={:?} ({} bytes)\n  {message}",
            entry.original, entry.trash_path, entry.size_bytes
        );
        assert!(message.contains("回收区"), "{message}");

        // Keep the machine clean: everything the smoke test created — samples,
        // recovery-area copies, history records, the recovery index — lives
        // under `base`, and `isolated` removes that tree on drop (panic
        // included). Keep the explicit removal of the recovery copy anyway:
        // the assertion that it exists is what makes the soft-delete path
        // meaningful, and deleting it right after proves it was ours.
        let _ = if entry.trash_path.is_dir() {
            fs::remove_dir_all(&entry.trash_path)
        } else {
            fs::remove_file(&entry.trash_path)
        };
        drop(isolated);
        assert!(!base.exists(), "the isolated config/data tree must be gone");
    }
}

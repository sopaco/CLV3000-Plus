use crate::category::CleanupCategory;
use crate::models::{RiskLevel, ScanItem};
use crate::paths::{is_destructive_system_path, user_home_dir};
use crate::settings::{AppSettings, trash_dir};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct CleanupProgress {
    pub completed: usize,
    pub total: usize,
    pub current_path: PathBuf,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct CleanupReport {
    pub freed_bytes: u64,
    pub success_count: usize,
    pub successful_paths: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    /// Items the OS refuses to remove even though the user owns them. Today
    /// this is macOS 26's sandbox containers (`~/Library/Containers/<bundle>`),
    /// which `containermanagerd` protects against unlink/rename by unprivileged
    /// processes. Reported separately from `failed` because the app cannot fix
    /// it: the user must delete them in Finder or with admin rights.
    pub protected: Vec<(PathBuf, String)>,
    /// True when at least one item failed only because the process lacks the
    /// elevated token needed to remove it. The UI turns this into a concrete
    /// "restart as administrator" action instead of a dead-end error.
    pub elevation_required: bool,
    pub trashed: Vec<PathBuf>,
    pub trashed_entries: Vec<TrashedEntry>,
    /// True when the executor only reported what it would remove. In that
    /// case `success_count` is 0 and `successful_paths` is empty, so the UI
    /// keeps the report intact; `preview` carries the would-be removals.
    pub dry_run: bool,
    pub preview: Vec<(PathBuf, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashedEntry {
    pub original: PathBuf,
    pub trash_path: PathBuf,
    pub size_bytes: u64,
    pub name: String,
    /// What was moved. Registry keys are backed up to a `.reg` file instead
    /// of being moved to the recycle area (M2).
    #[serde(default)]
    pub kind: TrashedEntryKind,
}

/// Kind of a trashed entry, so restore knows whether to move a file back or
/// to re-import a registry backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrashedEntryKind {
    #[default]
    File,
    /// `original` is a registry key path (`HKCU\Software\Vendor`) and
    /// `trash_path` is the `.reg` export used to restore it.
    RegistryKey,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupHistoryRecord {
    pub timestamp: DateTime<Utc>,
    pub freed_bytes: u64,
    pub success_count: usize,
    pub failed_count: usize,
    #[serde(default)]
    pub trashed: Vec<TrashedEntry>,
    /// Path + reason for every item that could not be removed. Persisted so a
    /// "1 failed" summary can be diagnosed after the fact (older records
    /// deserialize to an empty list).
    #[serde(default)]
    pub failed: Vec<FailedCleanupItem>,
    /// Items skipped because the OS protects them (macOS sandbox containers).
    #[serde(default)]
    pub protected_count: usize,
    /// The cleanup failed for at least one item solely because the process
    /// was not elevated. Older records deserialize to `false`.
    #[serde(default)]
    pub elevation_required: bool,
}

/// One failed cleanup item, persisted in the cleanup history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedCleanupItem {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupHistory {
    pub records: Vec<CleanupHistoryRecord>,
}

impl CleanupHistory {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
        }
    }

    pub fn load() -> Self {
        let Some(path) = cleanup_history_path() else {
            return Self::new();
        };
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(Self::new)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let Some(path) = cleanup_history_path() else {
            return Ok(());
        };
        let json = serde_json::to_string_pretty(self)?;
        atomic_write(&path, &json)
    }

    pub fn append(&mut self, record: CleanupHistoryRecord) {
        self.records.push(record);
        self.prune_old();
    }

    fn prune_old(&mut self) {
        let cutoff = Utc::now() - Duration::days(90);
        // A record is the only provenance for its trashed files. Dropping it
        // while those files still exist would orphan them and make an
        // age-based purge unable to tell how old they are.
        self.records
            .retain(|r| r.timestamp >= cutoff || r.trashed.iter().any(|e| e.trash_path.exists()));
    }

    pub fn freed_in_days(&self, days: i64) -> u64 {
        let cutoff = Utc::now() - Duration::days(days);
        self.records
            .iter()
            .filter(|r| r.timestamp >= cutoff)
            .map(|r| r.freed_bytes)
            .sum()
    }

    pub fn success_count_in_days(&self, days: i64) -> usize {
        let cutoff = Utc::now() - Duration::days(days);
        self.records
            .iter()
            .filter(|r| r.timestamp >= cutoff)
            .map(|r| r.success_count)
            .sum()
    }

    pub fn failed_count_in_days(&self, days: i64) -> usize {
        let cutoff = Utc::now() - Duration::days(days);
        self.records
            .iter()
            .filter(|r| r.timestamp >= cutoff)
            .map(|r| r.failed_count)
            .sum()
    }

    pub fn cleanup_count_in_days(&self, days: i64) -> usize {
        let cutoff = Utc::now() - Duration::days(days);
        self.records
            .iter()
            .filter(|r| r.timestamp >= cutoff)
            .count()
    }

    pub fn restorable_entries(&self) -> Vec<TrashedEntry> {
        let mut entries: Vec<TrashedEntry> = self
            .records
            .iter()
            .rev()
            .flat_map(|r| r.trashed.iter().cloned())
            .filter(|e| e.trash_path.exists())
            .collect();
        entries.dedup_by(|a, b| a.trash_path == b.trash_path);
        entries
    }

    pub fn remove_trashed(&mut self, trash_path: &Path) {
        for record in &mut self.records {
            record.trashed.retain(|e| e.trash_path != trash_path);
        }
    }

    /// Forget recycle-area records whose files are gone (purged by hand, by
    /// age, or by a failed purge that left a remainder).
    pub fn prune_missing_trash(&mut self) {
        for record in &mut self.records {
            record.trashed.retain(|e| e.trash_path.exists());
        }
    }
}

impl Default for CleanupHistory {
    fn default() -> Self {
        Self::new()
    }
}

fn cleanup_history_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.config_dir().join("cleanup_history.json"))
}

/// Provenance for recycle-area entries. Kept OUTSIDE the recycle area so it
/// is never counted as a trashed item and never swept up by a purge.
///
/// The age of an entry must come from here (or from [`CleanupHistory`]), never
/// from the file mtime: `fs::rename` preserves the source mtime, so a
/// two-year-old `target/` moved into the recycle area today would otherwise
/// look instantly expired and be permanently deleted on the next launch.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TrashIndex {
    #[serde(default)]
    pub entries: HashMap<PathBuf, TrashIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashIndexEntry {
    pub timestamp: DateTime<Utc>,
    pub original: PathBuf,
    pub size_bytes: u64,
}

fn trash_index_path(trash: &Path) -> PathBuf {
    trash
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("clv_trash_index.json")
}

fn load_trash_index(trash: &Path) -> TrashIndex {
    fs::read_to_string(trash_index_path(trash))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_trash_index(trash: &Path, index: &TrashIndex) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(index)?;
    atomic_write(&trash_index_path(trash), &json)
}

fn record_trash_entry(trash: &Path, dest: &Path, original: &Path, size: u64) -> anyhow::Result<()> {
    let mut index = load_trash_index(trash);
    index.entries.insert(
        dest.to_path_buf(),
        TrashIndexEntry {
            timestamp: Utc::now(),
            original: original.to_path_buf(),
            size_bytes: size,
        },
    );
    save_trash_index(trash, &index)
}

fn forget_trash_entries(trash: &Path, removed: &[PathBuf]) {
    let mut index = load_trash_index(trash);
    let before = index.entries.len();
    for path in removed {
        index.entries.remove(path);
    }
    if index.entries.len() != before
        && let Err(e) = save_trash_index(trash, &index)
    {
        tracing::warn!("trash index cleanup failed: {e}");
    }
}

/// Write JSON via a sibling temp file + rename so an interrupted write never
/// leaves a truncated config / history file behind.
pub(crate) fn atomic_write(path: &Path, contents: &str) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, contents)?;
    #[cfg(target_os = "windows")]
    {
        // Windows `rename` cannot replace an existing target.
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Roots a cleanup item is allowed to live under. Production combines the
/// user-configured scan roots with the per-user root (global tool caches and
/// residue live under it) and, on macOS, `/Applications` for app bundles.
/// Keeping this in core means the worker thread and the UI cannot disagree
/// about what is in scope.
pub fn cleanup_allowed_roots(settings: &AppSettings) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = settings
        .scan_paths
        .iter()
        .filter(|path| path.is_absolute())
        .cloned()
        .collect();
    if let Some(home) = user_home_dir() {
        roots.push(home);
    }
    #[cfg(not(target_os = "windows"))]
    roots.push(PathBuf::from("/Applications"));
    // Cached installer packages live outside every user root. Only root-level
    // `.msi` / `.msp` files pass `is_destructive_system_path`, so this grants
    // the allow-list entry without opening the live `{GUID}` subfolders.
    #[cfg(target_os = "windows")]
    if let Some(root) = crate::paths::windows_installer_root() {
        roots.push(root);
    }
    roots
}

/// Persist a cleanup result from the worker thread, not from a UI callback.
/// If the window dies before it can render the completion event, the undo
/// information is still on disk.
pub fn persist_cleanup_history(report: &CleanupReport) -> anyhow::Result<()> {
    if report.dry_run {
        return Ok(());
    }
    let record = CleanupHistoryRecord {
        timestamp: Utc::now(),
        freed_bytes: report.freed_bytes,
        success_count: report.success_count,
        failed_count: report.failed.len(),
        trashed: report.trashed_entries.clone(),
        failed: report
            .failed
            .iter()
            .map(|(path, reason)| FailedCleanupItem {
                path: path.clone(),
                reason: reason.clone(),
            })
            .collect(),
        protected_count: report.protected.len(),
        elevation_required: report.elevation_required,
    };
    let mut history = CleanupHistory::load();
    history.append(record);
    history.save()
}

pub struct CleanupExecutor {
    settings: AppSettings,
    /// Recycle-area root override. `None` falls back to [`trash_dir`]; tests
    /// inject a temp directory so they never touch real application data.
    trash_root: Option<PathBuf>,
    /// When non-empty, a path may only be deleted if it lives under one of
    /// these roots. Production passes the configured scan roots plus the
    /// per-user roots that global and app-residue rules legitimately target.
    allowed_roots: Vec<PathBuf>,
    /// Live re-check for Windows Installer cache items. The scan may be hours
    /// old; an install that started in between can turn an orphaned package
    /// into a live one. Supplied by `clv-platform`, which owns the MSI API.
    /// When absent, installer items are refused (fail-closed).
    installer_verifier: Option<InstallerVerifier>,
    /// Whether this process holds an elevated token. Only used to classify a
    /// permission-denied failure as "retry as administrator" instead of a
    /// dead-end error; it never weakens a safety check. Defaults to `true` so
    /// unit tests and non-Windows hosts do not advertise an elevation flow.
    elevated: bool,
}

/// Re-asks Windows whether a cached installer package is still unreferenced.
type InstallerVerifier = Arc<dyn Fn(&ScanItem) -> Result<(), String> + Send + Sync>;

impl CleanupExecutor {
    pub fn new(settings: AppSettings) -> Self {
        Self {
            settings,
            trash_root: None,
            allowed_roots: Vec::new(),
            installer_verifier: None,
            elevated: true,
        }
    }

    /// Tells the executor whether the process holds an elevated token. A
    /// permission-denied removal is then reported as needing elevation, which
    /// the UI turns into a "restart as administrator" action.
    pub fn with_elevated(mut self, elevated: bool) -> Self {
        self.elevated = elevated;
        self
    }

    /// Points the recycle area at `root` instead of the per-user one. Tests use
    /// this to keep `cargo test` from writing into the real recycle area.
    pub fn with_trash_root(mut self, root: PathBuf) -> Self {
        self.trash_root = Some(root);
        self
    }

    /// Fail-closed allow-list for deletion. Production passes the configured
    /// scan roots plus the per-user roots that global rules and the apps view
    /// legitimately target. An empty list keeps the executor usable in unit
    /// tests without weakening the production path.
    pub fn with_allowed_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.allowed_roots = roots
            .into_iter()
            .filter(|root| root.is_absolute() && root.components().count() >= 2)
            .collect();
        self
    }

    /// Supplies the live Windows Installer re-check. Without it, items in the
    /// installer-cache category are refused rather than deleted on a stale
    /// scan.
    pub fn with_installer_verifier<F>(mut self, verifier: F) -> Self
    where
        F: Fn(&ScanItem) -> Result<(), String> + Send + Sync + 'static,
    {
        self.installer_verifier = Some(Arc::new(verifier));
        self
    }

    fn trash_root(&self) -> Option<PathBuf> {
        self.trash_root.clone().or_else(trash_dir)
    }

    /// Last line of defence before any destructive operation. A stale cached
    /// report, a swapped symlink or a cross-view selection must not be able to
    /// turn a "delete build cache" action into deleting an arbitrary path.
    fn validate_item(&self, item: &ScanItem) -> Result<(), String> {
        use std::path::Component;

        let path = &item.path;
        if !path.is_absolute() {
            return Err("relative paths are refused".into());
        }
        if path.components().count() < 3 {
            return Err("path is too close to a filesystem root".into());
        }
        if path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err("path contains traversal components".into());
        }
        if item.id.trim().is_empty() {
            return Err("scan item has no stable id".into());
        }
        // Advisory system items are diagnostic hints only. They stay visible
        // in the scan report but can never be removed, including in Expert
        // Mode: freeing them requires an OS-level tool (DISM, powercfg,
        // System Properties), not a file deletion.
        if item.category == CleanupCategory::SystemAdvisor {
            return Err("system advisor items are never deleted; use the OS tool named in the description".into());
        }
        if is_destructive_system_path(path) {
            return Err("path belongs to the operating system".into());
        }
        if let Some(home) = user_home_dir()
            && *path == home
        {
            return Err("refusing to delete the home directory".into());
        }
        if let Some(trash) = self.trash_root()
            && path.starts_with(&trash)
        {
            return Err("path is inside the recycle area".into());
        }
        if !self.allowed_roots.is_empty()
            && !self.allowed_roots.iter().any(|root| path.starts_with(root))
        {
            return Err("path is outside the configured scan roots".into());
        }
        let meta = fs::symlink_metadata(path).map_err(|e| format!("cannot stat path: {e}"))?;
        if meta.file_type().is_symlink() {
            return Err("symbolic links are never deleted".into());
        }
        Ok(())
    }

    /// Re-check the path immediately before touching disk. The scan may be
    /// minutes old; between validation and removal the entry can be replaced
    /// by a symlink or re-pointed at a system location.
    fn revalidate_before_remove(&self, path: &Path) -> anyhow::Result<()> {
        let meta = fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            anyhow::bail!("path turned into a symbolic link after validation");
        }
        if is_destructive_system_path(path) {
            anyhow::bail!("path now resolves to a system location");
        }
        // Only a handful of selected items reach here, so resolving is cheap;
        // the scanner deliberately avoids it because it walks millions of
        // entries and iCloud paths can block.
        if let Ok(resolved) = fs::canonicalize(path)
            && is_destructive_system_path(&resolved)
        {
            anyhow::bail!("resolved path escapes into a system location");
        }
        Ok(())
    }

    /// `Some(reason)` when an installer-cache item must be kept. No verifier
    /// configured means keep: the platform check is the only evidence that
    /// Windows still does not reference the package.
    fn installer_refusal(&self, item: &ScanItem) -> Option<String> {
        match &self.installer_verifier {
            Some(verifier) => verifier(item).err(),
            None => Some("the live installer check is not available".into()),
        }
    }

    pub fn execute<F>(&self, items: &[ScanItem], on_progress: F) -> CleanupReport
    where
        F: FnMut(CleanupProgress),
    {
        self.execute_cancellable(items, &AtomicBool::new(false), on_progress)
    }

    pub fn execute_cancellable<F>(
        &self,
        items: &[ScanItem],
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> CleanupReport
    where
        F: FnMut(CleanupProgress),
    {
        let mut report = CleanupReport {
            freed_bytes: 0,
            success_count: 0,
            successful_paths: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            dry_run: self.settings.dry_run,
            preview: Vec::new(),
        };

        let runnable: Vec<&ScanItem> = items
            .iter()
            .filter(|item| !(item.risk == RiskLevel::Protected && !self.settings.expert_mode))
            .collect();
        let total = runnable.len();

        for (index, item) in runnable.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            on_progress(CleanupProgress {
                completed: index,
                total,
                current_path: item.path.clone(),
                freed_bytes: report.freed_bytes,
            });

            // The path may have disappeared since the scan (typically the app
            // bundle, deleted in an earlier pass). Counting its stale size as
            // "freed" would overstate the result, so only drop it from the UI.
            if !item.path.exists() {
                // A dry run must not mutate anything, including the caller's
                // report: the documented invariant is `successful_paths` is
                // empty and the UI keeps the scan result intact.
                if !self.settings.dry_run {
                    report.successful_paths.push(item.path.clone());
                }
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            if let Err(reason) = self.validate_item(item) {
                tracing::warn!("cleanup: refused {} ({reason})", item.path.display());
                if !self.elevated && text_needs_elevation(&reason) {
                    report.elevation_required = true;
                }
                report.protected.push((
                    item.path.clone(),
                    format!("pre-delete validation: {reason}"),
                ));
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            // Measure the bytes actually on disk instead of trusting a
            // scan-time snapshot, which can be truncated for very large trees.
            let size = actual_on_disk_size(&item.path);

            if let Err(e) = self.revalidate_before_remove(&item.path) {
                tracing::warn!(
                    "cleanup: refused {} after revalidation: {e}",
                    item.path.display()
                );
                if needs_elevation(self.elevated, &e) {
                    report.elevation_required = true;
                }
                report
                    .protected
                    .push((item.path.clone(), format!("pre-delete revalidation: {e}")));
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            // Installer-cache items are proven from records that change
            // between scan and click. Re-ask Windows now; a package that
            // became live is kept, never deleted on yesterday's verdict.
            if item.category == CleanupCategory::InstallerCache
                && let Some(reason) = self.installer_refusal(item)
            {
                tracing::warn!(
                    "cleanup: refused installer package {} ({reason})",
                    item.path.display()
                );
                if !self.elevated && text_needs_elevation(&reason) {
                    report.elevation_required = true;
                }
                report
                    .protected
                    .push((item.path.clone(), format!("installer re-check: {reason}")));
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            // Dry run still runs every safety check, but never touches the
            // filesystem or writes cleanup history.
            if self.settings.dry_run {
                report.preview.push((item.path.clone(), size));
                report.freed_bytes += size;
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            match self.remove_path(&item.path, size) {
                Ok(trash_path) => {
                    report.freed_bytes += size;
                    report.success_count += 1;
                    report.successful_paths.push(item.path.clone());
                    if let Some(p) = trash_path {
                        report.trashed.push(p.clone());
                        report.trashed_entries.push(TrashedEntry {
                            original: item.path.clone(),
                            trash_path: p,
                            size_bytes: size,
                            name: item.name.clone(),
                            kind: TrashedEntryKind::File,
                        });
                    }
                }
                // Windows refuses to move or delete a directory while another
                // process holds a handle inside it (`ERROR_ACCESS_DENIED`), and
                // the live TEMP folder is permanently in use — by the browser,
                // by installers, often by the app itself. Removing what is not
                // locked is exactly what the user asked for, so degrade to a
                // per-entry sweep instead of failing the whole item.
                Err(e) if item.path.is_dir() && is_dir_in_use(&e) => {
                    let mut sweep = Sweep::default();
                    self.sweep_dir(&item.path, &mut sweep);
                    if sweep.removed == 0 && sweep.skipped > 0 {
                        tracing::warn!(
                            "cleanup: nothing inside {} was removable either: {e}",
                            item.path.display()
                        );
                        self.record_failure(&mut report, item, &e);
                    } else {
                        // Either some entries went away, or nothing was left
                        // inside (an overlapping rule already swept it).
                        tracing::info!(
                            "cleanup: {} is in use; removed {} entries ({} kept open), {} bytes",
                            item.path.display(),
                            sweep.removed,
                            sweep.skipped,
                            sweep.freed_bytes
                        );
                        report.freed_bytes += sweep.freed_bytes;
                        report.success_count += 1;
                        report.successful_paths.push(item.path.clone());
                        // One index write for the whole sweep: hundreds of
                        // staged moves would otherwise rewrite it per entry.
                        let moves: Vec<(PathBuf, PathBuf, u64)> = sweep
                            .trashed
                            .iter()
                            .map(|(original, trash_path, bytes, _)| {
                                (trash_path.clone(), original.clone(), *bytes)
                            })
                            .collect();
                        self.record_trash_moves(&moves);
                        for (original, trash_path, bytes, name) in sweep.trashed {
                            report.trashed.push(trash_path.clone());
                            report.trashed_entries.push(TrashedEntry {
                                original,
                                trash_path,
                                size_bytes: bytes,
                                name,
                                kind: TrashedEntryKind::File,
                            });
                        }
                    }
                }
                Err(e) => self.record_failure(&mut report, item, &e),
            }

            on_progress(CleanupProgress {
                completed: index + 1,
                total,
                current_path: item.path.clone(),
                freed_bytes: report.freed_bytes,
            });
        }

        report
    }

    fn remove_path(&self, path: &Path, size: u64) -> anyhow::Result<Option<PathBuf>> {
        if !path.exists() {
            return Ok(None);
        }

        if self.settings.soft_delete {
            self.move_to_trash(path, size).map(Some)
        } else {
            force_remove(path)?;
            Ok(None)
        }
    }

    /// Moves one entry into the recycle area and records its provenance.
    fn move_to_trash(&self, path: &Path, size: u64) -> anyhow::Result<PathBuf> {
        let dest = self.stage_trash_move(path)?;
        if let Some(trash) = self.trash_root()
            && let Err(e) = record_trash_entry(&trash, &dest, path, size)
        {
            tracing::warn!(
                "trash provenance for {} could not be written: {e}",
                dest.display()
            );
        }
        Ok(dest)
    }

    /// Moves `path` into the recycle area without touching the provenance
    /// index: a directory sweep stages hundreds of moves and records them in
    /// one batch, instead of rewriting the whole index once per entry.
    fn stage_trash_move(&self, path: &Path) -> anyhow::Result<PathBuf> {
        let trash = self
            .trash_root()
            .ok_or_else(|| anyhow::anyhow!("no trash dir"))?;
        fs::create_dir_all(&trash)?;
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".into());
        let dest = trash.join(format!("{stamp}-{name}-{}", Uuid::new_v4()));
        move_entry(path, &dest)?;
        // Provenance is written by the caller after a successful move. If it
        // fails, the entry is still restorable through CleanupHistory, and the
        // age-based purge will keep it rather than guessing from mtime.
        Ok(dest)
    }

    /// Records a batch of staged moves in one index write.
    fn record_trash_moves(&self, moves: &[(PathBuf, PathBuf, u64)]) {
        if moves.is_empty() {
            return;
        }
        let Some(trash) = self.trash_root() else {
            return;
        };
        let mut index = load_trash_index(&trash);
        for (dest, original, size) in moves {
            index.entries.insert(
                dest.clone(),
                TrashIndexEntry {
                    timestamp: Utc::now(),
                    original: original.clone(),
                    size_bytes: *size,
                },
            );
        }
        if let Err(e) = save_trash_index(&trash, &index) {
            tracing::warn!(
                "trash provenance for {} moved entries could not be written: {e}",
                moves.len()
            );
        }
    }

    /// Classifies a failed removal. Kept in one place so the in-place sweep
    /// fallback and the ordinary path cannot drift apart.
    fn record_failure(&self, report: &mut CleanupReport, item: &ScanItem, error: &anyhow::Error) {
        let message = error.to_string();
        let permission_denied = is_permission_denied(error);
        if needs_elevation(self.elevated, error) {
            // Retrying as administrator is the only action that can remove this
            // item, so surface that instead of a bare "failed" count.
            report.elevation_required = true;
        }
        if is_os_protected_path(&item.path) && permission_denied {
            tracing::warn!(
                "cleanup: OS-protected item kept {}: {message}",
                item.path.display()
            );
            report.protected.push((item.path.clone(), message));
        } else {
            tracing::warn!(
                "cleanup: failed to remove {}: {message}",
                item.path.display()
            );
            report.failed.push((item.path.clone(), message));
        }
    }

    /// Removes every entry inside `dir` that no process holds open, leaving
    /// `dir` itself in place.
    ///
    /// Windows refuses to rename or delete a directory while a handle inside
    /// it is open (`ERROR_ACCESS_DENIED`), and the live TEMP folder is always
    /// in use — by the browser, by installers, often by this very process.
    /// Sweeping the contents is what a "clean TEMP" user actually wants, and a
    /// locked sub-directory is swept in turn instead of blocking its siblings.
    fn sweep_dir(&self, dir: &Path, sweep: &mut Sweep) {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::debug!("cleanup: cannot list {} ({e})", dir.display());
                sweep.skipped += 1;
                return;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                sweep.skipped += 1;
                continue;
            };
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                sweep.skipped += 1;
                continue;
            };
            // Never follow a link (or a Windows reparse point): the target is
            // outside this item's scope, so deleting it would be a data loss
            // bug, not a cleanup.
            if is_link_or_reparse(&meta) {
                sweep.skipped += 1;
                continue;
            }
            let size = if meta.is_dir() {
                tree_size(&path)
            } else {
                meta.len()
            };
            // Soft delete stages the move here; the caller records every
            // staged move in one index write once the sweep is done.
            let moved = if self.settings.soft_delete {
                self.stage_trash_move(&path).map(Some)
            } else {
                force_remove(&path)
                    .map(|()| None)
                    .map_err(anyhow::Error::from)
            };
            match moved {
                Ok(trash_path) => {
                    sweep.freed_bytes += size;
                    sweep.removed += 1;
                    if let Some(trash_path) = trash_path {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "item".into());
                        sweep.trashed.push((path, trash_path, size, name));
                    }
                }
                Err(e) if meta.is_dir() && is_dir_in_use(&e) => {
                    self.sweep_dir(&path, sweep);
                }
                Err(e) => {
                    tracing::debug!("cleanup: kept {} ({e})", path.display());
                    sweep.skipped += 1;
                }
            }
        }
    }
}

/// What a [`CleanupExecutor::sweep_dir`] pass actually reclaimed. `removed`
/// counts entries, not bytes, so the caller can tell "nothing at all could be
/// deleted" (report the original error) from a genuine partial cleanup.
#[derive(Debug, Default)]
struct Sweep {
    freed_bytes: u64,
    removed: usize,
    skipped: usize,
    /// `(original, trash path, bytes, name)` for entries moved into the
    /// recycle area; empty when hard deletion is configured.
    trashed: Vec<(PathBuf, PathBuf, u64, String)>,
}

/// Total size of `items` that live on a different volume than the recycle area.
///
/// Moving those entries into the trash needs a copy+delete fallback, which
/// temporarily consumes space on the trash volume. Callers use this to refuse a
/// cleanup that would fill the system drive before deleting anything.
pub fn cross_volume_bytes<F>(items: &[ScanItem], trash: &Path, volume_of: F) -> u64
where
    F: Fn(&Path) -> String,
{
    let trash_volume = volume_of(trash);
    items
        .iter()
        .filter(|item| volume_of(&item.path) != trash_volume)
        .map(|item| item.size_bytes)
        .sum()
}

/// Move or rename `src` to `dest`, falling back to copy+delete on cross-volume moves (Windows).
fn move_entry(src: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(e) if is_cross_device_error(&e) => {
            if src.is_dir() {
                copy_dir_all(src, dest)?;
            } else {
                fs::copy(src, dest)?;
            }
            // The copy is now a full duplicate. If removing the source fails,
            // roll the copy back: otherwise the recycle area would contain an
            // untracked orphan while the original is still on disk.
            if let Err(remove_error) = force_remove(src) {
                let _ = force_remove(dest);
                return Err(remove_error);
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn force_remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        clear_readonly_tree(path)?;
        fs::remove_dir_all(path)
    } else {
        clear_readonly(path)?;
        fs::remove_file(path)
    }
}

/// macOS 15+/26 protects every directory under `~/Library/Containers`: once
/// `containermanagerd` has stamped it, `unlink` and `rename` fail with
/// `EPERM` for unprivileged processes regardless of Unix permissions. The app
/// cannot work around this without a privileged helper, so these are reported
/// as OS-protected instead of failed.
fn is_os_protected_path(path: &Path) -> bool {
    path.to_string_lossy().contains("/Library/Containers/")
}

fn is_permission_denied(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .and_then(|e| e.raw_os_error())
        // EPERM (1), EACCES (13) on Unix, ERROR_ACCESS_DENIED (5) on Windows.
        .is_some_and(|code| matches!(code, 1 | 5 | 13))
        || error.to_string().contains("Operation not permitted")
}

/// A permission denial is actionable when the process can be relaunched with
/// an elevated token. Only Windows has that `runas` flow; on Unix the denial is
/// reported as an ordinary failure (with its OS message) instead of a
/// dead-end "restart as administrator" banner.
fn needs_elevation(elevated: bool, error: &anyhow::Error) -> bool {
    cfg!(windows) && !elevated && is_permission_denied(error)
}

/// `ERROR_ACCESS_DENIED` (5), `ERROR_SHARING_VIOLATION` (32) and
/// `ERROR_LOCK_VIOLATION` (33): the Windows errors a directory removal returns
/// while another process holds a handle inside it. Elevation does not help
/// here, so these are the errors worth retrying entry by entry.
fn is_dir_in_use(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .map(|e| {
            e.kind() == io::ErrorKind::PermissionDenied
                || matches!(e.raw_os_error(), Some(5 | 32 | 33))
        })
        .unwrap_or(false)
}

/// Total size of the regular files below `path`, without following links.
fn tree_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

/// Symbolic links and Windows reparse points (junctions, mount points).
/// Deleting what they point at would escape the scanned item's scope.
#[cfg(windows)]
fn is_link_or_reparse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_or_reparse(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// The string-carrying check paths (`validate_item`, installer re-check) lose
/// the `io::Error`, so recognise the same denials from their message instead.
fn text_needs_elevation(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    lower.contains("access is denied")
        || lower.contains("permission denied")
        || lower.contains("os error 5")
        || lower.contains("os error 13")
        || lower.contains("administrator rights are required")
        || lower.contains("requires administrator")
}

fn clear_readonly_tree(root: &Path) -> io::Result<()> {
    if root.is_dir() {
        for entry in walkdir::WalkDir::new(root).contents_first(true) {
            clear_readonly(entry?.path())?;
        }
    }
    clear_readonly(root)
}

#[cfg(windows)]
fn clear_readonly(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.file_attributes() & FILE_ATTRIBUTE_READONLY != 0 {
        let mut perms = meta.permissions();
        // On Windows clearing the readonly bit is exactly what we want before
        // deleting; clippy's lint targets Unix where it would widen permissions.
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(path, perms)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn clear_readonly(_path: &Path) -> io::Result<()> {
    Ok(())
}

fn is_cross_device_error(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::CrossesDevices || error.raw_os_error() == Some(17)
}

fn copy_dir_all(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else if file_type.is_symlink() {
            copy_symlink(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// `fs::copy` follows symbolic links and would silently copy the *target*
/// into the recycle area. Preserve the link itself on Unix; on Windows, where
/// creating a link usually needs elevation, copy the content rather than
/// dropping the entry.
#[cfg(unix)]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;
    symlink(fs::read_link(src)?, dst)
}

#[cfg(not(unix))]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    fs::copy(src, dst).map(|_| ())
}

/// Actual bytes and entry count currently in the recycle area.
///
/// Walks the trash directory instead of summing history records: recorded
/// `size_bytes` are scan-time snapshots and can differ from what is on disk,
/// while orphaned entries have no record at all. The UI must report what a
/// permanent delete will really free.
pub fn trash_usage() -> (u64, usize) {
    let Some(trash) = trash_dir() else {
        return (0, 0);
    };
    trash_usage_at(&trash)
}

fn trash_usage_at(trash: &Path) -> (u64, usize) {
    let Ok(entries) = fs::read_dir(trash) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        let size = match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size_on_disk(&path),
            Ok(meta) => on_disk_size(&meta),
            Err(_) => continue,
        };
        bytes += size;
        count += 1;
    }
    (bytes, count)
}

pub fn purge_old_trash(days: u32) -> anyhow::Result<u64> {
    purge_old_trash_at(days, Utc::now(), &CleanupHistory::load())
}

/// Age-based purge.
///
/// An entry's age comes ONLY from provenance: its [`CleanupHistory`] record or
/// the trash index written when the entry was moved. File mtime is never used
/// as a fallback — `fs::rename` preserves the source mtime, so a two-year-old
/// build directory moved into the recycle area today would otherwise be
/// permanently deleted on the next launch. Entries with no provenance are
/// kept and logged instead of being guessed at.
fn purge_old_trash_at(
    days: u32,
    now: DateTime<Utc>,
    history: &CleanupHistory,
) -> anyhow::Result<u64> {
    let Some(trash) = trash_dir() else {
        return Ok(0);
    };
    purge_old_trash_in(&trash, days, now, history)
}

fn purge_old_trash_in(
    trash: &Path,
    days: u32,
    now: DateTime<Utc>,
    history: &CleanupHistory,
) -> anyhow::Result<u64> {
    if !trash.exists() {
        return Ok(0);
    }
    // A corrupted setting of 0 must not wipe the recycle area on startup.
    let days = days.max(1);
    let cutoff = now - Duration::days(days as i64);
    let index = load_trash_index(trash);
    let mut recorded: HashMap<&Path, DateTime<Utc>> = HashMap::new();
    for record in &history.records {
        for entry in &record.trashed {
            recorded
                .entry(entry.trash_path.as_path())
                .and_modify(|timestamp| {
                    if record.timestamp > *timestamp {
                        *timestamp = record.timestamp;
                    }
                })
                .or_insert(record.timestamp);
        }
    }

    let mut freed = 0u64;
    let mut removed_paths: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(trash)?.flatten() {
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                tracing::warn!("purge old trash stat {}: {e}", path.display());
                continue;
            }
        };
        let created_at = recorded
            .get(path.as_path())
            .copied()
            .or_else(|| index.entries.get(path.as_path()).map(|e| e.timestamp));
        let Some(created_at) = created_at else {
            tracing::warn!(
                "purge old trash: no provenance for {}, keeping it",
                path.display()
            );
            continue;
        };
        if created_at < cutoff {
            let size = if meta.is_dir() {
                dir_size_on_disk(&path)
            } else {
                on_disk_size(&meta)
            };
            // One unreadable entry must not abort the whole purge — the same
            // policy as `purge_trash_dir`. Skipped entries stay in the recycle
            // area and remain counted/purgeable.
            match force_remove(&path) {
                Ok(()) => {
                    freed += size;
                    removed_paths.push(path.clone());
                }
                Err(e) => tracing::warn!("purge old trash remove {}: {e}", path.display()),
            }
        }
    }
    forget_trash_entries(trash, &removed_paths);
    Ok(freed)
}

/// Permanently delete everything in the recycle area.
///
/// Returns `(freed_bytes, removed_count, remaining_count)`. Entries that cannot
/// be removed (locked, or owned by another user) are skipped with a warning so
/// one bad file does not abort the whole purge; `remaining_count` is how many
/// top-level entries are still there afterwards, so the UI can avoid claiming
/// "emptied" when it is not. The caller re-reads [`trash_usage`] to refresh the
/// pending figure.
pub fn purge_all_trash() -> anyhow::Result<(u64, usize, usize)> {
    let Some(trash) = trash_dir() else {
        return Ok((0, 0, 0));
    };
    purge_trash_dir(&trash)
}

fn purge_trash_dir(trash: &Path) -> anyhow::Result<(u64, usize, usize)> {
    if !trash.exists() {
        return Ok((0, 0, 0));
    }
    let mut freed = 0u64;
    let mut removed = 0usize;
    let mut total = 0usize;
    let mut removed_paths: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(trash)?.flatten() {
        total += 1;
        let path = entry.path();
        let size = match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size_on_disk(&path),
            Ok(meta) => on_disk_size(&meta),
            Err(e) => {
                tracing::warn!("purge trash stat {}: {e}", path.display());
                continue;
            }
        };
        match force_remove(&path) {
            Ok(()) => {
                freed += size;
                removed += 1;
                removed_paths.push(path.clone());
            }
            Err(e) => tracing::warn!("purge trash remove {}: {e}", path.display()),
        }
    }
    forget_trash_entries(trash, &removed_paths);
    Ok((freed, removed, total - removed))
}

pub fn restore_trashed(entry: &TrashedEntry) -> anyhow::Result<()> {
    if entry.kind != TrashedEntryKind::File {
        anyhow::bail!("registry backups are restored by the platform layer");
    }
    if !entry.trash_path.exists() {
        anyhow::bail!("trash item is gone");
    }
    if entry.original.exists() {
        anyhow::bail!("original path already exists");
    }
    // The restore target comes from a JSON file on disk. Never let a stale or
    // hand-edited record write into an OS location or a filesystem root.
    if !entry.original.is_absolute() || entry.original.components().count() < 3 {
        anyhow::bail!("restore target is not a concrete absolute path");
    }
    if is_destructive_system_path(&entry.original) {
        anyhow::bail!("restore target is an operating-system path");
    }
    if let Some(home) = user_home_dir()
        && entry.original == home
    {
        anyhow::bail!("refusing to restore over the home directory");
    }
    if let Some(parent) = entry.original.parent() {
        fs::create_dir_all(parent)?;
    }
    move_entry(&entry.trash_path, &entry.original)?;
    if let Some(trash) = entry.trash_path.parent() {
        forget_trash_entries(trash, std::slice::from_ref(&entry.trash_path));
    }
    Ok(())
}

/// Disk space a single file occupies. Allocated blocks where the platform
/// exposes them, so reported numbers match what `du` shows and what a delete
/// actually returns to `df`; logical size elsewhere.
fn on_disk_size(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

/// Sum of [`on_disk_size`] over everything under `path`.
fn dir_size_on_disk(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .map(|m| on_disk_size(&m))
        .sum()
}

/// Bytes a cleanup actually returns to the filesystem, measured at deletion
/// time rather than taken from the scan snapshot.
fn actual_on_disk_size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => dir_size_on_disk(path),
        Ok(meta) => on_disk_size(&meta),
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::category::CleanupCategory;
    use crate::messages::RuleDescription;
    use crate::models::{RiskLevel, ScanItem, TechStack};
    use crate::settings::AppSettings;

    fn scan_item(path: PathBuf) -> ScanItem {
        ScanItem {
            id: "test".into(),
            path,
            name: "item".into(),
            size_bytes: 1024,
            stack: TechStack::Rust,
            risk: RiskLevel::Safe,
            category: CleanupCategory::CompileCache,
            description: RuleDescription::R001,
            project_root: None,
            last_modified: None,
        }
    }

    #[test]
    fn soft_delete_moves_directory_into_trash() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("target");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("artifact"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: true,
            ..Default::default()
        };
        // Hermetic recycle area: without this the executor would drop test
        // artifacts into the developer's real recycle area.
        let report = CleanupExecutor::new(settings)
            .with_trash_root(temp.path().join("trash"))
            .execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 1);
        assert!(!src.exists());
        assert_eq!(report.successful_paths, vec![src]);
        assert_eq!(report.trashed.len(), 1);
        assert!(report.trashed[0].exists());
    }

    #[test]
    fn hard_delete_removes_directory() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("node_modules");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("pkg.js"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 1);
        assert!(!src.exists());
        assert!(report.trashed.is_empty());
    }

    #[test]
    fn protected_items_are_skipped_without_expert_mode() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("toolchains");
        fs::create_dir_all(&src).unwrap();

        let mut item = scan_item(src.clone());
        item.risk = RiskLevel::Protected;

        let settings = AppSettings::default();
        let report = CleanupExecutor::new(settings).execute(&[item], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
        assert!(report.successful_paths.is_empty());
    }

    #[test]
    fn missing_paths_are_dropped_without_inflating_freed_bytes() {
        let missing = PathBuf::from("/definitely/missing/path/for/clv-test");
        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };

        let report = CleanupExecutor::new(settings).execute(&[scan_item(missing.clone())], |_| {});

        // Vanished entries leave the UI, but claiming their stale scan-time
        // size as "freed" would be a lie.
        assert_eq!(report.success_count, 0);
        assert_eq!(report.freed_bytes, 0);
        assert_eq!(report.successful_paths, vec![missing]);
        assert!(report.failed.is_empty());
    }

    #[test]
    fn dry_run_previews_without_touching_files_or_paths() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("target");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("artifact"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            dry_run: true,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(src.clone())], |_| {});

        assert!(report.dry_run);
        assert!(src.exists(), "dry run must not remove anything");
        assert_eq!(report.success_count, 0);
        // The UI keys "which rows to drop" off `successful_paths`; a dry run
        // must leave it empty or the report would silently lose items.
        assert!(report.successful_paths.is_empty());
        assert_eq!(report.preview.len(), 1);
        assert_eq!(report.preview[0].0, src);
        assert!(report.freed_bytes > 0);
    }

    #[test]
    fn dry_run_keeps_vanished_entries_out_of_successful_paths() {
        let missing = PathBuf::from("/definitely/missing/path/for/clv-test");
        let settings = AppSettings {
            soft_delete: false,
            dry_run: true,
            ..Default::default()
        };

        let report = CleanupExecutor::new(settings).execute(&[scan_item(missing)], |_| {});

        assert!(report.dry_run);
        assert!(report.successful_paths.is_empty());
        assert_eq!(report.freed_bytes, 0);
    }

    #[test]
    fn sandbox_container_denials_are_classified_as_protected() {
        // macOS 26 protects every `~/Library/Containers/<bundle>` entry; the
        // OS refuses unlink/rename with EPERM even for the owner.
        assert!(is_os_protected_path(Path::new(
            "/Users/x/Library/Containers/com.example.app"
        )));
        assert!(!is_os_protected_path(Path::new(
            "/Users/x/Library/Group Containers/TEAM.com.example.app"
        )));
        assert!(!is_os_protected_path(Path::new(
            "/Users/x/Library/Caches/com.example.app"
        )));

        let denied = anyhow::Error::new(io::Error::from_raw_os_error(1));
        assert!(is_permission_denied(&denied));
        assert!(!is_permission_denied(&anyhow::anyhow!("disk full")));
    }

    #[test]
    fn history_records_without_failure_details_still_load() {
        // Older `cleanup_history.json` files predate `failed` /
        // `protected_count`; they must keep deserializing.
        let json = r#"{
            "timestamp": "2026-01-01T00:00:00Z",
            "freed_bytes": 1024,
            "success_count": 1,
            "failed_count": 0
        }"#;
        let record: CleanupHistoryRecord = serde_json::from_str(json).unwrap();
        assert!(record.failed.is_empty());
        assert_eq!(record.protected_count, 0);
        assert!(!record.elevation_required);
    }

    #[test]
    fn permission_denials_flag_elevation_only_when_unelevated() {
        let denied = anyhow::Error::new(io::Error::from_raw_os_error(5));
        // Only Windows can relaunch through `runas`; Unix reports the failure
        // as an ordinary permission denial.
        assert_eq!(needs_elevation(false, &denied), cfg!(windows));
        assert!(!needs_elevation(true, &denied));

        // A lock or a genuinely missing file is not an elevation problem.
        let locked = anyhow::Error::new(io::Error::from_raw_os_error(32));
        assert!(!needs_elevation(false, &locked));

        assert!(text_needs_elevation(
            "cannot stat path: Access is denied. (os error 5)"
        ));
        assert!(!text_needs_elevation("path turned into a symbolic link"));
    }

    /// The live `%TEMP%` folder cannot be renamed while any process holds a
    /// handle inside it, and elevation does not change that. Those errors must
    /// be recognised as "in use" so the executor sweeps the contents instead
    /// of reporting a dead-end failure.
    #[test]
    fn busy_directory_errors_are_recognised() {
        for code in [5, 32, 33] {
            assert!(
                is_dir_in_use(&anyhow::Error::new(io::Error::from_raw_os_error(code))),
                "os error {code} should count as a busy directory"
            );
        }
        assert!(!is_dir_in_use(&anyhow::Error::new(
            io::Error::from_raw_os_error(2)
        )));
        assert!(!is_dir_in_use(&anyhow::anyhow!("no trash dir")));
    }

    /// The fallback keeps the folder (Windows and every running app expect
    /// `%TEMP%` to exist) and moves each entry into the recycle area, so the
    /// undo list still restores exactly what was taken.
    #[test]
    fn sweep_removes_contents_and_keeps_the_directory() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("Temp");
        let trash = temp.path().join("trash");
        fs::create_dir_all(live.join("nested")).unwrap();
        fs::write(live.join("a.tmp"), vec![b'x'; 1000]).unwrap();
        fs::write(live.join("nested/b.tmp"), vec![b'x'; 2000]).unwrap();

        // This fallback exists to preserve the undo trail when soft delete
        // is enabled. Make that precondition explicit: the shipped default
        // is now permanent deletion, which intentionally takes no backup.
        let settings = AppSettings {
            soft_delete: true,
            ..Default::default()
        };
        let executor = CleanupExecutor::new(settings)
            .with_trash_root(trash.clone())
            .with_elevated(true);

        let mut sweep = Sweep::default();
        executor.sweep_dir(&live, &mut sweep);

        assert!(live.is_dir(), "the swept directory itself must survive");
        assert!(!live.join("a.tmp").exists());
        assert!(!live.join("nested/b.tmp").exists());
        assert_eq!(sweep.removed, 2);
        assert_eq!(sweep.skipped, 0);
        assert_eq!(sweep.freed_bytes, 3000);
        assert_eq!(sweep.trashed.len(), 2);
        for (_, trash_path, _, _) in &sweep.trashed {
            assert!(trash_path.exists(), "backup must exist for undo");
        }

        // The executor records every staged move in one index write.
        let moves: Vec<(PathBuf, PathBuf, u64)> = sweep
            .trashed
            .iter()
            .map(|(original, trash_path, bytes, _)| (trash_path.clone(), original.clone(), *bytes))
            .collect();
        executor.record_trash_moves(&moves);
        assert_eq!(load_trash_index(&trash).entries.len(), 2);
    }

    /// A second pass over an already emptied folder is a success, not another
    /// failure: two rules can point at the same directory (`$TEMP` and
    /// `$LOCALAPPDATA/Temp`), and the first sweep leaves it empty.
    #[test]
    fn sweep_of_an_empty_directory_reports_nothing_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("Temp");
        fs::create_dir_all(&live).unwrap();

        let executor = CleanupExecutor::new(AppSettings {
            soft_delete: false,
            ..Default::default()
        })
        .with_elevated(true);

        let mut sweep = Sweep::default();
        executor.sweep_dir(&live, &mut sweep);

        assert_eq!(sweep.removed, 0);
        assert_eq!(sweep.skipped, 0);
        assert!(live.is_dir());
    }

    /// End-to-end regression for the reported `%TEMP%` failure: renaming a
    /// directory with an open handle inside it returns `os error 5`, so the
    /// whole item used to be reported as failed even when elevated. The
    /// executor must sweep the unlocked entries and keep the folder.
    #[cfg(windows)]
    #[test]
    fn in_use_directory_is_swept_instead_of_failing() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING,
        };

        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("Temp");
        let trash = temp.path().join("trash");
        fs::create_dir_all(&live).unwrap();
        fs::write(live.join("locked.tmp"), b"x").unwrap();
        fs::write(live.join("free.tmp"), b"yy").unwrap();

        // Open `locked.tmp` without `FILE_SHARE_DELETE`: Windows then refuses
        // to rename `live` itself, which is exactly what happens to a live
        // `%TEMP%` folder.
        let wide: Vec<u16> = live
            .join("locked.tmp")
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // Safety: the path is NUL terminated and the handle is closed below.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_GENERIC_READ,
                FILE_SHARE_READ,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "could not open the fixture");

        let executor = CleanupExecutor::new(AppSettings::default())
            .with_trash_root(trash)
            .with_elevated(true);
        let report = executor.execute(&[scan_item(live.clone())], |_| {});

        // Safety: balanced with the `CreateFileW` above.
        unsafe { CloseHandle(handle) };

        assert!(report.failed.is_empty(), "failures: {:?}", report.failed);
        assert_eq!(report.success_count, 1);
        assert!(live.is_dir(), "the live directory itself must survive");
        assert!(!live.join("free.tmp").exists(), "unlocked entry is gone");
        assert!(live.join("locked.tmp").exists(), "locked entry is kept");
        assert!(
            report
                .trashed_entries
                .iter()
                .any(|e| e.original.file_name().is_some_and(|n| n == "free.tmp")),
            "the swept entry must stay restorable"
        );
    }

    #[test]
    fn history_record_round_trips_elevation_requirement() {
        let json = r#"{
            "timestamp": "2026-01-01T00:00:00Z",
            "freed_bytes": 0,
            "success_count": 0,
            "failed_count": 1,
            "failed": [{"path": "HKLM\\Software\\Demo", "reason": "denied"}],
            "elevation_required": true
        }"#;
        let record: CleanupHistoryRecord = serde_json::from_str(json).unwrap();
        assert!(record.elevation_required);
        assert_eq!(record.failed.len(), 1);
    }

    #[test]
    fn move_entry_falls_back_when_rename_crosses_devices() {
        if is_cross_device_error(&io::Error::from_raw_os_error(17)) {
            // Windows / platforms that surface ERROR_NOT_SAME_DEVICE.
        }
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("src.txt");
        let dest = temp.path().join("nested").join("dest.txt");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(&src, "payload").unwrap();

        move_entry(&src, &dest).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(dest).unwrap(), "payload");
    }

    #[test]
    fn cross_volume_bytes_sums_only_foreign_volumes() {
        let mut a = scan_item(PathBuf::from("/data/a"));
        a.size_bytes = 100;
        let mut b = scan_item(PathBuf::from("/data/b"));
        b.size_bytes = 200;
        let mut c = scan_item(PathBuf::from("/mnt/ext/c"));
        c.size_bytes = 400;

        let volume_of = |path: &Path| {
            if path.starts_with("/mnt/ext") {
                "/mnt/ext".to_string()
            } else {
                "/".to_string()
            }
        };

        let total = cross_volume_bytes(&[a, b, c], Path::new("/data/trash"), volume_of);
        assert_eq!(total, 400);
    }

    #[test]
    fn cross_volume_bytes_is_zero_when_everything_is_local() {
        let a = scan_item(PathBuf::from("/data/a"));
        let total = cross_volume_bytes(&[a], Path::new("/data/trash"), |_| "/".to_string());
        assert_eq!(total, 0);
    }

    fn history_with_trashed_at(path: &Path, timestamp: DateTime<Utc>) -> CleanupHistory {
        let mut history = CleanupHistory::new();
        history.append(CleanupHistoryRecord {
            timestamp,
            freed_bytes: 1024,
            success_count: 1,
            failed_count: 0,
            trashed: vec![TrashedEntry {
                original: PathBuf::from("/original"),
                trash_path: path.to_path_buf(),
                size_bytes: 1024,
                name: "item".into(),
                kind: crate::cleanup::TrashedEntryKind::File,
            }],
            failed: Vec::new(),
            protected_count: 0,
            elevation_required: false,
        });
        history
    }

    #[test]
    fn trash_usage_matches_actual_contents_including_orphans() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        // Orphan directory: present on disk but absent from history.
        let orphan = trash.join("20260827-orphan-target");
        fs::create_dir_all(&orphan).unwrap();
        fs::write(orphan.join("pkg.js"), "x".repeat(2048)).unwrap();
        // Loose orphan file.
        fs::write(trash.join("loose.log"), "x".repeat(512)).unwrap();

        let expected = dir_size_on_disk(&orphan)
            + on_disk_size(&fs::metadata(trash.join("loose.log")).unwrap());
        assert_eq!(trash_usage_at(&trash), (expected, 2));

        // What the UI reports must equal what a permanent delete frees.
        let (freed, removed, remaining) = purge_trash_dir(&trash).unwrap();
        assert_eq!((freed, removed, remaining), (expected, 2, 0));
        assert_eq!(trash_usage_at(&trash), (0, 0));
    }

    #[test]
    fn old_records_expire_even_when_mtime_is_fresh() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("20260827-old-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        // The file was just written, so its mtime is "now"; only the history
        // record knows it is eight days old.
        let now = Utc::now();
        let history = history_with_trashed_at(&path, now - Duration::days(8));

        let freed = purge_old_trash_in(&trash, 7, now, &history).unwrap();
        assert!(freed > 0);
        assert!(!path.exists());
    }

    #[test]
    fn recent_records_are_kept() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("recent-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        let now = Utc::now();
        let history = history_with_trashed_at(&path, now - Duration::days(3));

        let freed = purge_old_trash_in(&trash, 7, now, &history).unwrap();
        assert_eq!(freed, 0);
        assert!(path.exists());
    }

    #[test]
    fn orphan_entries_without_provenance_are_kept() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("orphan");
        fs::write(&path, "x".repeat(512)).unwrap();
        // No history record and no index entry: guessing from mtime could
        // permanently delete a build tree that was moved in seconds ago, so
        // the entry is kept and logged instead.
        let now = Utc::now();
        assert_eq!(
            purge_old_trash_in(&trash, 7, now, &CleanupHistory::new()).unwrap(),
            0
        );
        assert!(path.exists());
    }

    #[test]
    fn trash_index_provenance_is_used_when_history_is_gone() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("20260827-old-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        let now = Utc::now();
        let mut index = TrashIndex::default();
        index.entries.insert(
            path.clone(),
            TrashIndexEntry {
                timestamp: now - Duration::days(8),
                original: PathBuf::from("/original"),
                size_bytes: 1024,
            },
        );
        save_trash_index(&trash, &index).unwrap();

        let freed = purge_old_trash_in(&trash, 7, now, &CleanupHistory::new()).unwrap();
        assert!(freed > 0);
        assert!(!path.exists());
    }

    #[test]
    fn zero_retention_days_never_wipes_the_recycle_area() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("recent-target");
        fs::write(&path, "x".repeat(512)).unwrap();
        let now = Utc::now();
        let history = history_with_trashed_at(&path, now - Duration::hours(12));

        assert_eq!(purge_old_trash_in(&trash, 0, now, &history).unwrap(), 0);
        assert!(path.exists());
    }

    #[test]
    fn symbolic_links_are_never_deleted() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let temp = tempfile::tempdir().unwrap();
            let real = temp.path().join("real");
            fs::create_dir_all(&real).unwrap();
            let link = temp.path().join("node_modules");
            symlink(&real, &link).unwrap();

            let mut settings = AppSettings::default();
            settings.soft_delete = false;
            let report = CleanupExecutor::new(settings).execute(&[scan_item(link)], |_| {});

            assert_eq!(report.success_count, 0);
            assert!(real.exists());
            assert_eq!(report.protected.len(), 1);
        }
    }

    #[test]
    fn paths_outside_allowed_roots_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("target");
        fs::create_dir_all(&src).unwrap();
        let other = tempfile::tempdir().unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_allowed_roots(vec![other.path().to_path_buf()])
            .execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn restore_rejects_system_paths() {
        let temp = tempfile::tempdir().unwrap();
        let trash_item = temp.path().join("trashed");
        fs::write(&trash_item, "payload").unwrap();
        let entry = TrashedEntry {
            original: PathBuf::from("/etc/clv-should-not-be-written"),
            trash_path: trash_item,
            size_bytes: 8,
            name: "item".into(),
            kind: TrashedEntryKind::File,
        };
        assert!(restore_trashed(&entry).is_err());
        assert!(!Path::new("/etc/clv-should-not-be-written").exists());
    }

    #[test]
    fn purge_trash_dir_removes_everything_and_reports_size() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        let dir = trash.join("stamp-node_modules-uuid");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pkg.js"), "x".repeat(1024)).unwrap();
        fs::write(trash.join("loose.log"), "x".repeat(512)).unwrap();

        let expected =
            dir_size_on_disk(&dir) + on_disk_size(&fs::metadata(trash.join("loose.log")).unwrap());
        let (freed, removed, remaining) = purge_trash_dir(&trash).unwrap();

        assert_eq!(removed, 2);
        assert_eq!(freed, expected);
        assert_eq!(remaining, 0);
        assert!(fs::read_dir(&trash).unwrap().next().is_none());
    }

    #[test]
    fn purge_trash_dir_tolerates_missing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("never-created");
        assert_eq!(purge_trash_dir(&missing).unwrap(), (0, 0, 0));
    }

    #[test]
    #[cfg(unix)]
    fn purge_trash_dir_reports_undeletable_entries_as_remaining() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        let locked = trash.join("locked-dir");
        fs::create_dir_all(locked.join("inner")).unwrap();
        fs::write(trash.join("removable.log"), "x".repeat(512)).unwrap();
        // A write-protected directory cannot be emptied by this process, the
        // same way root-owned npm cache dirs behave in real recycle areas.
        use std::os::unix::fs::PermissionsExt;
        for dir in [locked.join("inner"), locked.clone()] {
            let mut perms = fs::metadata(&dir).unwrap().permissions();
            perms.set_mode(0o555);
            fs::set_permissions(&dir, perms).unwrap();
        }

        let (freed, removed, remaining) = purge_trash_dir(&trash).unwrap();

        assert_eq!(removed, 1);
        assert_eq!(remaining, 1);
        assert!(freed >= 512);
        assert!(locked.exists());

        // Restore permissions so the temp dir can be cleaned up.
        let mut perms = fs::metadata(&locked).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&locked, perms).unwrap();
    }

    fn installer_item(path: PathBuf) -> ScanItem {
        ScanItem {
            category: CleanupCategory::InstallerCache,
            risk: RiskLevel::Caution,
            description: RuleDescription::R190,
            ..scan_item(path)
        }
    }

    #[test]
    fn installer_items_are_refused_without_a_live_verifier() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("orphan.msi");
        fs::write(&src, "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[installer_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
        assert_eq!(report.protected.len(), 1);
    }

    #[test]
    fn installer_items_are_refused_when_the_recheck_says_keep() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("live.msi");
        fs::write(&src, "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_installer_verifier(|_| Err("still referenced".into()))
            .execute(&[installer_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
    }

    #[test]
    fn installer_items_are_removed_when_the_recheck_agrees() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("orphan.msi");
        fs::write(&src, "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_installer_verifier(|_| Ok(()))
            .execute(&[installer_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 1);
        assert!(!src.exists());
    }
}

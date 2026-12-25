//! One audit trail for every operation the app performs on the user's disk.
//!
//! The history used to be cleanup-only (`CleanupHistory`) because cleanup was
//! the only module that changed files. It now also records app uninstaller
//! runs, startup-item toggles and recovery-area purges, so the History page can
//! answer "what did this tool do to my machine" in one list instead of one list
//! per module.
//!
//! Two rules make the shared format safe:
//!
//! * **Restoring is a cleanup ability, not a history ability.** Privacy,
//!   optimization, maintenance and startup records are audit entries; only a
//!   record that owns [`TrashedEntry`] items can offer "restore", and only the
//!   cleanup pipeline ever produces those.
//! * **New fields must deserialize by default.** The file on disk is written by
//!   one version and read by the next, so every field added after the first
//!   release carries `#[serde(default)]` and older readers ignore unknown
//!   fields instead of discarding the whole file.

use crate::cleanup::{
    CleanupReport, FailedCleanupItem, TrashLocator, TrashedEntry, TrashedEntryKind,
    trashed_volume_present,
};
use crate::privacy::PrivacyReport;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Records older than this are dropped on the next write, unless they still own
/// a trashed item (that record is the only provenance for the file).
pub const HISTORY_RETENTION_DAYS: i64 = 90;

/// Hard cap on the list, so a user who toggles startup items all day cannot
/// grow the file without bound. Oldest records without trashed items go first.
pub const HISTORY_MAX_RECORDS: usize = 500;

/// What produced a record. Serialized as `snake_case`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    /// Space reclaimed by moving rule-matched items to the recovery area.
    #[default]
    Cleanup,
    /// An app's official uninstaller was run (Windows `UninstallString`).
    Uninstall,
    /// A startup item was switched on or off.
    Startup,
    /// The recovery area itself was permanently emptied.
    Purge,
    /// Reserved for the privacy module (no producer yet).
    Privacy,
    /// Written by the retired System page (optimization switch). Kept so old
    /// audit rows still load and display.
    Optimize,
    /// Written by the retired System page (maintenance action). Kept for the
    /// same backward-compatibility reason.
    Maintenance,
    /// A kind written by a newer build. Kept instead of failing the whole
    /// file: the audit trail must survive a downgrade, and one unknown row is
    /// still a fact ("something happened at 14:02").
    #[serde(other)]
    Unknown,
}

impl OperationKind {
    /// Whether this kind can ever own recoverable items. Only cleanup writes
    /// them today; the flag exists so the UI never grows a dead "restore" entry
    /// for an audit-only kind.
    pub fn is_restorable(self) -> bool {
        matches!(self, Self::Cleanup)
    }
}

/// How the operation ended. Records written before this field existed have no
/// value and are derived from their counts (see [`OperationRecord::outcome`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationOutcome {
    Completed,
    /// Some items succeeded and some did not.
    Partial,
    Failed,
    Cancelled,
    /// Nothing was attempted: every item was refused before deletion (app-owned
    /// directory, recovery area, user exclusion, protected location) or the
    /// recovery area would not take it. No path was tried and none failed, so
    /// calling this "failed" contradicts the links and the dialog that name the
    /// items as skipped.
    Skipped,
    /// The OS was asked to do the work and applies it after the command returns
    /// (or on its own schedule). The action was handed over, not confirmed
    /// complete, so it must never be worded or coloured as [`Self::Completed`].
    HandedOver,
    /// Written by a newer build; the row still renders, in a neutral tone.
    #[serde(other)]
    Unknown,
}

/// Kind-specific subject of a record.
///
/// Deliberately a flat struct of optional fields rather than an enum: an older
/// build reading a record written by a newer one keeps the known fields and
/// ignores the rest, instead of failing to deserialize the whole history file
/// because of one unknown variant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationDetail {
    /// App name (uninstall) or startup item name (toggle).
    #[serde(default)]
    pub subject: Option<String>,
    /// Exit code of the app's official uninstaller.
    #[serde(default)]
    pub uninstaller_exit: Option<i32>,
    /// Whether the startup item is enabled after the toggle.
    #[serde(default)]
    pub startup_enabled: Option<bool>,
    /// Stable optimization setting id (`show_file_extensions`,
    /// `auto_temp_cleanup`). The UI translates it; the raw id stays in the
    /// audit file so a rename cannot rewrite history.
    #[serde(default)]
    pub setting_id: Option<String>,
    /// Value the setting had before the write. `"absent"` means the value did
    /// not exist, which is a different undo path than writing a default.
    #[serde(default)]
    pub previous: Option<String>,
    /// Value the write set.
    #[serde(default)]
    pub next: Option<String>,
    /// Direction of the optimization write: `true` turned the optimization on,
    /// `false` turned it off / restored the baseline.
    #[serde(default)]
    pub applied: Option<bool>,
    /// Stable maintenance action id (`refresh_icons`, `restart_explorer`).
    #[serde(default)]
    pub maintenance_action: Option<String>,
    /// Classified cause of a failed optimization / maintenance action. The raw
    /// OS text stays in the log, never in the row.
    #[serde(default)]
    pub failure: Option<crate::cleanup::FailureReason>,
}

/// One audit entry.
///
/// Field names are shared with the cleanup-only format this replaced, so a
/// `cleanup_history.json` written by an older build deserializes as cleanup
/// records with `kind = Cleanup`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationRecord {
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub kind: OperationKind,
    /// `None` on records written before outcomes were stored at all.
    #[serde(default)]
    pub outcome: Option<OperationOutcome>,
    #[serde(default)]
    pub freed_bytes: u64,
    /// Items the operation set out to touch. `0` on old records; use
    /// [`Self::attempted`] rather than reading this directly.
    #[serde(default)]
    pub item_count: usize,
    #[serde(default)]
    pub success_count: usize,
    #[serde(default)]
    pub failed_count: usize,
    #[serde(default)]
    pub trashed: Vec<TrashedEntry>,
    /// Path + reason for every item that could not be removed, so a "1 failed"
    /// summary can still be diagnosed later.
    #[serde(default)]
    pub failed: Vec<FailedCleanupItem>,
    /// Items the OS protects (macOS sandbox containers) or a policy refused.
    /// Old records carry only [`Self::protected_count`]; new ones also carry
    /// the paths and causes so the details dialog can name them.
    #[serde(default)]
    pub protected: Vec<crate::cleanup::ProtectedItem>,
    #[serde(default)]
    pub protected_count: usize,
    /// The operation failed for at least one item only because the process was
    /// not elevated.
    #[serde(default)]
    pub elevation_required: bool,
    #[serde(default)]
    pub detail: Option<OperationDetail>,
}

/// The verdict a finished cleanup run gets, derived from what actually happened.
///
/// Kept as one function so the stored [`OperationRecord`] and the completion
/// toast can never disagree about whether a run completed, partly completed,
/// failed, was skipped, or was cancelled. A run with nothing attempted is not a
/// failure; a run that attempted items and removed none is.
pub fn cleanup_outcome(report: &CleanupReport) -> OperationOutcome {
    if report.cancelled {
        return OperationOutcome::Cancelled;
    }
    if report.success_count > 0 {
        return if report.failed.is_empty()
            && report.protected.is_empty()
            && report.trash_unavailable.is_empty()
        {
            OperationOutcome::Completed
        } else {
            OperationOutcome::Partial
        };
    }
    // Nothing was removed. Only a real attempt that failed is a failure; items
    // refused before any deletion (or a recovery area that would not accept
    // them) were skipped, which is a different verdict and a different colour.
    if !report.failed.is_empty() {
        return OperationOutcome::Failed;
    }
    if !report.protected.is_empty() || !report.trash_unavailable.is_empty() {
        return OperationOutcome::Skipped;
    }
    OperationOutcome::Completed
}

/// The verdict a privacy run gets. Same shape as [`cleanup_outcome`] because
/// the History page must render both with one set of rules; the only
/// difference is the input report (privacy has no recovery area).
pub fn privacy_outcome(report: &PrivacyReport) -> OperationOutcome {
    if report.cancelled {
        return OperationOutcome::Cancelled;
    }
    if report.success_count > 0 {
        return if report.failed.is_empty() && report.protected.is_empty() {
            OperationOutcome::Completed
        } else {
            OperationOutcome::Partial
        };
    }
    if !report.failed.is_empty() {
        return OperationOutcome::Failed;
    }
    if !report.protected.is_empty() {
        return OperationOutcome::Skipped;
    }
    OperationOutcome::Completed
}

impl OperationRecord {
    /// Record a finished privacy run.
    ///
    /// The row is audit-only: privacy deletes outright, so `trashed` stays
    /// empty and [`OperationKind::is_restorable`] keeps the History page from
    /// growing a restore list for a file that no longer exists anywhere.
    pub fn privacy(report: &PrivacyReport) -> Self {
        let outcome = privacy_outcome(report);
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Privacy,
            outcome: Some(outcome),
            freed_bytes: report.freed_bytes,
            item_count: report.attempted_count,
            success_count: report.success_count,
            failed_count: report.failed.len(),
            trashed: Vec::new(),
            failed: report.failed.clone(),
            protected_count: report.protected.len(),
            protected: report.protected.clone(),
            elevation_required: false,
            detail: None,
        }
    }

    /// Record a finished cleanup run.
    pub fn cleanup(report: &CleanupReport) -> Self {
        let success = report.success_count;
        let failed = report.failed.len();
        let protected = report.protected.len();
        // Stored rather than derived on read: a cancelled run and a run whose
        // every item was refused both end with zero successes and zero
        // failures, and only the run itself knows which one happened.
        let outcome = cleanup_outcome(report);
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Cleanup,
            outcome: Some(outcome),
            freed_bytes: report.freed_bytes,
            item_count: report.success_count
                + report.failed.len()
                + report.protected.len()
                + report.trash_unavailable.len(),
            success_count: success,
            failed_count: failed,
            trashed: report.trashed_entries.clone(),
            failed: report
                .failed
                .iter()
                .map(|(path, reason)| FailedCleanupItem {
                    path: path.clone(),
                    reason: reason.clone(),
                    reason_kind: crate::cleanup::FailureReason::classify(path, reason),
                })
                .collect(),
            protected_count: protected,
            protected: report.protected.clone(),
            elevation_required: report.elevation_required,
            detail: None,
        }
    }

    /// Record a finished run of an app's official uninstaller.
    pub fn uninstall(app: &str, result: Result<i32, &str>) -> Self {
        let outcome = match result {
            Ok(code) if uninstaller_succeeded(code) => OperationOutcome::Completed,
            _ => OperationOutcome::Failed,
        };
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Uninstall,
            outcome: Some(outcome),
            freed_bytes: 0,
            item_count: 0,
            success_count: usize::from(outcome == OperationOutcome::Completed),
            failed_count: usize::from(outcome == OperationOutcome::Failed),
            trashed: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: Some(OperationDetail {
                subject: Some(app.to_string()),
                uninstaller_exit: result.ok(),
                ..OperationDetail::default()
            }),
        }
    }

    /// Record a startup-item toggle.
    pub fn startup_toggle(item: &str, enabled: bool) -> Self {
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Startup,
            outcome: Some(OperationOutcome::Completed),
            freed_bytes: 0,
            item_count: 1,
            success_count: 1,
            failed_count: 0,
            trashed: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: Some(OperationDetail {
                subject: Some(item.to_string()),
                startup_enabled: Some(enabled),
                ..OperationDetail::default()
            }),
        }
    }

    /// Record an optimization switch write or undo.
    ///
    /// `applied` is the direction of the write, `previous` / `next` are the raw
    /// values for the audit file (`"absent"` when the value did not exist). The
    /// stored outcome is always [`OperationOutcome::Completed`]: the caller only
    /// writes a record after the value was read back successfully.
    pub fn optimize(setting_id: &str, applied: bool, previous: &str, next: &str) -> Self {
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Optimize,
            outcome: Some(OperationOutcome::Completed),
            freed_bytes: 0,
            item_count: 1,
            success_count: 1,
            failed_count: 0,
            trashed: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: Some(OperationDetail {
                subject: Some(setting_id.to_string()),
                setting_id: Some(setting_id.to_string()),
                previous: Some(previous.to_string()),
                next: Some(next.to_string()),
                applied: Some(applied),
                ..OperationDetail::default()
            }),
        }
    }

    /// Record a maintenance action. `outcome` distinguishes a confirmed
    /// [`OperationOutcome::Completed`] from a [`OperationOutcome::HandedOver`]
    /// action the OS still has to apply.
    pub fn maintenance(
        action_id: &str,
        outcome: OperationOutcome,
        failure: Option<crate::cleanup::FailureReason>,
    ) -> Self {
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Maintenance,
            outcome: Some(outcome),
            freed_bytes: 0,
            item_count: 1,
            success_count: usize::from(outcome == OperationOutcome::Completed),
            failed_count: usize::from(outcome == OperationOutcome::Failed),
            trashed: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: Some(OperationDetail {
                subject: Some(action_id.to_string()),
                maintenance_action: Some(action_id.to_string()),
                failure,
                ..OperationDetail::default()
            }),
        }
    }

    /// Record a permanent purge of the recovery area.
    pub fn purge(freed_bytes: u64, removed: usize) -> Self {
        Self {
            timestamp: Utc::now(),
            kind: OperationKind::Purge,
            outcome: Some(OperationOutcome::Completed),
            freed_bytes,
            item_count: removed,
            success_count: removed,
            failed_count: 0,
            trashed: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: None,
        }
    }

    /// Stored outcome, or one derived from the counts for records written
    /// before the field existed.
    pub fn outcome(&self) -> OperationOutcome {
        if let Some(outcome) = self.outcome {
            return outcome;
        }
        // A record with a stored outcome is authoritative. For the legacy ones
        // the counts are all there is, and "started something, removed nothing"
        // is a failure — unless nothing actually failed: refused items and a
        // recovery area that would not take them are recorded in the counts a
        // legacy record has, and were skipped rather than failed.
        let blocked = self.failed_count + self.protected_count;
        if self.success_count > 0 {
            return if blocked == 0 {
                OperationOutcome::Completed
            } else {
                OperationOutcome::Partial
            };
        }
        if self.failed_count > 0 {
            return OperationOutcome::Failed;
        }
        if blocked > 0 || self.attempted() > 0 {
            return OperationOutcome::Skipped;
        }
        OperationOutcome::Completed
    }

    /// Items the operation touched: stored count when present, otherwise the
    /// parts of an older record.
    pub fn attempted(&self) -> usize {
        self.item_count
            .max(self.success_count + self.failed_count + self.protected_count)
    }

    /// Whether there is anything to show under the row: a cleanup record with
    /// recoverable items or a failure list.
    pub fn has_details(&self) -> bool {
        !self.trashed.is_empty() || !self.failed.is_empty() || self.protected_count > 0
    }
}

/// Exit codes that mean "the uninstaller did remove the app": MSI commonly
/// reports reboot-required (1641 / 3010) instead of 0.
pub fn uninstaller_succeeded(code: i32) -> bool {
    matches!(code, 0 | 1641 | 3010)
}

/// The whole file: every operation, newest last.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationHistory {
    pub records: Vec<OperationRecord>,
    /// Where an unreadable history file was moved before this build started
    /// with an empty list.
    ///
    /// In memory only (`serde(skip)`): it exists so the app can tell the user
    /// where the old file went, never so it can be written back.
    #[serde(skip)]
    pub recovery_backup: Option<PathBuf>,
    /// Set when the on-disk file could not be read **and** could not be moved
    /// aside: those bytes are then the only copy of the trail (and of the
    /// recovery-area provenance), so this copy refuses to be saved over them.
    ///
    /// Every write path loads from disk first, so a fresh load keeps the veto
    /// alive until the file becomes readable or movable again.
    #[serde(skip)]
    pub write_blocked: bool,
}

impl OperationHistory {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
            recovery_backup: None,
            write_blocked: false,
        }
    }

    pub fn load() -> Self {
        let Some(path) = history_path() else {
            return Self::new();
        };
        Self::load_from(&path)
    }

    /// Read the history file at `path`, importing the legacy cleanup-only file
    /// the first time this version runs.
    pub fn load_from(path: &Path) -> Self {
        if path.exists() {
            return match fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|text| serde_json::from_str::<Self>(&text).map_err(|e| e.to_string()))
            {
                Ok(history) => history,
                Err(reason) => {
                    // This file is the only provenance for the recovery area:
                    // returning an empty list and letting the next save rewrite
                    // it would turn restorable files into orphans. Park the
                    // unreadable bytes under a new name first, then start over.
                    //
                    // A newer build's unknown enum value lands here too, but
                    // `OperationKind` / `OperationOutcome` carry `#[serde(other)]`
                    // so that case parses instead of being quarantined.
                    let backup = quarantine(path);
                    tracing::warn!(
                        "operation history is unreadable ({reason}); moved to {}",
                        backup
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "nowhere (copy failed)".into())
                    );
                    Self {
                        records: Vec::new(),
                        // With no backup the bytes on disk are the only copy;
                        // see `write_blocked`.
                        write_blocked: backup.is_none(),
                        recovery_backup: backup,
                    }
                }
            };
        }
        let Some(legacy) = legacy_history_path(path) else {
            return Self::new();
        };
        let Ok(text) = fs::read_to_string(&legacy) else {
            return Self::new();
        };
        let Ok(history) = serde_json::from_str::<Self>(&text) else {
            // Leave the legacy file alone: it is never overwritten by this
            // version, so a future build can still read it.
            return Self::new();
        };
        // Persist under the new name and keep the old file as a `.bak`, so a
        // downgrade still finds its cleanup history (and its undo records).
        if history.save_to(path).is_ok() {
            let _ = fs::rename(&legacy, legacy.with_extension("json.bak"));
        }
        history
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let Some(path) = history_path() else {
            return Ok(());
        };
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        if self.write_blocked {
            // Quarantine could neither rename nor copy the unreadable file.
            // Writing now would destroy the only copy of the trail, so this
            // session stays read-only until the file can be read or moved.
            anyhow::bail!(
                "operation history is unreadable and could not be backed up; refusing to overwrite it"
            );
        }
        let json = serde_json::to_string_pretty(self)?;
        crate::cleanup::atomic_write(path, &json)
    }

    pub fn append(&mut self, record: OperationRecord, locator: &dyn TrashLocator) {
        self.records.push(record);
        self.prune(locator);
    }

    /// Newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &OperationRecord> {
        self.records.iter().rev()
    }

    /// Apply retention to a history that was loaded but not appended to.
    pub fn prune(&mut self, locator: &dyn TrashLocator) {
        let cutoff = Utc::now() - Duration::days(HISTORY_RETENTION_DAYS);
        // A record is the only provenance for its trashed files. Dropping it
        // while those files still exist — or while the volume that holds them
        // is merely unplugged — would orphan them and make an age-based purge
        // unable to tell how old they are. The unmounted case must be answered
        // by the platform: a mount-point directory survives unmounting.
        self.records.retain(|r| {
            r.timestamp >= cutoff
                || r.trashed
                    .iter()
                    .any(|e| e.trash_path.exists() || !trashed_volume_present(e, locator))
        });
        // Count cap: same provenance rule, so a long startup-toggle history
        // can never push away the record that keeps a recycled file restorable.
        while self.records.len() > HISTORY_MAX_RECORDS {
            let Some(index) = self.records.iter().position(|r| r.trashed.is_empty()) else {
                break;
            };
            self.records.remove(index);
        }
    }

    /// Space actually returned to the OS, for the dashboard trend.
    ///
    /// Purges are excluded on purpose: their bytes were already counted by the
    /// cleanup record that moved them into the recovery area, so adding the
    /// purge on top would report the same gigabyte twice. A purge row still
    /// carries the number it removed; it just does not move the total.
    pub fn freed_in_days(&self, days: i64) -> u64 {
        let cutoff = Utc::now() - Duration::days(days);
        self.records
            .iter()
            .filter(|r| r.timestamp >= cutoff && r.kind != OperationKind::Purge)
            .map(|r| r.freed_bytes)
            .sum()
    }

    /// Cleanup-only counters: the dashboard sentence says "清理 N 次 / 成功 N
    /// 项", so a startup toggle must not inflate it.
    pub fn success_count_in_days(&self, days: i64) -> usize {
        self.cleanup_in_days(days).map(|r| r.success_count).sum()
    }

    pub fn failed_count_in_days(&self, days: i64) -> usize {
        self.cleanup_in_days(days).map(|r| r.failed_count).sum()
    }

    pub fn cleanup_count_in_days(&self, days: i64) -> usize {
        self.cleanup_in_days(days).count()
    }

    fn cleanup_in_days(&self, days: i64) -> impl Iterator<Item = &OperationRecord> {
        let cutoff = Utc::now() - Duration::days(days);
        self.records
            .iter()
            .filter(move |r| r.timestamp >= cutoff && r.kind == OperationKind::Cleanup)
    }

    /// Records of one kind, newest first.
    pub fn by_kind(&self, kind: OperationKind) -> impl Iterator<Item = &OperationRecord> {
        self.newest_first().filter(move |r| r.kind == kind)
    }

    /// Entries that can be shown in the restore list.
    ///
    /// Deliberately does not filter on `trash_path.exists()`: an entry on an
    /// unplugged volume still exists, and hiding it would look like data loss.
    /// Callers ask [`crate::cleanup::trashed_entry_available`] /
    /// [`crate::cleanup::trashed_volume_present`] to render the unavailable
    /// state.
    pub fn restorable_entries(&self) -> Vec<TrashedEntry> {
        let mut entries: Vec<TrashedEntry> = self
            .records
            .iter()
            .rev()
            .flat_map(|r| r.trashed.iter().cloned())
            .collect();
        entries.dedup_by(|a, b| a.trash_path == b.trash_path);
        entries
    }

    /// Recoverable items owned by one record, newest first.
    pub fn entries_of(record: &OperationRecord) -> &[TrashedEntry] {
        &record.trashed
    }

    /// Drop the recovery-area entry a restore just moved back.
    ///
    /// The bytes are on disk again, so the owning operation no longer freed
    /// them: the row size and the dashboard total drop with the entry, or one
    /// restore would be counted as freed space forever. Registry backups restore
    /// a key, not files, so they never touch the byte count.
    pub fn remove_trashed(&mut self, trash_path: &Path) {
        for record in &mut self.records {
            if record.trashed.is_empty() {
                continue;
            }
            let mut unclaimed = 0u64;
            record.trashed.retain(|e| {
                let keep = e.trash_path != trash_path;
                if !keep && e.kind == TrashedEntryKind::File {
                    unclaimed = unclaimed.saturating_add(e.size_bytes);
                }
                keep
            });
            if unclaimed > 0 {
                record.freed_bytes = record.freed_bytes.saturating_sub(unclaimed);
            }
        }
    }

    /// Forget recycle-area records whose files are gone (purged by hand, by
    /// age, or by a failed purge that left a remainder).
    ///
    /// An entry whose volume is not mounted is kept: the file is not gone, we
    /// just cannot see it. Pruning it here would destroy the only provenance
    /// and make the file permanently un-purgeable.
    pub fn prune_missing_trash(&mut self, locator: &dyn TrashLocator) {
        for record in &mut self.records {
            record
                .trashed
                .retain(|e| e.trash_path.exists() || !trashed_volume_present(e, locator));
        }
    }
}

impl Default for OperationHistory {
    fn default() -> Self {
        Self::new()
    }
}

fn history_path() -> Option<PathBuf> {
    crate::paths::app_config_dir().map(|dir| dir.join("operation_history.json"))
}

/// Move an unreadable history file out of the way, keeping its exact bytes.
///
/// Rename first (the file is then impossible to overwrite by accident); if that
/// is refused — another process holding the file, a locked profile — copy
/// instead, so the bytes survive even though the original stays in place.
fn quarantine(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy().to_string();
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let backup = path.with_file_name(format!("{name}.corrupt-{stamp}"));
    if fs::rename(path, &backup).is_ok() {
        return Some(backup);
    }
    fs::copy(path, &backup).ok().map(|_| backup)
}

/// The cleanup-only file this version replaced, next to `path`.
fn legacy_history_path(path: &Path) -> Option<PathBuf> {
    path.parent().map(|dir| dir.join("cleanup_history.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::{FailureReason, ProtectedItem, TrashedEntry, TrashedEntryKind};
    use std::path::Path;

    /// Locator whose volumes are all reachable; `root_for` refuses so nothing
    /// is ever created on disk.
    struct PresentVolumes;

    impl TrashLocator for PresentVolumes {
        fn root_for(
            &self,
            _path: &Path,
            _create: bool,
        ) -> Result<crate::cleanup::TrashRoot, crate::cleanup::TrashUnavailable> {
            Err(crate::cleanup::TrashUnavailable {
                label: "test".into(),
                reason: crate::cleanup::TrashUnavailableReason::UnknownVolume,
            })
        }

        fn roots(&self) -> Vec<crate::cleanup::TrashRoot> {
            Vec::new()
        }

        fn volume_available(&self, _area: &Path) -> bool {
            true
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("clv-history-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry(path: &Path) -> TrashedEntry {
        TrashedEntry {
            original: path.to_path_buf(),
            trash_path: path.to_path_buf(),
            size_bytes: 1,
            name: "x".into(),
            kind: TrashedEntryKind::File,
        }
    }

    fn record(timestamp: DateTime<Utc>) -> OperationRecord {
        OperationRecord {
            timestamp,
            kind: OperationKind::Cleanup,
            outcome: None,
            freed_bytes: 0,
            item_count: 0,
            success_count: 0,
            failed_count: 0,
            trashed: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: None,
        }
    }

    #[test]
    fn legacy_cleanup_file_imports_and_is_kept_as_backup() {
        let dir = temp_dir("legacy");
        let target = dir.join("operation_history.json");
        let legacy = dir.join("cleanup_history.json");
        let old = format!(
            r#"{{"records":[{{"timestamp":"2026-01-02T03:04:05Z","freed_bytes":1024,"success_count":2,"failed_count":1,"trashed":[],"failed":[],"protected_count":0,"elevation_required":false}}]}}"#
        );
        fs::write(&legacy, old).unwrap();

        let history = OperationHistory::load_from(&target);
        assert_eq!(history.records.len(), 1);
        let loaded = &history.records[0];
        assert_eq!(loaded.kind, OperationKind::Cleanup);
        assert_eq!(loaded.freed_bytes, 1024);
        // No stored outcome: derived from the counts.
        assert_eq!(loaded.outcome(), OperationOutcome::Partial);
        assert_eq!(loaded.attempted(), 3);

        // Persisted under the new name; the old file is renamed, not deleted.
        assert!(target.exists());
        assert!(!legacy.exists());
        assert!(dir.join("cleanup_history.json.bak").exists());

        // A second load reads the new file and does not re-import.
        let again = OperationHistory::load_from(&target);
        assert_eq!(again.records.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_fields_do_not_discard_the_file() {
        let dir = temp_dir("future");
        let target = dir.join("operation_history.json");
        // A newer build may add fields; this build must keep the record.
        let json = r#"{"records":[{"timestamp":"2026-01-02T03:04:05Z","freed_bytes":7,"item_count":1,"success_count":1,"future_field":{"a":1}}]}"#;
        fs::write(&target, json).unwrap();
        let history = OperationHistory::load_from(&target);
        assert_eq!(history.records.len(), 1);
        assert_eq!(history.records[0].freed_bytes, 7);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A newer build may write a kind or outcome this one does not know. That
    /// must not cost the user the whole trail — the record is kept with
    /// `Unknown` instead, and `kind`/`outcome` stay distinguishable.
    #[test]
    fn unknown_kind_and_outcome_are_kept_as_unknown() {
        let dir = temp_dir("future-enums");
        let target = dir.join("operation_history.json");
        let json = r#"{"records":[{"timestamp":"2026-01-02T03:04:05Z","kind":"teleport","outcome":"paused","freed_bytes":9,"item_count":1,"success_count":1}]}"#;
        fs::write(&target, json).unwrap();

        let history = OperationHistory::load_from(&target);
        assert!(history.recovery_backup.is_none(), "not a corrupt file");
        assert_eq!(history.records.len(), 1);
        assert_eq!(history.records[0].kind, OperationKind::Unknown);
        assert_eq!(history.records[0].outcome(), OperationOutcome::Unknown);
        assert_eq!(history.records[0].freed_bytes, 9);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The history file is the only provenance for the recovery area. A file
    /// this build cannot parse must be preserved before the next save can
    /// replace it with a list of just the records written from now on.
    #[test]
    fn an_unreadable_file_is_preserved_before_the_next_save() {
        let dir = temp_dir("corrupt");
        let target = dir.join("operation_history.json");
        let garbage = "{\"records\": [ {\"timestamp\": \"not-a-date\"";
        fs::write(&target, garbage).unwrap();

        let mut history = OperationHistory::load_from(&target);
        assert!(history.records.is_empty());
        let backup = history
            .recovery_backup
            .clone()
            .expect("the unreadable file must be preserved somewhere");
        assert_eq!(
            fs::read_to_string(&backup).unwrap(),
            garbage,
            "the backup keeps the exact bytes"
        );
        assert!(!target.exists(), "the broken file must not stay in place");

        // The next save rewrites `path`; the old bytes are still findable.
        history.append(record(Utc::now()), &PresentVolumes);
        history.save_to(&target).unwrap();
        assert_eq!(
            fs::read_to_string(&target)
                .unwrap()
                .matches("timestamp")
                .count(),
            1
        );
        assert_eq!(fs::read_to_string(&backup).unwrap(), garbage);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Quarantine can fail too: a file another process holds open cannot be read,
    /// renamed or copied. The bytes on disk are then the only copy of the trail,
    /// so the session must refuse to save instead of replacing them with an
    /// empty list.
    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_quarantined_is_never_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = temp_dir("corrupt-locked");
        let target = dir.join("operation_history.json");
        let garbage = "{\"records\": [ {\"timestamp\": \"not-a-date\"";
        fs::write(&target, garbage).unwrap();
        // Share mode 0 = no other handle may read, write, delete or rename it.
        let handle = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&target)
            .unwrap();

        let mut history = OperationHistory::load_from(&target);
        assert!(history.records.is_empty());
        assert!(
            history.recovery_backup.is_none(),
            "nothing could be copied either"
        );
        assert!(
            history.write_blocked,
            "without a backup the copy must refuse to be saved"
        );

        history.append(record(Utc::now()), &PresentVolumes);
        let error = history.save_to(&target).expect_err("save must be refused");
        assert!(
            error.to_string().contains("refusing to overwrite"),
            "{error}"
        );

        drop(handle);
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            garbage,
            "the unreadable bytes must still be there"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A cancelled run and a run where every item was refused both end with
    /// zero successes and zero failures. Only the run knows which happened, so
    /// the record stores the outcome instead of deriving it from counts.
    #[test]
    fn a_cancelled_run_is_recorded_as_cancelled_with_its_entries() {
        let report = CleanupReport {
            freed_bytes: 2048,
            success_count: 1,
            successful_paths: vec![PathBuf::from("/v/.clv-trash/a")],
            failed: Vec::new(),
            protected: Vec::new(),
            elevation_required: false,
            trashed: vec![PathBuf::from("/v/.clv-trash/a")],
            trashed_entries: vec![entry(&PathBuf::from("/v/.clv-trash/a"))],
            trash_unavailable: Vec::new(),
            cancelled: true,
        };
        let rec = OperationRecord::cleanup(&report);
        assert_eq!(rec.outcome(), OperationOutcome::Cancelled);
        assert_eq!(rec.freed_bytes, 2048);
        assert!(
            rec.has_details() && !rec.trashed.is_empty(),
            "a cancelled run keeps what it already moved into the recovery area"
        );

        // Nothing ran at all: still cancelled, not "completed".
        let nothing_ran = OperationRecord::cleanup(&CleanupReport {
            freed_bytes: 0,
            success_count: 0,
            successful_paths: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            trash_unavailable: Vec::new(),
            cancelled: true,
        });
        assert_eq!(nothing_ran.outcome(), OperationOutcome::Cancelled);
    }

    /// A refusal is only diagnosable if the stored record keeps the path and
    /// the typed cause; a bare count would again read as "macOS sandbox".
    #[test]
    fn refusals_keep_their_paths_and_causes_on_disk() {
        let report = CleanupReport {
            freed_bytes: 0,
            success_count: 0,
            successful_paths: Vec::new(),
            failed: Vec::new(),
            protected: vec![
                ProtectedItem {
                    path: PathBuf::from("/home/me/.config/clv3000-plus"),
                    reason: "pre-delete validation: path overlaps this app's config".into(),
                    kind: FailureReason::AppOwned,
                },
                ProtectedItem {
                    path: PathBuf::from("/home/me/private"),
                    reason: "pre-delete validation: path is under a directory the user excluded"
                        .into(),
                    kind: FailureReason::UserExcluded,
                },
            ],
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            trash_unavailable: Vec::new(),
            cancelled: false,
        };
        let record = OperationRecord::cleanup(&report);
        assert_eq!(record.protected_count, 2);
        assert!(
            !record.elevation_required,
            "refusals are not privilege gaps"
        );

        let json = serde_json::to_string(&record).unwrap();
        let restored: OperationRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.protected.len(), 2);
        assert_eq!(restored.protected[0].kind, FailureReason::AppOwned);
        assert_eq!(restored.protected[1].kind, FailureReason::UserExcluded);
        assert_eq!(
            restored.protected[1].path,
            PathBuf::from("/home/me/private")
        );

        // Records written before paths were stored still load on the count.
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value.as_object_mut().unwrap().remove("protected");
        let legacy: OperationRecord =
            serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert!(legacy.protected.is_empty());
        assert_eq!(legacy.protected_count, 2);
    }

    /// Nothing was attempted (empty selection) is a completed run; a run that
    /// attempted items and removed none is not.
    #[test]
    fn a_run_that_removed_nothing_is_not_completed() {
        let nothing = OperationRecord::cleanup(&CleanupReport {
            freed_bytes: 0,
            success_count: 0,
            successful_paths: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            trash_unavailable: Vec::new(),
            cancelled: false,
        });
        assert_eq!(nothing.outcome(), OperationOutcome::Completed);

        let mut all_protected = nothing.clone();
        all_protected.outcome = None;
        all_protected.item_count = 2;
        all_protected.protected_count = 2;
        assert_eq!(all_protected.outcome(), OperationOutcome::Skipped);
    }

    /// A run whose every item was refused before deletion is skipped, not
    /// failed: nothing was attempted, so nothing failed. A recovery area that
    /// would not take an item is the same shape (attempted, removed nothing).
    #[test]
    fn all_refused_runs_are_skipped_not_failed() {
        use crate::cleanup::{FailureReason, ProtectedItem};

        let mut report = CleanupReport {
            freed_bytes: 0,
            success_count: 0,
            successful_paths: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            trash_unavailable: Vec::new(),
            cancelled: false,
        };

        report.protected.push(ProtectedItem {
            path: PathBuf::from("/home/me/private"),
            reason: "pre-delete validation: path is under a directory the user excluded".into(),
            kind: FailureReason::UserExcluded,
        });
        let mut refused = OperationRecord::cleanup(&report);
        assert_eq!(refused.outcome(), OperationOutcome::Skipped);
        // The same record without the stored outcome derives the same verdict.
        refused.outcome = None;
        assert_eq!(refused.outcome(), OperationOutcome::Skipped);

        let mut unroutable = report.clone();
        unroutable.protected.clear();
        unroutable.trash_unavailable.push((
            PathBuf::from("/home/me/cache"),
            "recovery area is full".into(),
        ));
        let mut skipped = OperationRecord::cleanup(&unroutable);
        assert_eq!(skipped.outcome(), OperationOutcome::Skipped);
        skipped.outcome = None;
        assert_eq!(skipped.outcome(), OperationOutcome::Skipped);

        // One real failure in the same run is still Failed, not Skipped.
        let mut mixed = report.clone();
        mixed
            .failed
            .push((PathBuf::from("/home/me/locked"), "os error 5".into()));
        let mut failed = OperationRecord::cleanup(&mixed);
        assert_eq!(failed.outcome(), OperationOutcome::Failed);
        failed.outcome = None;
        assert_eq!(failed.outcome(), OperationOutcome::Failed);
    }

    #[test]
    fn privacy_runs_are_audit_only_and_never_restorable() {
        use crate::cleanup::{FailedCleanupItem, FailureReason, ProtectedItem};
        use crate::privacy::PrivacyReport;

        let report = PrivacyReport {
            attempted_count: 3,
            success_count: 2,
            freed_bytes: 4096,
            failed: vec![FailedCleanupItem {
                path: PathBuf::from("/home/me/.bash_history"),
                reason: "permission denied".into(),
                reason_kind: FailureReason::PermissionDenied,
            }],
            protected: vec![ProtectedItem {
                path: PathBuf::from("/home/me/.zsh_history"),
                reason: "pre-delete validation: path is under a directory the user excluded".into(),
                kind: FailureReason::UserExcluded,
            }],
            cancelled: false,
        };

        let record = OperationRecord::privacy(&report);
        assert_eq!(record.kind, OperationKind::Privacy);
        assert!(!record.kind.is_restorable());
        assert!(record.trashed.is_empty(), "privacy must not claim an undo");
        assert_eq!(record.item_count, 3);
        assert_eq!(record.success_count, 2);
        assert_eq!(record.failed_count, 1);
        assert_eq!(record.protected_count, 1);
        assert_eq!(record.freed_bytes, 4096);
        assert_eq!(record.outcome(), OperationOutcome::Partial);

        // Only refusals: skipped, exactly like a cleanup run that every rule
        // refused, so the History page uses one verdict for both kinds.
        let refused = PrivacyReport {
            attempted_count: 1,
            success_count: 0,
            freed_bytes: 0,
            failed: Vec::new(),
            protected: report.protected.clone(),
            cancelled: false,
        };
        assert_eq!(
            OperationRecord::privacy(&refused).outcome(),
            OperationOutcome::Skipped
        );
    }

    #[test]
    fn startup_toggles_are_not_counted_as_cleanups() {
        let mut history = OperationHistory::new();
        history.append(
            OperationRecord::startup_toggle("Foo", false),
            &PresentVolumes,
        );
        history.append(OperationRecord::purge(4096, 3), &PresentVolumes);
        let mut cleanup = record(Utc::now());
        cleanup.freed_bytes = 1024;
        history.append(cleanup, &PresentVolumes);

        assert_eq!(history.cleanup_count_in_days(7), 1);
        assert_eq!(history.success_count_in_days(7), 0);
        assert_eq!(history.failed_count_in_days(7), 0);
        // The purge's 4096 bytes were already reported by the cleanup that
        // moved them; only the cleanup's own 1024 counts toward the trend.
        assert_eq!(history.freed_in_days(7), 1024);
    }

    #[test]
    fn startup_record_round_trips_its_detail() {
        let json = serde_json::to_string(&OperationRecord::startup_toggle("Foo", false)).unwrap();
        let back: OperationRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.kind, OperationKind::Startup);
        assert_eq!(back.outcome(), OperationOutcome::Completed);
        let detail = back.detail.clone().unwrap();
        assert_eq!(detail.subject.as_deref(), Some("Foo"));
        assert_eq!(detail.startup_enabled, Some(false));
        assert!(back.failed.is_empty());
        assert!(!back.has_details());
    }

    #[test]
    fn optimize_and_maintenance_records_keep_their_kind_and_verdict() {
        let optimize = OperationRecord::optimize(
            "show_file_extensions",
            true,
            "HideFileExt=1",
            "HideFileExt=0",
        );
        assert_eq!(optimize.kind, OperationKind::Optimize);
        assert_eq!(optimize.outcome(), OperationOutcome::Completed);
        let detail = optimize.detail.clone().unwrap();
        assert_eq!(detail.setting_id.as_deref(), Some("show_file_extensions"));
        assert_eq!(detail.previous.as_deref(), Some("HideFileExt=1"));
        assert_eq!(detail.next.as_deref(), Some("HideFileExt=0"));
        assert!(!optimize.has_details());

        let handed =
            OperationRecord::maintenance("refresh_icons", OperationOutcome::HandedOver, None);
        assert_eq!(handed.kind, OperationKind::Maintenance);
        assert_eq!(handed.outcome(), OperationOutcome::HandedOver);
        assert_ne!(handed.outcome(), OperationOutcome::Completed);
        assert_eq!(handed.success_count, 0);
        assert_eq!(handed.failed_count, 0);

        let failed = OperationRecord::maintenance(
            "restart_explorer",
            OperationOutcome::Failed,
            Some(crate::cleanup::FailureReason::NotFound),
        );
        assert_eq!(failed.outcome(), OperationOutcome::Failed);
        assert_eq!(failed.failed_count, 1);
        assert_eq!(
            failed.detail.clone().unwrap().failure,
            Some(crate::cleanup::FailureReason::NotFound)
        );

        // The verdict and the detail survive a JSON round trip; a reader from
        // before this variant existed still parses the row as Unknown rather
        // than dropping the audit trail.
        let json = serde_json::to_string(&handed).unwrap();
        let back: OperationRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.outcome(), OperationOutcome::HandedOver);
        assert_eq!(
            back.detail.unwrap().maintenance_action.as_deref(),
            Some("refresh_icons")
        );
    }

    #[test]
    fn uninstall_outcome_follows_the_exit_code() {
        assert_eq!(
            OperationRecord::uninstall("Foo", Ok(0)).outcome(),
            OperationOutcome::Completed
        );
        assert_eq!(
            OperationRecord::uninstall("Foo", Ok(3010)).outcome(),
            OperationOutcome::Completed
        );
        assert_eq!(
            OperationRecord::uninstall("Foo", Ok(1602)).outcome(),
            OperationOutcome::Failed
        );
        assert_eq!(
            OperationRecord::uninstall("Foo", Err("spawn failed")).outcome(),
            OperationOutcome::Failed
        );
    }

    #[test]
    fn expired_records_still_owning_trash_are_kept() {
        let dir = temp_dir("retain");
        let trash_file = dir.join("volume").join(".clv-trash").join("kept.bin");
        let missing_file = dir.join("volume").join(".clv-trash").join("gone.bin");
        fs::create_dir_all(trash_file.parent().unwrap()).unwrap();
        fs::write(&trash_file, b"x").unwrap();

        let old = Utc::now() - Duration::days(HISTORY_RETENTION_DAYS + 10);
        let mut kept = record(old);
        kept.trashed = vec![entry(&trash_file)];
        let mut gone = record(old);
        gone.trashed = vec![entry(&missing_file)];
        let plain = record(old);

        let mut history = OperationHistory::new();
        history.append(kept, &PresentVolumes);
        history.append(gone, &PresentVolumes);
        history.append(plain, &PresentVolumes);

        // The live file keeps its record; the missing file on a reachable
        // volume does not; a record with no provenance expires normally.
        assert_eq!(history.records.len(), 1);
        assert_eq!(
            history.records[0].trashed[0].trash_path.as_path(),
            trash_file.as_path()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A restore puts the bytes back on the disk, so the record must stop
    /// claiming them — otherwise the row and the dashboard keep counting space
    /// the user got back as freed. Restoring a registry key is not a byte event.
    #[test]
    fn restoring_a_trashed_file_unclaims_its_bytes() {
        let now = Utc::now();
        let mut history = OperationHistory::new();
        let mut cleanup = record(now);
        cleanup.freed_bytes = 3 * 1024;
        let mut first = entry(&PathBuf::from("/v/.clv-trash/a"));
        first.size_bytes = 1024;
        let mut second = entry(&PathBuf::from("/v/.clv-trash/b"));
        second.size_bytes = 2048;
        cleanup.trashed = vec![first, second];
        history.records.push(cleanup);

        history.remove_trashed(Path::new("/v/.clv-trash/a"));
        assert_eq!(history.records[0].trashed.len(), 1);
        assert_eq!(history.records[0].freed_bytes, 2 * 1024);
        assert_eq!(history.freed_in_days(7), 2 * 1024);

        // Registry backups restore a key: no bytes were freed, none are unclaimed.
        let mut cleanup = record(now);
        cleanup.freed_bytes = 512;
        let mut reg = entry(&PathBuf::from("/v/.clv-trash/key.reg"));
        reg.kind = TrashedEntryKind::RegistryKey;
        reg.size_bytes = 512;
        cleanup.trashed = vec![reg];
        history.records.clear();
        history.records.push(cleanup);
        history.remove_trashed(Path::new("/v/.clv-trash/key.reg"));
        assert!(history.records[0].trashed.is_empty());
        assert_eq!(history.records[0].freed_bytes, 512);
    }

    #[test]
    fn the_count_cap_never_drops_provenance() {
        let dir = temp_dir("cap");
        let trash_file = dir.join("volume").join(".clv-trash").join("kept.bin");
        fs::create_dir_all(trash_file.parent().unwrap()).unwrap();
        fs::write(&trash_file, b"x").unwrap();

        let now = Utc::now();
        let mut history = OperationHistory::new();
        // The oldest record owns a file that still exists.
        let mut oldest = record(now - Duration::days(1));
        oldest.trashed = vec![entry(&trash_file)];
        history.records.push(oldest);
        for _ in 0..HISTORY_MAX_RECORDS {
            history
                .records
                .push(OperationRecord::startup_toggle("Foo", true));
        }

        let mut newest = record(now);
        newest.freed_bytes = 1;
        history.append(newest, &PresentVolumes);

        assert_eq!(history.records.len(), HISTORY_MAX_RECORDS);
        assert!(history.records.iter().any(|r| !r.trashed.is_empty()));
    }

    #[test]
    fn failure_reason_kind_survives_a_round_trip() {
        let mut rec = record(Utc::now());
        rec.failed.push(FailedCleanupItem {
            path: PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts"),
            reason: "os error 5".into(),
            reason_kind: FailureReason::PermissionDenied,
        });
        rec.failed_count = 1;
        let json = serde_json::to_string(&rec).unwrap();
        let back: OperationRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.failed[0].reason_kind, FailureReason::PermissionDenied);
        assert_eq!(back.outcome(), OperationOutcome::Failed);
        assert!(back.has_details());
    }
}

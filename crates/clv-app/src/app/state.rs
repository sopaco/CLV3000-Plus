use crate::i18n::I18n;
use crate::prelude::*;
use crate::services::apps::{AppScanPoll, poll_app_scan, spawn_app_scan};
use crate::services::{
    cleanup::{CleanupPoll, poll_cleanup, spawn_cleanup},
    scan::{ScanPoll, poll_scan, spawn_scan},
};
use chrono::Utc;
use clv_core::{
    AnalysisViewMode, AppEntry, AppScanReport, AppSettings, CleanupBucket, ExcludePath, Language,
    MatchQuality, OperationHistory, OperationOutcome, OperationRecord, PrivacyReport, RiskLevel,
    ScanItem, ScanReport, TrashRootUsage, TrashedEntry, TrashedEntryKind, UiSession,
    cleanup_outcome, default_selected_item_ids, detect_agent_projects, diagnostics_dir,
    exclude_path_is_usable, format_bytes, item_cleanup_bucket, load_last_app_scan, load_last_scan,
    load_ui_session, non_absolute_excludes, normalize_excludes, privacy_outcome, purge_all_trash,
    purge_old_trash, resolve_language, restore_trashed, rule_description_matches_query,
    save_last_app_scan, save_last_scan, save_settings, save_ui_session, scan_phase_preparing,
    scan_reminder_days, trash_dir, trash_usage, trashed_entry_available, trashed_volume_present,
    uninstaller_succeeded,
};
use clv_platform::{pick_folders, primary_disk_usage};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Ids a bulk selection is allowed to add. Protected paths (toolchains, OS
/// caches) are never deletable, so "select all" must skip them. Pure so the
/// rule is covered by a unit test without a UI.
fn bulk_selectable_ids<'a>(items: impl IntoIterator<Item = &'a ScanItem>) -> Vec<String> {
    items
        .into_iter()
        .filter(|item| item.risk != RiskLevel::Protected)
        .map(|item| item.id.clone())
        .collect()
}

/// Items whose removal a normal token cannot perform. The Windows Installer
/// cache and machine-wide `HKLM` residue both need an elevated process; the
/// UI uses this to offer the restart-as-administrator flow **before** a
/// cleanup burns through and reports failures.
fn item_needs_elevation(item: &ScanItem) -> bool {
    item.category == clv_core::CleanupCategory::InstallerCache
        || item
            .path
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("HKLM")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppPage {
    Dashboard,
    Cleanup,
    Agent,
    Startup,
    Process,
    LargeFiles,
    Apps,
    Settings,
    Onboarding,
    /// Disk space drill-down. Index 9 is appended on purpose: `ui_session.json`
    /// persists `page_index`, and inserting before Settings would silently
    /// restore existing users onto a page they never opened.
    Analysis,
    /// Local trace cleanup. Appended at index 11 for the same persistence
    /// reason; index 10 is now a hole that resolves to the dashboard. Index 12
    /// is retired (it held the removed System page) and also resolves there.
    Privacy,
}

impl AppPage {
    pub fn title(self, i18n: &I18n) -> &'static str {
        i18n.page_title(self)
    }

    pub fn index(self) -> usize {
        match self {
            Self::Dashboard => 0,
            Self::Cleanup => 1,
            Self::Agent => 2,
            Self::Startup => 3,
            Self::Process => 4,
            Self::LargeFiles => 5,
            Self::Apps => 6,
            Self::Settings => 7,
            Self::Onboarding => 8,
            Self::Analysis => 9,
            Self::Privacy => 11,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Cleanup,
            2 => Self::Agent,
            3 => Self::Startup,
            4 => Self::Process,
            5 => Self::LargeFiles,
            6 => Self::Apps,
            7 => Self::Settings,
            9 => Self::Analysis,
            11 => Self::Privacy,
            // Never restore straight into onboarding; the shell decides that.
            // Index 10 used to be the History page and index 12 the retired
            // System page; stale snapshots on either hole fall back to the
            // dashboard rather than shifting another page into their slot.
            _ => Self::Dashboard,
        }
    }

    /// Stable id for page-transition animations (changes when navigating).
    pub fn transition_key(self) -> &'static str {
        match self {
            Self::Dashboard => "page-dashboard",
            Self::Cleanup => "page-cleanup",
            Self::Agent => "page-agent",
            Self::Startup => "page-startup",
            Self::Process => "page-process",
            Self::LargeFiles => "page-large-files",
            Self::Apps => "page-apps",
            Self::Settings => "page-settings",
            Self::Onboarding => "page-onboarding",
            Self::Analysis => "page-analysis",
            Self::Privacy => "page-privacy",
        }
    }
}

/// Which *source* of cleanup items the Clean page shows.
///
/// This is deliberately one dimension only. Risk (safe / caution / protected)
/// is a separate, composable `safe_only` toggle on `AppStore`; the old
/// `CleanupFilter` enum mixed both dimensions into one radio group, so picking
/// a category silently disabled "safe only" and vice versa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupScope {
    All,
    ProjectBuildCache,
    SharedToolCache,
    DevEnvironment,
    AiGenerated,
    SystemCache,
    /// Conservative orphan residue from `clv_core::orphans`.
    OrphanResidue,
    /// Windows Installer cache (`C:\Windows\Installer`) packages no installed
    /// product or patch references.
    InstallerCache,
}

impl CleanupScope {
    /// Sidebar order; also the index into `cleanup_scope_counts()`.
    pub const ORDER: [Self; 8] = [
        Self::All,
        Self::ProjectBuildCache,
        Self::SharedToolCache,
        Self::DevEnvironment,
        Self::AiGenerated,
        Self::SystemCache,
        Self::OrphanResidue,
        Self::InstallerCache,
    ];

    pub fn bucket(self) -> Option<CleanupBucket> {
        match self {
            Self::All => None,
            Self::ProjectBuildCache => Some(CleanupBucket::ProjectBuildCache),
            Self::SharedToolCache => Some(CleanupBucket::SharedToolCache),
            Self::DevEnvironment => Some(CleanupBucket::DevEnvironment),
            Self::AiGenerated => Some(CleanupBucket::AiGenerated),
            Self::SystemCache => Some(CleanupBucket::SystemCache),
            Self::OrphanResidue => Some(CleanupBucket::OrphanResidue),
            Self::InstallerCache => Some(CleanupBucket::InstallerCache),
        }
    }

    pub fn index(self) -> usize {
        Self::ORDER.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Self {
        Self::ORDER.get(index).copied().unwrap_or(Self::All)
    }
}

/// Everything the Clean page needs about the *current view*, computed in one
/// pass. A single source of truth keeps counts, the list, selection summaries
/// and the cleanup CTA from disagreeing with each other — and avoids rescanning
/// (and re-sorting) the whole report several times per frame.
#[derive(Debug, Clone, Default)]
pub struct CleanupViewStats {
    pub indices: Vec<usize>,
    /// Per-scope counts, indexed by `CleanupScope::ORDER`.
    pub scope_counts: [usize; 8],
    pub selected_count: usize,
    pub selected_bytes: u64,
    /// Items the current view offers to clean (scope + safety + search),
    /// excluding Protected rows even in Expert Mode. Drives the "current
    /// filter N · X" line so it moves with the safety toggle.
    pub view_count: usize,
    pub view_bytes: u64,
    pub hidden_selected_count: usize,
    pub protected_hidden_count: usize,
    /// Caution items hidden purely because `safe_only` is on.
    pub safety_hidden_count: usize,
    pub safety_hidden_bytes: u64,
    /// Caution items that are currently visible (safety off), for the
    /// "included" hint on the same toggle.
    pub caution_visible_count: usize,
    pub caution_visible_bytes: u64,
}

pub struct AppStore {
    pub settings: AppSettings,
    pub page: AppPage,
    /// Which body the space-analysis page draws: the list (default) or the
    /// treemap. Lives here only so the 5-second session snapshot persists it.
    pub analysis_view: AnalysisViewMode,
    /// Whether the user has picked a view at least once. Persisted next to
    /// `analysis_view` so a snapshot written before that choice existed does
    /// not pin the page to the old default.
    pub analysis_view_chosen: bool,
    pub last_report: Option<ScanReport>,
    pub selected_item_ids: HashSet<String>,
    pub scanning: bool,
    pub cleaning: bool,
    /// Whether this process holds an elevated token. Immutable for the
    /// process lifetime: the only way to change it is a relaunch.
    pub elevated: bool,
    pub scan_phase: String,
    pub scan_items_found: usize,
    pub scan_bytes_found: u64,
    pub scan_current_path: Option<String>,
    pub cleanup_completed: usize,
    pub cleanup_total: usize,
    pub cleanup_freed_bytes: u64,
    pub cleanup_current_path: Option<String>,
    /// Successful paths of the most recent finished cleanup. The space-analysis
    /// page keeps its own measured tree, so it prunes deleted nodes from this
    /// list instead of waiting for the user to run another full walk.
    pub last_cleanup_removed_paths: Vec<PathBuf>,
    /// Incremented whenever a cleanup finishes. Comparing this counter lets
    /// views react to a completed cleanup without inspecting every field or
    /// firing on progress ticks.
    pub cleanup_finished_seq: u64,
    /// `soft_delete` in force for the current (or most recent) cleanup run.
    ///
    /// Not always `settings.soft_delete`: the analysis page forces recoverable
    /// deletion for its own run without touching the stored preference, so the
    /// completion summary and the progress HUD must read the value the worker
    /// was actually given — otherwise the confirmation promises a recovery
    /// area and the completion notice claims a permanent delete.
    pub cleanup_soft_delete_effective: bool,
    pub status_message: Option<String>,
    /// Text last sampled by the status-bar auto-dismiss ticker, and when it
    /// first appeared. UI bookkeeping only — never persisted.
    status_notice_seen: Option<String>,
    status_notice_since: std::time::Instant,
    /// Source dimension of the Clean-page filter (single-select).
    pub cleanup_scope: CleanupScope,
    /// Risk dimension, composes with any scope instead of replacing it.
    pub safe_only: bool,
    pub search_query: String,
    pub disk_total: u64,
    pub disk_used: u64,
    pub startup_count: usize,
    /// False until the first startup-item enumeration finishes. The dashboard
    /// shows "—" instead of a misleading 0 in the meantime.
    pub startup_loaded: bool,
    startup_loading: bool,
    pub process_refresh_trigger: u64,
    /// Audit trail for every operation the app performed (cleanup, uninstall,
    /// startup toggle, purge). The dashboard reads it for its 7/30-day figures;
    /// the History page renders it row by row.
    pub operation_history: OperationHistory,
    pub pending_cleanup_notification: Option<String>,
    /// Verdict of the run behind [`Self::pending_cleanup_notification`], used to
    /// pick the toast title and colour. A stopped or failed run must not be
    /// toasted as a completed cleanup.
    pub pending_cleanup_outcome: OperationOutcome,
    /// Same pair for a privacy run. Kept separate from the cleanup fields so a
    /// privacy verdict can never be worded, or coloured, as a cleanup result.
    pub pending_privacy_notification: Option<String>,
    pub pending_privacy_outcome: OperationOutcome,
    /// Bytes sitting in the recycle area: cleaned but not yet returned to the OS.
    pub pending_trash_bytes: u64,
    pub pending_trash_count: usize,
    /// Per-volume rows: each recovery area, its bytes, and whether its volume
    /// is mounted. The dashboard shows more than one row only when the user
    /// cleaned items on other volumes.
    pub pending_trash_roots: Vec<TrashRootUsage>,
    pub purging_trash: bool,
    /// Days since the last scan when the weekly checkup reminder should show.
    pub scan_reminder_days: Option<i64>,
    // ── App uninstaller (apps view) state ─────────────────────────────────
    /// On-demand app scan report; separate from `last_report` so dashboard
    /// figures never absorb app-residue bytes.
    pub app_report: Option<AppScanReport>,
    pub app_scanning: bool,
    /// An official uninstaller is running (or the one-click flow is waiting
    /// for it). While set, scan / clean / uninstall actions stay disabled so
    /// the post-uninstall cleanup cannot race a second click.
    pub app_uninstalling: bool,
    pub app_scan_current_path: Option<String>,
    pub app_scan_apps_found: usize,
    /// App id shown in the detail pane.
    pub selected_app_id: Option<String>,
    /// Detail pane shows the broken-links pseudo-entry instead of an app.
    pub show_stray_links: bool,
    /// Checked related-item / stray-link ids within the apps view. Separate
    /// namespace from the cleanup view's `selected_item_ids`.
    pub app_selected_item_ids: HashSet<String>,
    scan_cancel: Option<Arc<AtomicBool>>,
    cleanup_cancel: Option<Arc<AtomicBool>>,
    app_scan_cancel: Option<Arc<AtomicBool>>,
    scan_restart_pending: bool,
    progress_hud: Option<Entity<super::hud::ProgressHud>>,
    /// Last persisted UI snapshot; the periodic saver compares against this
    /// so an idle window does not rewrite `ui_session.json` every few seconds.
    ui_session_snapshot: Option<UiSession>,
}

impl AppStore {
    /// How long a transient status-bar notice stays visible.
    ///
    /// Long enough to read, short enough that a one-off "Saved" / "Scan done"
    /// notice cannot permanently mask the standing scan summary.
    pub const STATUS_NOTICE_TTL: Duration = Duration::from_secs(8);

    pub fn i18n(&self) -> I18n {
        I18n::from_settings(&self.settings)
    }

    /// Dismiss a transient status-bar notice once [`Self::STATUS_NOTICE_TTL`]
    /// has elapsed.
    ///
    /// Driven by a 1s ticker rather than a per-assignment timer: comparing
    /// against the last sampled text means none of the ~30 `status_message`
    /// assignment sites has to remember to arm anything.
    pub fn tick_status_notice(&mut self, cx: &mut Context<Self>) {
        let Some(msg) = self.status_message.as_deref() else {
            self.status_notice_seen = None;
            return;
        };
        if self.status_notice_seen.as_deref() != Some(msg) {
            self.status_notice_seen = Some(msg.to_string());
            self.status_notice_since = std::time::Instant::now();
        } else if self.status_notice_since.elapsed() >= Self::STATUS_NOTICE_TTL {
            self.status_message = None;
            self.status_notice_seen = None;
            cx.notify();
        }
    }

    pub fn language(&self) -> Language {
        resolve_language(self.settings.language)
    }

    pub fn new(settings: AppSettings, cx: &mut Context<Self>) -> Self {
        let onboarding_done = settings.onboarding_done;
        let ui = load_ui_session();
        let last_report = load_last_scan();
        // Restore the user's manual selection when a session exists. An empty
        // saved selection is meaningful (the user unchecked everything), so
        // `None` — not an empty vector — means "fall back to safe defaults".
        let selected_item_ids = match ui.selected_item_ids.clone() {
            Some(ids) => {
                // Drop ids that no longer exist and Protected ones a previous
                // build could have stored: those paths must never be deleted.
                let live: HashSet<String> = last_report
                    .as_ref()
                    .map(|report| {
                        report
                            .items
                            .iter()
                            .filter(|item| item.risk != RiskLevel::Protected)
                            .map(|item| item.id.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                ids.into_iter().filter(|id| live.contains(id)).collect()
            }
            None => last_report
                .as_ref()
                .map(|r| default_selected_item_ids(&r.items))
                .unwrap_or_default(),
        };
        let operation_history = OperationHistory::load();
        let scan_reminder = if settings.auto_scan_weekly {
            scan_reminder_days(
                last_report.as_ref().and_then(|report| report.scanned_at),
                Utc::now(),
            )
        } else {
            None
        };
        let trash_days = settings.soft_delete_days;
        // The Clean page's own toggle is the initial "effective" value; a run
        // that overrides it (analysis) updates the field when it starts.
        let cleanup_soft_delete_effective = settings.soft_delete;
        // A cached app report may predate a cleanup (or a manual delete in
        // Finder): demote entries whose bundle is gone before the first
        // render, so rows never claim a deleted app is still installed.
        let app_report = load_last_app_scan().map(|mut report| {
            report.normalize_install_state();
            report
        });

        let mut store = Self {
            settings,
            page: if onboarding_done {
                AppPage::from_index(ui.page_index)
            } else {
                AppPage::Dashboard
            },
            analysis_view: ui.effective_analysis_view(),
            analysis_view_chosen: ui.analysis_view_chosen,
            last_report,
            selected_item_ids,
            scanning: false,
            cleaning: false,
            elevated: clv_platform::is_elevated(),
            scan_phase: String::new(),
            scan_items_found: 0,
            scan_bytes_found: 0,
            scan_current_path: None,
            cleanup_completed: 0,
            cleanup_total: 0,
            cleanup_freed_bytes: 0,
            cleanup_current_path: None,
            last_cleanup_removed_paths: Vec::new(),
            cleanup_finished_seq: 0,
            cleanup_soft_delete_effective,
            status_message: None,
            status_notice_seen: None,
            status_notice_since: std::time::Instant::now(),
            cleanup_scope: {
                let scope = CleanupScope::from_index(ui.scope_index);
                // A session saved while an installer cache existed must not
                // restore an invisible filter on a host without one.
                if !cfg!(target_os = "windows") && scope == CleanupScope::InstallerCache {
                    CleanupScope::All
                } else {
                    scope
                }
            },
            safe_only: ui.safe_only,
            search_query: ui.search_query.clone(),
            disk_total: 0,
            disk_used: 0,
            startup_count: 0,
            startup_loaded: false,
            startup_loading: false,
            process_refresh_trigger: 0,
            operation_history,
            pending_cleanup_notification: None,
            pending_cleanup_outcome: OperationOutcome::Completed,
            pending_privacy_notification: None,
            pending_privacy_outcome: OperationOutcome::Completed,
            pending_trash_bytes: 0,
            pending_trash_count: 0,
            pending_trash_roots: Vec::new(),
            purging_trash: false,
            scan_reminder_days: scan_reminder,
            app_report,
            app_scanning: false,
            app_uninstalling: false,
            app_scan_current_path: None,
            app_scan_apps_found: 0,
            selected_app_id: None,
            show_stray_links: false,
            app_selected_item_ids: HashSet::new(),
            scan_cancel: None,
            cleanup_cancel: None,
            app_scan_cancel: None,
            scan_restart_pending: false,
            progress_hud: None,
            ui_session_snapshot: Some(ui),
        };
        store.purge_expired_trash(trash_days, cx);
        store.report_history_recovery(cx);
        // Persist the reconciliation so the cached report stops claiming that
        // a vanished bundle is installed even if the app is closed right away.
        if let Some(report) = &store.app_report {
            let _ = save_last_app_scan(report);
        }
        store.refresh_disk_usage_async(cx);
        // Enumerate startup items once at launch so the dashboard tile and the
        // health score do not start at 0 and then jump after the user happens
        // to visit the Startup page.
        store.ensure_startup_loaded(cx);
        store.start_ui_session_snapshot(cx);
        store.start_weekly_scan_scheduler(cx);
        store
    }

    fn ui_session_snapshot(&self) -> UiSession {
        let mut ids: Vec<String> = self.selected_item_ids.iter().cloned().collect();
        ids.sort();
        UiSession {
            selected_item_ids: Some(ids),
            scope_index: self.cleanup_scope.index(),
            safe_only: self.safe_only,
            search_query: self.search_query.clone(),
            page_index: self.page.index(),
            analysis_view: self.analysis_view,
            analysis_view_chosen: self.analysis_view_chosen,
        }
    }

    /// Views mutate filter / search / selection fields directly, so a
    /// periodic snapshot is more reliable than hooking every setter. Nothing
    /// is written while the state is unchanged.
    fn start_ui_session_snapshot(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let changed = weak
                    .update(cx, |store, _| {
                        let snapshot = store.ui_session_snapshot();
                        if store.ui_session_snapshot.as_ref() == Some(&snapshot) {
                            None
                        } else {
                            store.ui_session_snapshot = Some(snapshot.clone());
                            Some(snapshot)
                        }
                    })
                    .ok()
                    .flatten();
                if let Some(snapshot) = changed {
                    save_ui_session(&snapshot);
                }
            }
        })
        .detach();
    }

    /// `auto_scan_weekly` used to be only a reminder banner. Run the actual
    /// weekly scan while the app is open, once the previous scan is seven days
    /// old and no other task is running.
    fn start_weekly_scan_scheduler(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                let due = weak
                    .update(cx, |store, _| {
                        if !store.settings.auto_scan_weekly {
                            return false;
                        }
                        let last = store
                            .last_report
                            .as_ref()
                            .and_then(|report| report.scanned_at);
                        scan_reminder_days(last, Utc::now()).is_some()
                            && !store.scanning
                            && !store.cleaning
                            && !store.app_scanning
                    })
                    .unwrap_or(false);
                if due {
                    let _ = weak.update(cx, |store, cx| {
                        store.start_scan(cx);
                    });
                }
            }
        })
        .detach();
    }

    /// Single write path for settings so every view change is persisted and a
    /// save failure is surfaced instead of silently ignored.
    pub fn update_settings<F>(&mut self, update: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&mut AppSettings),
    {
        update(&mut self.settings);
        if let Err(e) = save_settings(&self.settings) {
            tracing::warn!("settings could not be saved: {e}");
            self.status_message = Some(self.i18n().settings_save_failed(&e.to_string()));
        }
        cx.notify();
    }

    /// Restore the most recent recycle-area entries in one step. Deliberately
    /// exposed as an explicit button rather than a global Cmd+Z binding, which
    /// would steal the native undo shortcut from text inputs.
    pub fn undo_last_cleanup(&mut self, cx: &mut Context<Self>) {
        if self.busy_with_cleanup(cx) {
            return;
        }
        // Restore the whole most recent cleanup, not an arbitrary slice of it.
        // Pick the newest record that holds file entries even when its volume is
        // currently unplugged, so "undo" explains the situation instead of
        // claiming there is nothing to restore.
        let Some(record) = self.operation_history.records.iter().rev().find(|record| {
            record
                .trashed
                .iter()
                .any(|entry| entry.kind == TrashedEntryKind::File)
        }) else {
            self.status_message = Some(self.i18n().undo_nothing().into());
            cx.notify();
            return;
        };
        let locator = clv_platform::trash_volumes();
        let unavailable_label = record
            .trashed
            .iter()
            .find(|entry| {
                entry.kind == TrashedEntryKind::File
                    && !trashed_volume_present(entry, locator.as_ref())
            })
            .map(clv_core::trashed_entry_volume_label);
        let entries: Vec<TrashedEntry> = record
            .trashed
            .iter()
            .filter(|entry| entry.kind == TrashedEntryKind::File && trashed_entry_available(entry))
            .cloned()
            .collect();
        if entries.is_empty() {
            self.status_message = Some(match unavailable_label {
                Some(label) => self.i18n().restore_volume_unavailable(&label),
                None => self.i18n().undo_nothing().into(),
            });
            cx.notify();
            return;
        }

        let mut restored = 0usize;
        let mut failed = 0usize;
        let mut restored_paths = Vec::new();
        for entry in &entries {
            match restore_trashed(entry, locator.as_ref()) {
                Ok(()) => {
                    restored += 1;
                    restored_paths.push(entry.trash_path.clone());
                }
                Err(e) => {
                    failed += 1;
                    tracing::warn!("undo restore {}: {e}", entry.trash_path.display());
                }
            }
        }
        self.update_history(|history| {
            for path in &restored_paths {
                history.remove_trashed(path);
            }
        });
        self.refresh_pending_trash(cx);
        self.refresh_disk_usage_async(cx);
        self.status_message = Some(self.i18n().undo_summary(restored, failed));
        cx.notify();
    }

    /// True while a cleanup owns the history file, and says so.
    ///
    /// Every history write is a whole-file read-modify-write. The cleanup worker
    /// writes its record from its own thread, so a restore or a purge started
    /// during a run can lose either its own change or the cleanup's undo record
    /// — and a lost undo record orphans the files already in the recovery area.
    /// Rather than serialise the two, the operations are mutually exclusive.
    fn busy_with_cleanup(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.cleaning {
            return false;
        }
        self.status_message = Some(self.i18n().busy_please_wait().into());
        cx.notify();
        true
    }

    /// Say where an unreadable history file went.
    ///
    /// The file is quarantined before the next save can replace it (see
    /// `OperationHistory::load_from`), but the trail then looks empty — which
    /// reads as "nothing was ever recorded". The note names the backup so the
    /// user (or support) can recover it.
    fn report_history_recovery(&mut self, cx: &mut Context<Self>) {
        let warning = if let Some(backup) = self.operation_history.recovery_backup.take() {
            Some(
                self.i18n()
                    .history_load_recovered(&backup.display().to_string()),
            )
        } else if self.operation_history.write_blocked {
            // No backup could be made: say so instead of silently starting
            // empty, and stay read-only (the core type refuses to save).
            self.operation_history.write_blocked = false;
            Some(self.i18n().history_load_blocked().to_string())
        } else {
            None
        };
        let Some(warning) = warning else {
            return;
        };
        self.status_message = Some(match self.status_message.take() {
            Some(prior) if !prior.is_empty() => format!("{prior} · {warning}"),
            _ => warning,
        });
        cx.notify();
    }

    /// Apply a change to the history file and adopt the reloaded result.
    ///
    /// Every write is a whole-file read-modify-write, so the copy in memory is
    /// only evidence of what this process last saw. The cleanup pipeline appends
    /// its record from the worker thread (`persist_cleanup_history`) so a closed
    /// window cannot cost the user their undo information; saving a stale copy
    /// from the UI side would silently drop that record — taking with it the
    /// only provenance for files already sitting in the recovery area.
    fn update_history(&mut self, mutate: impl FnOnce(&mut OperationHistory)) {
        let mut history = OperationHistory::load();
        // A file that went unreadable since the last load was just quarantined;
        // keep the note so the status line can still name the backup.
        if let Some(backup) = history.recovery_backup.clone() {
            self.operation_history.recovery_backup = Some(backup);
        }
        mutate(&mut history);
        if let Err(e) = history.save() {
            tracing::warn!("operation history could not be saved: {e}");
            // The run itself succeeded; its audit line did not. Append instead
            // of replacing, so "uninstalled OldApp" and "the record is missing"
            // are both said instead of one hiding the other.
            let warning = self.i18n().history_save_failed(&e.to_string());
            self.status_message = Some(match self.status_message.take() {
                Some(prior) if !prior.is_empty() => format!("{prior} · {warning}"),
                _ => warning,
            });
        }
        self.operation_history = history;
    }

    /// Append one audit record and write it to disk.
    pub fn record_operation(&mut self, record: OperationRecord, cx: &mut Context<Self>) {
        // Pruning asks the locator whether a record's files could still exist:
        // only cleanup owns undo entries, and their provenance must outlive the
        // retention window.
        self.update_history(|history| {
            history.append(record, clv_platform::trash_volumes().as_ref())
        });
        cx.notify();
    }

    /// Export the current scan report next to the release logs so a support
    /// request can include it without asking the user to copy a screenshot.
    pub fn export_scan_report(&mut self, cx: &mut Context<Self>) {
        let Some(report) = &self.last_report else {
            self.status_message = Some(self.i18n().export_no_report().into());
            cx.notify();
            return;
        };
        let Some(dir) = diagnostics_dir() else {
            self.status_message = Some(self.i18n().export_failed("no diagnostics directory"));
            cx.notify();
            return;
        };
        let result = (|| -> anyhow::Result<PathBuf> {
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!(
                "scan-report-{}.json",
                Utc::now().format("%Y%m%d-%H%M%S")
            ));
            let json = serde_json::to_string_pretty(report)?;
            std::fs::write(&path, json)?;
            Ok(path)
        })();
        match result {
            Ok(path) => {
                self.status_message = Some(self.i18n().export_ok(&path.display().to_string()));
                let _ = open::that(&dir);
            }
            Err(e) => {
                tracing::warn!("scan report export failed: {e}");
                self.status_message = Some(self.i18n().export_failed(&e.to_string()));
            }
        }
        cx.notify();
    }

    /// Age-based purge of the recycle area, run once at startup. Keeps the
    /// dashboard's "pending release" figure honest by re-reading the history
    /// afterwards.
    fn purge_expired_trash(&mut self, days: u32, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let _ = cx
                .background_spawn(async move {
                    let locator = clv_platform::trash_volumes();
                    purge_old_trash(locator.as_ref(), days)
                })
                .await;
            weak.update(cx, |store, cx| {
                store.update_history(|history| {
                    history.prune_missing_trash(clv_platform::trash_volumes().as_ref())
                });
                store.refresh_pending_trash(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn refresh_pending_trash(&mut self, cx: &mut Context<Self>) {
        let history = self.operation_history.clone();
        cx.spawn(async move |weak, cx| {
            let usage = cx
                .background_spawn(async move {
                    let locator = clv_platform::trash_volumes();
                    trash_usage(locator.as_ref(), &history)
                })
                .await;
            weak.update(cx, |store, cx| {
                store.pending_trash_bytes = usage.bytes;
                store.pending_trash_count = usage.count;
                store.pending_trash_roots = usage.roots;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Toggle the weekly checkup reminder, recomputing whether it is due now.
    pub fn set_auto_scan_weekly(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.auto_scan_weekly = enabled;
        let _ = save_settings(&self.settings);
        self.scan_reminder_days = if enabled {
            scan_reminder_days(
                self.last_report
                    .as_ref()
                    .and_then(|report| report.scanned_at),
                Utc::now(),
            )
        } else {
            None
        };
        cx.notify();
    }

    pub fn dismiss_scan_reminder(&mut self, cx: &mut Context<Self>) {
        if self.scan_reminder_days.take().is_some() {
            cx.notify();
        }
    }

    /// Permanently delete the recycle area so the space actually returns to
    /// the OS. Soft delete only moves entries; this is the step users expect
    /// when they check their free space afterwards.
    pub fn purge_trash(&mut self, cx: &mut Context<Self>) {
        if self.purging_trash || self.pending_trash_count == 0 {
            return;
        }
        if self.busy_with_cleanup(cx) {
            return;
        }
        self.purging_trash = true;
        self.status_message = Some(self.i18n().purge_in_progress().into());
        cx.notify();
        let history = self.operation_history.clone();

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(async move {
                    let locator = clv_platform::trash_volumes();
                    purge_all_trash(locator.as_ref(), &history)
                })
                .await;
            weak.update(cx, |store, cx| {
                store.purging_trash = false;
                let i18n = store.i18n();
                match result {
                    Ok(summary) => {
                        let locator = clv_platform::trash_volumes();
                        // Reload + prune + save in one step: entries whose files
                        // just vanished must leave the file, or the next load
                        // revives them and the recovery card offers a restore for
                        // something that is already gone.
                        store.update_history(|history| {
                            history.prune_missing_trash(locator.as_ref())
                        });
                        store.refresh_pending_trash(cx);
                        let size = format_bytes(summary.freed_bytes);
                        store.pending_cleanup_outcome = OperationOutcome::Completed;
                        if summary.unavailable.is_empty() {
                            store.status_message = Some(i18n.purge_done(&size, summary.removed));
                            store.pending_cleanup_notification =
                                Some(i18n.purge_done_notification(&size, summary.remaining));
                        } else {
                            let labels = summary.unavailable.join(", ");
                            store.status_message =
                                Some(i18n.purge_done_unavailable(&size, summary.removed, &labels));
                            store.pending_cleanup_notification =
                                Some(i18n.purge_done_unavailable_notification(
                                    &size,
                                    summary.remaining,
                                    &labels,
                                ));
                        }
                        // Emptying the recovery area is an operation too: it is
                        // the step that actually returns space to the OS, so the
                        // dashboard trend and the History page must both show it.
                        // Recorded after the status line so a failed write appends
                        // its warning instead of hiding the purge result.
                        if summary.removed > 0 {
                            store.record_operation(
                                OperationRecord::purge(summary.freed_bytes, summary.removed),
                                cx,
                            );
                        }
                        store.refresh_disk_usage_async(cx);
                    }
                    Err(e) => {
                        store.status_message = Some(i18n.purge_failed(&e.to_string()));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Where the recycle area lives, for the "open folder" affordance.
    pub fn trash_location(&self) -> Option<PathBuf> {
        // Prefer the first recovery area that is reachable right now, so the
        // "open folder" button never points at an unplugged volume.
        self.pending_trash_roots
            .iter()
            .find(|root| root.available)
            .map(|root| root.path.clone())
            .or_else(trash_dir)
    }

    pub fn attach_progress_hud(&mut self, hud: Entity<super::hud::ProgressHud>) {
        self.progress_hud = Some(hud);
    }

    fn notify_progress_only(&self, cx: &mut Context<Self>) {
        if let Some(hud) = &self.progress_hud {
            hud.update(cx, |_, cx| cx.notify());
        }
    }

    pub fn is_item_selected(&self, id: &str) -> bool {
        self.selected_item_ids.contains(id)
    }

    pub fn kill_process_pid(&mut self, pid: u32, cx: &mut Context<Self>) {
        let i18n = self.i18n();
        self.status_message = Some(i18n.killing_process(pid));
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(async move { clv_platform::kill_process(pid) })
                .await;
            weak.update(cx, |store, cx| {
                let i18n = store.i18n();
                store.process_refresh_trigger = store.process_refresh_trigger.wrapping_add(1);
                store.status_message = Some(match result {
                    Ok(()) => i18n.process_killed(pid),
                    Err(e) => i18n.kill_process_failed(&e.to_string()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn refresh_disk_usage_async(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let usage = cx.background_spawn(async { disk_usage() }).await;
            weak.update(cx, |store, cx| {
                store.disk_total = usage.0;
                store.disk_used = usage.1;
                let tip = store.i18n().tray_tooltip(store.disk_used_percent());
                crate::tray::TrayController::set_global_tooltip(&tip);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn ensure_startup_loaded(&mut self, cx: &mut Context<Self>) {
        if self.startup_loaded || self.startup_loading {
            return;
        }
        self.startup_loading = true;
        cx.spawn(async move |weak, cx| {
            let count = cx
                .background_spawn(async { clv_platform::list_startup_items().len() })
                .await;
            weak.update(cx, |store, cx| {
                store.startup_count = count;
                store.startup_loaded = true;
                store.startup_loading = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The Startup page enumerates the real list (it needs names / toggles);
    /// keep the store's cached count in sync so the dashboard never disagrees.
    pub fn set_startup_count(&mut self, count: usize, cx: &mut Context<Self>) {
        self.startup_count = count;
        self.startup_loaded = true;
        self.startup_loading = false;
        cx.notify();
    }

    pub fn pick_scan_folders(&mut self, cx: &mut Context<Self>) {
        let title = self.i18n().pick_folders_title().to_string();
        cx.spawn(async move |weak, cx| {
            let picked = cx
                .background_spawn(async move { pick_folders(&title) })
                .await;
            if picked.is_empty() {
                return;
            }
            weak.update(cx, |store, cx| {
                for path in picked {
                    if !store.settings.scan_paths.iter().any(|p| p == &path) {
                        store.settings.scan_paths.push(path);
                    }
                }
                let _ = save_settings(&store.settings);
                store.status_message = Some(store.i18n().folders_added().into());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Add excluded directories through the native picker. Each picked folder
    /// starts with all three scopes on (the old, unscoped meaning); the user can
    /// narrow it per row afterwards.
    pub fn pick_exclude_folders(&mut self, cx: &mut Context<Self>) {
        let title = self.i18n().pick_exclude_folders_title().to_string();
        cx.spawn(async move |weak, cx| {
            let picked = cx
                .background_spawn(async move { pick_folders(&title) })
                .await;
            if picked.is_empty() {
                return;
            }
            weak.update(cx, |store, cx| {
                let mut entries = std::mem::take(&mut store.settings.exclude_paths);
                for path in picked {
                    if exclude_path_is_usable(&path) {
                        entries.push(ExcludePath::all(path));
                    }
                }
                store.settings.exclude_paths = normalize_excludes(entries);
                let _ = save_settings(&store.settings);
                store.status_message = Some(store.i18n().exclude_folders_added().into());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_page(&mut self, page: AppPage, cx: &mut Context<Self>) {
        if self.page == page {
            return;
        }
        self.page = page;
        if page == AppPage::Apps {
            // Entering the apps view refreshes a stale (≥24h) or missing
            // report; a fresh one is reused (PRD §5.2).
            self.ensure_app_scan(cx);
        }
        if page == AppPage::Settings {
            // Exclusions saved before relative entries were rejected can still
            // be in settings.json. They protect nothing (the scanner compares
            // absolute walk paths), and the rows can be removed by hand, so at
            // least name them when the page opens.
            let stale = non_absolute_excludes(&self.settings.exclude_paths);
            if !stale.is_empty() {
                let notice = self
                    .i18n()
                    .settings_exclude_paths_rejected(&stale.join(", "));
                self.status_message = Some(notice);
            }
        }
        cx.notify();
    }

    pub fn disk_free(&self) -> u64 {
        self.disk_total.saturating_sub(self.disk_used)
    }

    pub fn disk_used_percent(&self) -> f32 {
        if self.disk_total == 0 {
            0.0
        } else {
            (self.disk_used as f32 / self.disk_total as f32) * 100.0
        }
    }

    // ── Clean-page filtering ────────────────────────────────────────────────
    //
    // One predicate drives counts, the list, batch selection and the cleanup
    // CTA. Keeping these in sync is the whole point: the old code counted
    // items with one rule (ignoring search) and displayed them with another,
    // so sidebar numbers drifted away from the list as soon as a user typed.

    /// Conditions shared by every scope — expert-mode visibility, the safe-only
    /// toggle and the search query — live in [`compute_view_stats`]; scope is
    /// applied there separately so switching scopes never changes the numbers
    /// next to them.

    /// Single pass over the report for everything the page displays. Counts
    /// deliberately ignore the active scope, so switching scopes never makes
    /// the numbers next to them jump around.
    pub fn cleanup_view_stats(&self) -> CleanupViewStats {
        let Some(report) = &self.last_report else {
            return CleanupViewStats::default();
        };
        compute_view_stats(
            &report.items,
            &self.search_query,
            self.cleanup_scope.bucket(),
            self.safe_only,
            self.settings.expert_mode,
            &self.selected_item_ids,
        )
    }

    pub fn cleanup_scope_counts(&self) -> [usize; 8] {
        self.cleanup_view_stats().scope_counts
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        self.cleanup_view_stats().indices
    }

    /// Items checked **inside the current view**. This — not the global
    /// selection — is what the top summary, the footer, the confirmation
    /// dialog and the primary CTA all report and act on. Deleting items the
    /// user cannot currently see is the fastest way to lose their trust.
    pub fn visible_selected_items(&self) -> Vec<ScanItem> {
        let Some(report) = &self.last_report else {
            return Vec::new();
        };
        self.filtered_indices()
            .into_iter()
            .filter_map(|i| report.items.get(i).cloned())
            .filter(|item| item.risk != RiskLevel::Protected)
            .filter(|item| self.is_item_selected(&item.id))
            .collect()
    }

    pub fn visible_selected_count(&self) -> usize {
        self.visible_selected_items().len()
    }

    pub fn visible_selected_bytes(&self) -> u64 {
        self.visible_selected_items()
            .iter()
            .map(|item| item.size_bytes)
            .sum()
    }

    /// Checked items outside the current view, offered as an explicit
    /// "clean everything" secondary action.
    pub fn hidden_selected_count(&self) -> usize {
        self.selected_count()
            .saturating_sub(self.visible_selected_count())
    }

    pub fn protected_hidden_count(&self) -> usize {
        if self.settings.expert_mode {
            return 0;
        }
        self.protected_total_count()
    }

    /// Every Protected item in the report, visible or not. Expert mode shows
    /// them but bulk selection still skips them; the sidebar says so.
    pub fn protected_total_count(&self) -> usize {
        self.last_report
            .as_ref()
            .map(|report| {
                report
                    .items
                    .iter()
                    .filter(|item| item.risk == RiskLevel::Protected)
                    .count()
            })
            .unwrap_or(0)
    }

    pub fn has_active_cleanup_filters(&self) -> bool {
        self.cleanup_scope != CleanupScope::All
            || self.safe_only
            || !self.search_query.trim().is_empty()
    }

    pub fn reset_cleanup_filters(&mut self, cx: &mut Context<Self>) {
        self.cleanup_scope = CleanupScope::All;
        self.safe_only = false;
        self.search_query.clear();
        cx.notify();
    }

    /// All checked items in the scan report, regardless of the active sidebar filter.
    pub fn selected_items(&self) -> Vec<clv_core::ScanItem> {
        let Some(report) = &self.last_report else {
            return Vec::new();
        };
        report
            .items
            .iter()
            .filter(|i| self.is_item_selected(&i.id))
            // Protected paths (toolchains, OS caches) are never deletable.
            .filter(|i| i.risk != RiskLevel::Protected)
            .cloned()
            .collect()
    }

    pub fn selected_count(&self) -> usize {
        let Some(report) = &self.last_report else {
            return 0;
        };
        report
            .items
            .iter()
            .filter(|i| self.is_item_selected(&i.id) && i.risk != RiskLevel::Protected)
            .count()
    }

    pub fn selected_bytes(&self) -> u64 {
        let Some(report) = &self.last_report else {
            return 0;
        };
        report
            .items
            .iter()
            .filter(|i| self.is_item_selected(&i.id) && i.risk != RiskLevel::Protected)
            .map(|i| i.size_bytes)
            .sum()
    }

    /// True when `id` belongs to a Protected item in the current report.
    fn is_protected_item(&self, id: &str) -> bool {
        self.last_report.as_ref().is_some_and(|report| {
            report
                .items
                .iter()
                .any(|item| item.id == id && item.risk == RiskLevel::Protected)
        })
    }

    pub fn set_item_selected(&mut self, id: &str, selected: bool) {
        if selected {
            // "Select all", a restored session or a stale UI frame must never
            // put a Protected path into the cleanup set.
            if self.is_protected_item(id) {
                self.selected_item_ids.remove(id);
                return;
            }
            self.selected_item_ids.insert(id.to_string());
        } else {
            self.selected_item_ids.remove(id);
        }
    }

    pub fn toggle_item(&mut self, id: &str) {
        if self.selected_item_ids.contains(id) {
            self.selected_item_ids.remove(id);
        } else {
            if self.is_protected_item(id) {
                return;
            }
            self.selected_item_ids.insert(id.to_string());
        }
    }

    pub fn select_all_filtered(&mut self, selected: bool) {
        let items: Vec<&ScanItem> = {
            let Some(report) = &self.last_report else {
                return;
            };
            self.filtered_indices()
                .into_iter()
                .filter_map(|i| report.items.get(i))
                .collect()
        };
        if selected {
            self.selected_item_ids.extend(bulk_selectable_ids(items));
        } else {
            for item in items {
                self.selected_item_ids.remove(&item.id);
            }
        }
    }

    /// Select exactly one Agent project's items for the Clean page.
    ///
    /// Previously this *added* to the existing global selection, so a user
    /// could land on a filtered Clean page with dozens of invisible items
    /// still checked. Callers also reset the filters before invoking this.
    pub fn select_project_items(&mut self, project_path: &Path) {
        self.selected_item_ids.clear();
        if let Some(report) = &self.last_report {
            for item in &report.items {
                if item.project_root.as_deref() == Some(project_path)
                    && item.risk != RiskLevel::Protected
                {
                    self.selected_item_ids.insert(item.id.clone());
                }
            }
        }
    }

    pub fn project_has_caution_items(&self, project_path: &Path) -> bool {
        self.last_report.as_ref().is_some_and(|report| {
            report.items.iter().any(|item| {
                item.project_root.as_deref() == Some(project_path)
                    && item.risk == RiskLevel::Caution
            })
        })
    }

    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.scan_cancel {
            flag.store(true, Ordering::Relaxed);
        }
        self.status_message = Some(self.i18n().scan_cancelling().into());
        cx.notify();
    }

    pub fn cancel_cleanup(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.cleanup_cancel {
            flag.store(true, Ordering::Relaxed);
        }
        self.status_message = Some(self.i18n().cleanup_cancelling().into());
        cx.notify();
    }

    // ── App uninstaller (apps view) ────────────────────────────────────────

    /// Scan on entry only when the cached report is missing or older than
    /// 24 hours.
    fn ensure_app_scan(&mut self, cx: &mut Context<Self>) {
        if self.app_scanning {
            return;
        }
        if self
            .app_report
            .as_ref()
            .is_some_and(|r| r.is_fresh_within(24))
        {
            return;
        }
        self.start_app_scan(cx);
    }

    pub fn start_app_scan(&mut self, cx: &mut Context<Self>) {
        if self.app_scanning {
            return;
        }
        if self.scanning || self.cleaning || self.app_uninstalling {
            self.status_message = Some(self.i18n().busy_please_wait().into());
            cx.notify();
            return;
        }
        self.app_scanning = true;
        self.app_scan_current_path = None;
        self.app_scan_apps_found = 0;
        self.status_message = Some(self.i18n().app_scan_start_message().into());
        let cancel = Arc::new(AtomicBool::new(false));
        self.app_scan_cancel = Some(cancel.clone());
        cx.notify();
        self.notify_progress_only(cx);

        let job = spawn_app_scan(cancel);

        cx.spawn(async move |weak, cx| {
            let mut finished = false;
            while !finished {
                match poll_app_scan(&job.rx) {
                    AppScanPoll::Done(report) => {
                        weak.update(cx, |store, cx| {
                            store.app_scanning = false;
                            store.app_scan_cancel = None;
                            store.app_scan_current_path = None;
                            store.app_scan_apps_found = 0;
                            store.app_report = Some(report.clone());
                            let _ = save_last_app_scan(&report);
                            // Default checks: precise Safe residue plus every
                            // broken link; the bundle joins via the CTA.
                            let mut selected: HashSet<String> = report
                                .apps
                                .iter()
                                .flat_map(|a| a.default_selected_related_ids())
                                .collect();
                            selected.extend(report.stray_executables.iter().map(|i| i.id.clone()));
                            store.app_selected_item_ids = selected;
                            if let Some(current) = &store.app_report
                                && store
                                    .selected_app_id
                                    .as_ref()
                                    .is_none_or(|id| !current.apps.iter().any(|a| &a.id == id))
                            {
                                store.selected_app_id = current.apps.first().map(|a| a.id.clone());
                            }
                            store.status_message = Some(if report.cancelled {
                                store.i18n().app_scan_cancelled().into()
                            } else {
                                store.i18n().app_scan_complete().into()
                            });
                            cx.notify();
                        })
                        .ok();
                        finished = true;
                    }
                    AppScanPoll::Progress(progress) => {
                        weak.update(cx, |store, cx| {
                            store.app_scan_apps_found = progress.apps_found;
                            store.app_scan_current_path =
                                progress.current_path.map(|p| truncate_path_display(&p, 96));
                            store.notify_progress_only(cx);
                        })
                        .ok();
                    }
                    AppScanPoll::Disconnected => {
                        weak.update(cx, |store, cx| {
                            store.app_scanning = false;
                            store.app_scan_cancel = None;
                            store.app_scan_current_path = None;
                            store.app_scan_apps_found = 0;
                            store.status_message = Some(store.i18n().app_scan_interrupted().into());
                            cx.notify();
                        })
                        .ok();
                        finished = true;
                    }
                    AppScanPoll::Idle => {}
                }

                if finished {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            }
        })
        .detach();
    }

    pub fn cancel_app_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.app_scan_cancel {
            flag.store(true, Ordering::Relaxed);
        }
        self.status_message = Some(self.i18n().app_scan_cancelling().into());
        cx.notify();
    }

    /// The app currently shown in the detail pane.
    pub fn selected_app(&self) -> Option<&AppEntry> {
        let report = self.app_report.as_ref()?;
        let id = self.selected_app_id.as_ref()?;
        report.apps.iter().find(|a| &a.id == id)
    }

    pub fn is_app_item_selected(&self, id: &str) -> bool {
        self.app_selected_item_ids.contains(id)
    }

    pub fn set_app_item_selected(&mut self, id: &str, selected: bool) {
        if selected {
            self.app_selected_item_ids.insert(id.to_string());
        } else {
            self.app_selected_item_ids.remove(id);
        }
    }

    pub fn toggle_app_item(&mut self, id: &str) {
        if self.app_selected_item_ids.contains(id) {
            self.app_selected_item_ids.remove(id);
        } else {
            self.app_selected_item_ids.insert(id.to_string());
        }
    }

    /// Check / uncheck every non-protected related item of one category group.
    pub fn set_app_group_selected(
        &mut self,
        app: &AppEntry,
        category: clv_core::CleanupCategory,
        selected: bool,
    ) {
        for related in &app.related_items {
            if related.item.category == category && related.item.risk != RiskLevel::Protected {
                let id = related.item.id.clone();
                self.set_app_item_selected(&id, selected);
            }
        }
    }

    /// Checked related items of `app` (used by the uninstall CTA).
    pub fn selected_app_items(&self, app: &AppEntry) -> Vec<ScanItem> {
        app.related_items
            .iter()
            .filter(|r| self.is_app_item_selected(&r.item.id))
            .map(|r| r.item.clone())
            .collect()
    }

    /// Checked broken CLI links.
    pub fn selected_stray_executables(&self) -> Vec<ScanItem> {
        self.app_report
            .as_ref()
            .map(|r| {
                r.stray_executables
                    .iter()
                    .filter(|i| self.is_app_item_selected(&i.id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Items checked inside the apps view, regardless of the shown app.
    fn all_app_selected_items(&self) -> Vec<ScanItem> {
        let mut items = self
            .app_report
            .as_ref()
            .map(|r| {
                r.apps
                    .iter()
                    .flat_map(|a| a.related_items.iter().map(|r| &r.item))
                    .chain(r.stray_executables.iter())
                    .filter(|i| self.is_app_item_selected(&i.id))
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        items.sort_by(|a, b| a.path.cmp(&b.path));
        items
    }

    pub fn app_selected_bytes(&self) -> u64 {
        self.all_app_selected_items()
            .iter()
            .map(|i| i.size_bytes)
            .sum()
    }

    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
        // One global busy gate. A scan started while cleanup is running used to
        // overwrite `last_report` and rebuild the selection, erasing the
        // reconciliation the cleanup had just performed.
        if self.cleaning || self.app_scanning || self.app_uninstalling {
            self.status_message = Some(self.i18n().busy_please_wait().into());
            cx.notify();
            return;
        }
        if self.scanning {
            self.scan_restart_pending = true;
            self.cancel_scan(cx);
            return;
        }
        self.scanning = true;
        self.scan_restart_pending = false;
        self.scan_phase = scan_phase_preparing(self.language());
        self.scan_items_found = 0;
        self.scan_bytes_found = 0;
        self.scan_current_path = None;
        self.status_message = Some(self.i18n().scan_start_message());
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());
        cx.notify();
        self.notify_progress_only(cx);

        let settings = self.settings.clone();
        let job = spawn_scan(settings, cancel);

        cx.spawn(async move |weak, cx| {
            let mut finished = false;
            while !finished {
                match poll_scan(&job.rx) {
                    ScanPoll::Done(report) => {
                        let mut restart = false;
                        weak.update(cx, |store, cx| {
                            store.scanning = false;
                            store.scan_cancel = None;
                            store.scan_phase.clear();
                            store.scan_current_path = None;
                            store.selected_item_ids = default_selected_item_ids(&report.items);
                            let cancelled = report.cancelled;
                            // `report` is moved into `last_report` below, so
                            // snapshot the completeness flags first. The core
                            // type documents a budget-limited report as
                            // deliberately incomplete — it must never read as a
                            // clean "Scan complete".
                            let budget_exceeded = report.budget_exceeded;
                            let error_count = report.errors.len();
                            store.last_report = Some(report);
                            if let Some(current) = &store.last_report {
                                let _ = save_last_scan(current);
                            }
                            store.status_message = Some(if cancelled {
                                store.i18n().scan_cancelled().into()
                            } else if budget_exceeded {
                                store.i18n().scan_budget_exceeded().into()
                            } else if error_count > 0 {
                                store.i18n().scan_complete_with_errors(error_count)
                            } else {
                                store.i18n().scan_complete().into()
                            });
                            // A fresh scan resets the weekly checkup reminder.
                            store.scan_reminder_days = None;
                            restart = store.scan_restart_pending;
                            store.scan_restart_pending = false;
                            store.refresh_disk_usage_async(cx);
                            cx.notify();
                            if restart {
                                store.start_scan(cx);
                            }
                        })
                        .ok();
                        finished = true;
                    }
                    ScanPoll::Progress(progress) => {
                        weak.update(cx, |store, cx| {
                            store.scan_phase = progress.phase;
                            store.scan_items_found = progress.items_found;
                            store.scan_bytes_found = progress.bytes_found;
                            store.scan_current_path =
                                progress.current_path.map(|p| truncate_path_display(&p, 96));
                            store.notify_progress_only(cx);
                        })
                        .ok();
                    }
                    ScanPoll::Disconnected => {
                        weak.update(cx, |store, cx| {
                            store.scanning = false;
                            store.scan_cancel = None;
                            store.scan_phase.clear();
                            store.status_message = Some(store.i18n().scan_interrupted().into());
                            cx.notify();
                        })
                        .ok();
                        finished = true;
                    }
                    ScanPoll::Idle => {}
                }

                if finished {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            }
        })
        .detach();
    }

    /// Primary CTA: clean what is checked *in the current view*. Selections in
    /// other scopes stay intact and are surfaced as a separate action, so the
    /// button never deletes rows the user cannot see.
    pub fn run_cleanup(&mut self, cx: &mut Context<Self>) -> bool {
        let selected = self.visible_selected_items();
        self.start_cleanup(selected, cx)
    }

    /// Explicit opt-in for the previous behaviour: clean every checked item,
    /// including ones hidden by the active filter. Protected items are always
    /// excluded — `clv_core::Cleanup` refuses them anyway, so the confirmation
    /// dialog must not promise a count it cannot deliver.
    pub fn run_cleanup_all(&mut self, cx: &mut Context<Self>) -> bool {
        let selected: Vec<ScanItem> = self
            .selected_items()
            .into_iter()
            .filter(|item| item.risk != RiskLevel::Protected)
            .collect();
        self.start_cleanup(selected, cx)
    }

    /// Matching count / byte total for the "clean all selected" confirmation.
    pub fn cleanable_selected_summary(&self) -> (usize, u64) {
        let Some(report) = &self.last_report else {
            return (0, 0);
        };
        report
            .items
            .iter()
            .filter(|item| self.is_item_selected(&item.id))
            .filter(|item| item.risk != RiskLevel::Protected)
            .fold((0usize, 0u64), |(count, bytes), item| {
                (count + 1, bytes + item.size_bytes)
            })
    }

    /// Distinct rule descriptions covered by the cleanup about to start, in
    /// selection order. Used by the confirmation dialog to show impact notes.
    pub fn cleanup_impact_descriptions(&self, all: bool) -> Vec<clv_core::RuleDescription> {
        let items = if all {
            self.selected_items()
        } else {
            self.visible_selected_items()
        };
        let mut out = Vec::new();
        for item in items {
            if !out.contains(&item.description) {
                out.push(item.description);
            }
        }
        out
    }

    /// True when the latest cleanup left something behind only because this
    /// process is not elevated. Drives the post-failure guidance banner.
    pub fn last_cleanup_needs_elevation(&self) -> bool {
        !self.elevated
            && self
                .operation_history
                .records
                .last()
                .is_some_and(|record| record.elevation_required)
    }

    /// True when the current Clean-page selection contains items a normal
    /// token cannot remove. Shown before the user starts a doomed cleanup.
    pub fn visible_selection_needs_elevation(&self) -> bool {
        self.items_need_elevation(&self.visible_selected_items())
    }

    /// How many of `items` a normal token cannot remove. Zero when the
    /// process is already elevated.
    pub fn elevation_required_count(&self, items: &[ScanItem]) -> usize {
        if self.elevated {
            return 0;
        }
        items
            .iter()
            .filter(|item| item_needs_elevation(item))
            .count()
    }

    /// True when `items` contains at least one entry a normal token cannot
    /// remove. Also used by confirmation dialogs to warn before starting.
    pub fn items_need_elevation(&self, items: &[ScanItem]) -> bool {
        self.elevation_required_count(items) > 0
    }

    /// Relaunch through the UAC prompt from a worker thread. `runas` is modal
    /// and re-enters the caller's message loop, so it must never run inside a
    /// GPUI event handler (see `clv_platform::relaunch_elevated`).
    pub fn request_elevation(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(async { clv_platform::relaunch_elevated() })
                .await;
            weak.update(cx, |store, cx| {
                let i18n = store.i18n();
                store.status_message = Some(match result {
                    Ok(()) => i18n.installer_cache_elevation_started().to_string(),
                    Err(e) => i18n.installer_cache_elevation_failed(&e),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn start_cleanup(&mut self, selected: Vec<ScanItem>, cx: &mut Context<Self>) -> bool {
        if selected.is_empty() {
            self.status_message = Some(self.i18n().select_items_first().into());
            cx.notify();
            return false;
        }
        if self.cleaning {
            return false;
        }
        if self.purging_trash {
            // The purge holds its own view of the history; a cleanup starting
            // now would write a record the purge's save cannot see.
            self.status_message = Some(self.i18n().busy_please_wait().into());
            cx.notify();
            return false;
        }
        if self.scanning || self.app_scanning || self.app_uninstalling {
            self.status_message = Some(self.i18n().busy_please_wait().into());
            cx.notify();
            return false;
        }

        // Soft delete now uses the recovery area on each item's own volume, so
        // there is no cross-volume copy left to pre-check and no "skipped N
        // items" case. The executor refuses an item whose volume cannot host an
        // area, and the report names that volume.
        self.cleaning = true;
        self.cleanup_completed = 0;
        self.cleanup_total = selected.len();
        self.cleanup_freed_bytes = 0;
        self.cleanup_current_path = None;
        // Latch what this run actually uses. `settings` is a snapshot taken
        // below and may have been temporarily overridden by the caller (the
        // analysis page forces the recovery area), so reading the preference
        // again when the run finishes can describe the wrong outcome.
        self.cleanup_soft_delete_effective = self.settings.soft_delete;
        self.status_message = Some(self.i18n().cleanup_in_progress().into());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cleanup_cancel = Some(cancel.clone());
        cx.notify();
        self.notify_progress_only(cx);

        let settings = self.settings.clone();
        let job = spawn_cleanup(settings, selected, cancel);

        cx.spawn(async move |weak, cx| {
            let mut finished = false;
            while !finished {
                match poll_cleanup(&job.rx) {
                    CleanupPoll::Progress(progress) => {
                        weak.update(cx, |store, cx| {
                            store.cleanup_completed = progress.completed;
                            store.cleanup_total = progress.total;
                            store.cleanup_freed_bytes = progress.freed_bytes;
                            store.cleanup_current_path =
                                Some(truncate_path_display(&progress.current_path, 96));
                            store.notify_progress_only(cx);
                        })
                        .ok();
                    }
                    CleanupPoll::Done(result, removed_paths, disk_free_delta) => {
                        weak.update(cx, |store, cx| {
                            store.cleaning = false;
                            store.cleanup_cancel = None;
                            store.cleanup_completed = 0;
                            store.cleanup_total = 0;
                            store.cleanup_freed_bytes = 0;
                            store.cleanup_current_path = None;
                            {
                                let summary = store.i18n().cleanup_summary(
                                    &result,
                                    store.cleanup_soft_delete_effective,
                                    disk_free_delta,
                                );
                                store.status_message = Some(summary);
                                store.pending_cleanup_outcome = cleanup_outcome(&result);
                                store.pending_cleanup_notification =
                                    Some(store.i18n().cleanup_complete_notification(
                                        &result,
                                        store.cleanup_soft_delete_effective,
                                        disk_free_delta,
                                    ));

                                // The worker thread persisted the history record
                                // before emitting Done. Reload it instead of
                                // appending again, so a closed window can never
                                // cost the user their undo information.
                                store.operation_history = OperationHistory::load();
                                store.report_history_recovery(cx);
                                store.refresh_pending_trash(cx);

                                if let Some(current) = &mut store.last_report {
                                    let removed: HashSet<&PathBuf> = removed_paths.iter().collect();
                                    current.items.retain(|i| !removed.contains(&i.path));
                                    current.large_files.retain(|f| !removed.contains(&f.path));
                                    let roots: Vec<PathBuf> = current
                                        .agent_projects
                                        .iter()
                                        .map(|p| p.path.clone())
                                        .collect();
                                    current.agent_projects =
                                        detect_agent_projects(&current.items, &roots);
                                    store
                                        .selected_item_ids
                                        .retain(|id| current.items.iter().any(|i| &i.id == id));
                                    let _ = save_last_scan(current);
                                }

                                // Mirror the retention onto the apps view report:
                                // drop cleaned residue / links, then reconcile the
                                // installed list with the filesystem. A removed
                                // bundle demotes its entry to residue-only, so a
                                // deleted app never keeps showing up as installed.
                                if let Some(app_report) = &mut store.app_report {
                                    let removed: HashSet<_> = removed_paths.iter().collect();
                                    app_report
                                        .stray_executables
                                        .retain(|i| !removed.contains(&i.path));
                                    for app in &mut app_report.apps {
                                        app.related_items
                                            .retain(|r| !removed.contains(&r.item.path));
                                    }
                                    app_report.normalize_install_state();
                                    let live_ids: HashSet<String> = app_report
                                        .apps
                                        .iter()
                                        .flat_map(|a| {
                                            a.related_items.iter().map(|r| r.item.id.clone())
                                        })
                                        .chain(
                                            app_report
                                                .stray_executables
                                                .iter()
                                                .map(|i| i.id.clone()),
                                        )
                                        .collect();
                                    store
                                        .app_selected_item_ids
                                        .retain(|id| live_ids.contains(id));
                                    if store.selected_app_id.as_ref().is_some_and(|id| {
                                        !app_report.apps.iter().any(|a| &a.id == id)
                                    }) {
                                        store.selected_app_id =
                                            app_report.apps.first().map(|a| a.id.clone());
                                    }
                                    let _ = save_last_app_scan(app_report);
                                }

                                // Publish what really left the disk and bump the
                                // completion counter so the space-analysis view can
                                // prune the same paths from its measured tree.
                                store.last_cleanup_removed_paths = removed_paths;
                                store.cleanup_finished_seq =
                                    store.cleanup_finished_seq.wrapping_add(1);
                                store.refresh_disk_usage_async(cx);
                                cx.notify();
                            }
                        })
                        .ok();

                        finished = true;
                    }
                    CleanupPoll::Disconnected => {
                        weak.update(cx, |store, cx| {
                            store.cleaning = false;
                            store.cleanup_cancel = None;
                            store.cleanup_completed = 0;
                            store.cleanup_total = 0;
                            store.cleanup_freed_bytes = 0;
                            store.cleanup_current_path = None;
                            store.status_message = Some(store.i18n().cleanup_interrupted().into());
                            cx.notify();
                        })
                        .ok();
                        finished = true;
                    }
                    CleanupPoll::Idle => {
                        cx.background_executor()
                            .timer(Duration::from_millis(80))
                            .await;
                    }
                }
            }
        })
        .detach();

        true
    }

    pub fn restore_trashed_entry(&mut self, entry: TrashedEntry, cx: &mut Context<Self>) {
        if self.busy_with_cleanup(cx) {
            return;
        }
        if entry.kind == TrashedEntryKind::File
            && !trashed_volume_present(&entry, clv_platform::trash_volumes().as_ref())
        {
            // The entry is not lost; its volume is unplugged. Say that instead
            // of surfacing the generic "trash item is gone".
            let label = clv_core::trashed_entry_volume_label(&entry);
            self.status_message = Some(self.i18n().restore_volume_unavailable(&label));
            cx.notify();
            return;
        }
        cx.spawn(async move |weak, cx| {
            let restore_result = cx
                .background_spawn({
                    let entry = entry.clone();
                    async move {
                        if entry.kind == TrashedEntryKind::RegistryKey {
                            clv_platform::restore_registry_backup(&entry)
                        } else {
                            restore_trashed(&entry, clv_platform::trash_volumes().as_ref())
                        }
                    }
                })
                .await;
            weak.update(cx, |store, cx| {
                match restore_result {
                    Ok(()) => {
                        store.update_history(|history| history.remove_trashed(&entry.trash_path));
                        store.refresh_pending_trash(cx);
                        // A restored tree takes space again; the dashboard
                        // figure would otherwise stay stale until the next scan.
                        store.refresh_disk_usage_async(cx);
                        store.status_message = Some(store.i18n().restore_ok(&entry.name));
                    }
                    Err(e) => {
                        store.status_message = Some(store.i18n().restore_failed(&e.to_string()));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Delete only these items. Does not merge with Cleanup page selection.
    pub fn cleanup_paths(&mut self, items: Vec<ScanItem>, cx: &mut Context<Self>) -> bool {
        self.start_cleanup(items, cx)
    }

    /// Deletion of folders the user picked in the analysis page.
    ///
    /// Always recoverable, even when the global preference says permanent: the
    /// analysis page shows every folder under the home directory, so a
    /// mis-click is one row away, and these are not rule matches the app
    /// vouched for. Only the cloned settings snapshot changes — the user's
    /// stored preference is untouched, so cleanup from the Clean page keeps
    /// behaving the way it was configured.
    pub fn cleanup_paths_recoverable(
        &mut self,
        items: Vec<ScanItem>,
        cx: &mut Context<Self>,
    ) -> bool {
        let configured = self.settings.soft_delete;
        self.settings.soft_delete = true;
        let started = self.start_cleanup(items, cx);
        self.settings.soft_delete = configured;
        started
    }

    /// Publish the result of a privacy run: reload the audit trail the worker
    /// wrote, refresh the toast pair, and leave one status line. Privacy does
    /// not touch the scan report (traces are not scan items), so nothing else
    /// needs to change here.
    pub fn note_privacy_run(&mut self, report: &PrivacyReport, cx: &mut Context<Self>) {
        let i18n = self.i18n();
        self.status_message = Some(i18n.privacy_result_message(report));
        self.pending_privacy_outcome = privacy_outcome(report);
        self.pending_privacy_notification = Some(i18n.privacy_result_message(report));
        self.operation_history = OperationHistory::load();
        cx.notify();
    }

    /// Ask before a privacy delete starts. Both workers rewrite the whole
    /// history file from their own thread, so an overlapping run would drop
    /// one of the two records — and the privacy record is the only proof an
    /// irreversible delete happened.
    pub fn privacy_busy_with_cleanup(&mut self, cx: &mut Context<Self>) -> bool {
        self.busy_with_cleanup(cx)
    }

    /// Residue the one-click uninstall flow auto-checks and cleans: every
    /// visible, non-protected related item of `app`. Fuzzy matches stay out
    /// unless expert mode is on (they are hidden in the normal UI). Bundles are
    /// deliberately excluded — the official uninstaller owns those.
    pub fn uninstall_cleanup_items(&self, app: &AppEntry) -> Vec<ScanItem> {
        app.related_items
            .iter()
            .filter(|related| related.item.risk != RiskLevel::Protected)
            .filter(|related| self.settings.expert_mode || related.quality != MatchQuality::Fuzzy)
            .map(|related| related.item.clone())
            .collect()
    }

    fn uninstall_busy(&mut self, cx: &mut Context<Self>) -> bool {
        if !(self.app_uninstalling || self.cleaning || self.app_scanning || self.scanning) {
            return false;
        }
        self.status_message = Some(self.i18n().busy_please_wait().into());
        cx.notify();
        true
    }

    /// Windows uninstall orchestration (Revo-style three stages): run the
    /// official uninstaller, wait for it to exit, then rescan residue so the
    /// user can clean what the uninstaller left behind. The button is only
    /// rendered when `uninstall_string` is present.
    pub fn run_app_uninstaller(&mut self, app: AppEntry, cx: &mut Context<Self>) {
        let Some(command) = app.uninstall_string.clone() else {
            return;
        };
        if self.uninstall_busy(cx) {
            return;
        }
        self.app_uninstalling = true;
        self.status_message = Some(self.i18n().app_uninstaller_running(&app.name));
        cx.notify();
        let name = app.name.clone();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(async move { clv_platform::run_uninstaller(&command) })
                .await;
            weak.update(cx, |store, cx| {
                store.app_uninstalling = false;
                // Uninstalling an app is a change to the user's disk, so it
                // belongs in the same audit list as a cleanup. The exit code is
                // kept: an MSI returning 3010 did remove the app, and the
                // History row must not read like a failure.
                let record = match &result {
                    Ok(code) => OperationRecord::uninstall(&name, Ok(*code)),
                    Err(error) => {
                        OperationRecord::uninstall(&name, Err(error.to_string().as_str()))
                    }
                };
                match result {
                    Ok(code) => {
                        store.status_message = Some(store.i18n().app_uninstaller_finished(code));
                        // Stage 3: rescan residue after the uninstaller exits.
                        store.start_app_scan(cx);
                    }
                    Err(error) => {
                        store.status_message =
                            Some(store.i18n().app_uninstaller_failed(&error.to_string()));
                    }
                }
                store.record_operation(record, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// One-click uninstall: run the official uninstaller, then — only when it
    /// reports success — auto-check every associated residue item and move it
    /// to the recycle area. A failed/cancelled uninstaller leaves the residue
    /// alone (but still auto-checked, ready for a manual fallback).
    pub fn uninstall_and_clean_app(
        &mut self,
        app: AppEntry,
        residue: Vec<ScanItem>,
        cx: &mut Context<Self>,
    ) {
        let Some(command) = app.uninstall_string.clone() else {
            return;
        };
        if self.uninstall_busy(cx) {
            return;
        }
        // Auto-check the associated residue so the UI shows exactly what the
        // one-click flow will clean.
        for item in &residue {
            self.set_app_item_selected(&item.id, true);
        }
        let name = app.name.clone();
        self.app_uninstalling = true;
        self.status_message = Some(self.i18n().app_uninstaller_running(&name));
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(async move { clv_platform::run_uninstaller(&command) })
                .await;
            weak.update(cx, |store, cx| {
                store.app_uninstalling = false;
                let record = match &result {
                    Ok(code) => OperationRecord::uninstall(&name, Ok(*code)),
                    Err(error) => {
                        OperationRecord::uninstall(&name, Err(error.to_string().as_str()))
                    }
                };
                match result {
                    Ok(code) if uninstaller_succeeded(code) => {
                        if residue.is_empty() {
                            store.status_message =
                                Some(store.i18n().app_uninstaller_finished(code));
                            store.start_app_scan(cx);
                        } else {
                            // Same safe cleanup pipeline as the manual CTA; its
                            // completion handler reconciles the apps report and
                            // demotes a removed bundle to residue-only.
                            store.start_cleanup(residue, cx);
                        }
                    }
                    Ok(code) => {
                        store.status_message =
                            Some(store.i18n().app_uninstaller_cleanup_skipped(code));
                    }
                    Err(error) => {
                        store.status_message =
                            Some(store.i18n().app_uninstaller_failed(&error.to_string()));
                    }
                }
                store.record_operation(record, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn finish_onboarding(
        &mut self,
        expert: bool,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.settings.expert_mode = expert;
        if !paths.is_empty() {
            self.settings.scan_paths = paths;
        }
        self.settings.onboarding_done = true;
        let _ = save_settings(&self.settings);
        self.set_page(AppPage::Dashboard, cx);
    }
}

fn item_matches_query(item: &ScanItem, query: &str) -> bool {
    item.name.to_lowercase().contains(query)
        || item.path.to_string_lossy().to_lowercase().contains(query)
        || rule_description_matches_query(item.description, query)
}

/// Index into `cleanup_scope_counts()` for a scan item's bucket.
fn scope_count_index(bucket: CleanupBucket) -> Option<usize> {
    match bucket {
        CleanupBucket::ProjectBuildCache => Some(1),
        CleanupBucket::SharedToolCache => Some(2),
        CleanupBucket::DevEnvironment => Some(3),
        CleanupBucket::AiGenerated => Some(4),
        CleanupBucket::SystemCache => Some(5),
        CleanupBucket::OrphanResidue => Some(6),
        CleanupBucket::InstallerCache => Some(7),
        // App-residue entries live in the apps view's own report.
        CleanupBucket::AppResidue => None,
        // Analysis deletions come from the analysis view, never from a scan
        // report, so they have no Clean-page scope column.
        CleanupBucket::Analysis => None,
    }
}

/// Single pass over a scan report for everything the Clean page displays.
///
/// Split out of [`AppStore`] so the per-view totals (`view_count` / `view_bytes`)
/// can be unit-tested without a live window: it depends only on the report, the
/// filter state and the selection, never on UI handles.
fn compute_view_stats(
    items: &[ScanItem],
    search_query: &str,
    scope_bucket: Option<CleanupBucket>,
    safe_only: bool,
    expert_mode: bool,
    selected: &HashSet<String>,
) -> CleanupViewStats {
    let query = search_query.trim().to_lowercase();

    let mut scope_counts = [0usize; 8];
    let mut protected_hidden_count = 0usize;
    let mut safety_hidden_count = 0usize;
    let mut safety_hidden_bytes = 0u64;
    let mut caution_visible_count = 0usize;
    let mut caution_visible_bytes = 0u64;
    let mut indices = Vec::new();

    for (index, item) in items.iter().enumerate() {
        // Expert-mode visibility: what the list would show before the safety
        // toggle and search query are applied.
        if item.risk == RiskLevel::Protected && !expert_mode {
            protected_hidden_count += 1;
            continue;
        }
        if item.risk == RiskLevel::Caution {
            if safe_only {
                safety_hidden_count += 1;
                safety_hidden_bytes += item.size_bytes;
            } else {
                caution_visible_count += 1;
                caution_visible_bytes += item.size_bytes;
            }
        }
        // Sidebar counts follow the safety toggle and Expert Mode so the
        // "All items" number matches the visible list. They deliberately ignore
        // the search query (typing must not make counts jitter) and the active
        // scope (each row counts its own bucket).
        if safe_only && item.risk != RiskLevel::Safe {
            continue;
        }
        let bucket = item_cleanup_bucket(item);
        scope_counts[0] += 1;
        if let Some(slot) = scope_count_index(bucket) {
            scope_counts[slot] += 1;
        }
        // The shared visibility rule, inlined so this stays a free function.
        if !(query.is_empty() || item_matches_query(item, &query)) {
            continue;
        }
        if scope_bucket.is_none_or(|wanted| bucket == wanted) {
            indices.push(index);
        }
    }

    // Largest first: reclaiming space is the reason people open this page.
    // Path is a stable tiebreaker so rerenders never shuffle equal sizes.
    indices.sort_by(|&a, &b| {
        let left = &items[a];
        let right = &items[b];
        right
            .size_bytes
            .cmp(&left.size_bytes)
            .then_with(|| left.path.cmp(&right.path))
    });

    // Only count selected items the executor would actually accept. Protected
    // paths are excluded regardless of expert mode: the scan marks them as
    // never-deletable, so counting them would overstate the dialog's promise.
    let total_selected = items
        .iter()
        .filter(|item| selected.contains(&item.id) && item.risk != RiskLevel::Protected)
        .count();
    let mut selected_count = 0usize;
    let mut selected_bytes = 0u64;
    let mut view_count = 0usize;
    let mut view_bytes = 0u64;
    for &index in &indices {
        let item = &items[index];
        // Protected rows are never cleanable, even when Expert Mode makes them
        // visible; the current-view total must match what the CTA can actually
        // delete, so they are excluded from both N and X.
        if item.risk == RiskLevel::Protected {
            continue;
        }
        view_count += 1;
        view_bytes += item.size_bytes;
        if selected.contains(&item.id) {
            selected_count += 1;
            selected_bytes += item.size_bytes;
        }
    }

    CleanupViewStats {
        indices,
        scope_counts,
        selected_count,
        selected_bytes,
        view_count,
        view_bytes,
        hidden_selected_count: total_selected.saturating_sub(selected_count),
        protected_hidden_count,
        safety_hidden_count,
        safety_hidden_bytes,
        caution_visible_count,
        caution_visible_bytes,
    }
}

fn truncate_path_display(path: &Path, max_chars: usize) -> String {
    ui::truncate_middle(&path.display().to_string(), max_chars)
}

fn default_disk_usage() -> (u64, u64) {
    (0, 0)
}

fn disk_usage() -> (u64, u64) {
    primary_disk_usage().unwrap_or_else(default_disk_usage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clv_core::{CleanupCategory, RuleDescription, TechStack};

    fn scan_item(id: &str, size_bytes: u64, risk: RiskLevel) -> ScanItem {
        ScanItem {
            id: id.to_string(),
            path: PathBuf::from(format!("C:/fake/{id}")),
            name: id.to_string(),
            size_bytes,
            stack: TechStack::Other,
            risk,
            category: CleanupCategory::SystemAppCache,
            description: RuleDescription::R001,
            project_root: None,
            last_modified: None,
        }
    }

    /// Regression: with expert mode on and the safety toggle off the view
    /// lists all 16 items, but "select all" may only add the 15 non-Protected
    /// ones. Selecting `.rustup\toolchains` here would be a real data loss.
    #[test]
    fn bulk_selection_skips_protected_toolchains() {
        let mut items: Vec<ScanItem> = (0..3)
            .map(|i| scan_item(&format!("safe-{i}"), 900_000_000, RiskLevel::Safe))
            .chain(
                (0..12)
                    .map(|i| scan_item(&format!("caution-{i}"), 3_450_000_000, RiskLevel::Caution)),
            )
            .collect();
        items.push(scan_item(
            "C:/Users/u/.rustup/toolchains",
            1_366_000_000,
            RiskLevel::Protected,
        ));
        assert_eq!(items.len(), 16);

        let ids = bulk_selectable_ids(items.iter());
        let selected: Vec<&ScanItem> = items.iter().filter(|item| ids.contains(&item.id)).collect();

        assert_eq!(selected.len(), 15);
        assert!(!ids.iter().any(|id| id.contains("toolchains")));
        assert_eq!(
            selected.iter().map(|item| item.size_bytes).sum::<u64>(),
            44_100_000_000
        );
    }

    /// The pre-clean guidance may only promise an elevated retry for items an
    /// elevated token can actually help with: machine-wide `HKLM` residue and
    /// the Windows Installer cache. `HKCU` and ordinary caches are removable
    /// either way, so warning about them would train users to ignore the hint.
    #[test]
    fn elevation_classification_covers_hklm_and_installer_cache_only() {
        let mut hklm = scan_item("hklm", 0, RiskLevel::Protected);
        hklm.path = PathBuf::from(r"HKLM\SOFTWARE\DemoApp");
        hklm.category = CleanupCategory::RegistryLeftover;

        let mut hkcu = scan_item("hkcu", 0, RiskLevel::Caution);
        hkcu.path = PathBuf::from(r"HKCU\Software\DemoApp");
        hkcu.category = CleanupCategory::RegistryLeftover;

        let mut installer = scan_item("installer", 2048, RiskLevel::Caution);
        installer.category = CleanupCategory::InstallerCache;

        let plain_cache = scan_item("cache", 2048, RiskLevel::Safe);

        assert!(item_needs_elevation(&hklm));
        assert!(!item_needs_elevation(&hkcu));
        assert!(item_needs_elevation(&installer));
        assert!(!item_needs_elevation(&plain_cache));
    }

    /// The "current filter N · X" line must track the safety toggle, while the
    /// "selected N · X" line (driven by `selected_count` / `selected_bytes`)
    /// stays put: hiding a caution row shrinks what the view *offers* without
    /// touching what the user already ticked.
    #[test]
    fn current_view_totals_track_safety_toggle_but_selection_does_not() {
        let items = vec![
            scan_item("safe-0", 100, RiskLevel::Safe),
            scan_item("safe-1", 100, RiskLevel::Safe),
            scan_item("caution-0", 100, RiskLevel::Caution),
        ];
        // Default selection is the two safe items only.
        let selected: HashSet<String> = ["safe-0", "safe-1"]
            .iter()
            .map(|id| id.to_string())
            .collect();

        // Safety toggle off: all three are offered, two are selected.
        let off = compute_view_stats(&items, "", None, false, false, &selected);
        assert_eq!((off.view_count, off.view_bytes), (3, 300));
        assert_eq!((off.selected_count, off.selected_bytes), (2, 200));

        // Safety toggle on: the caution row drops out of the view; the
        // selection is unchanged.
        let on = compute_view_stats(&items, "", None, true, false, &selected);
        assert_eq!((on.view_count, on.view_bytes), (2, 200));
        assert_eq!((on.selected_count, on.selected_bytes), (2, 200));
    }

    /// Even when Expert Mode makes a Protected row visible, it is never
    /// cleanable, so it must not inflate the current-view totals.
    #[test]
    fn protected_rows_never_count_toward_view_totals() {
        let items = vec![
            scan_item("safe-0", 100, RiskLevel::Safe),
            scan_item("toolchains", 500, RiskLevel::Protected),
        ];
        let selected = HashSet::new();

        // Expert Mode on: the Protected row is in `indices` but not in N or X.
        let stats = compute_view_stats(&items, "", None, false, true, &selected);
        assert_eq!((stats.view_count, stats.view_bytes), (1, 100));
        assert!(stats.indices.len() >= 1);

        // Expert Mode off: the Protected row is hidden entirely.
        let stats = compute_view_stats(&items, "", None, false, false, &selected);
        assert_eq!((stats.view_count, stats.view_bytes), (1, 100));
        assert_eq!(stats.protected_hidden_count, 1);
    }

    /// Persisted sessions store an index, not a page name. The retired System
    /// page used index 12; an old snapshot must land on the dashboard rather
    /// than shifting another page into that slot.
    #[test]
    fn retired_page_indexes_fall_back_to_the_dashboard() {
        assert_eq!(AppPage::from_index(10), AppPage::Dashboard);
        assert_eq!(AppPage::from_index(12), AppPage::Dashboard);
        for page in [
            AppPage::Dashboard,
            AppPage::Cleanup,
            AppPage::Agent,
            AppPage::Startup,
            AppPage::Process,
            AppPage::LargeFiles,
            AppPage::Apps,
            AppPage::Settings,
            AppPage::Analysis,
            AppPage::Privacy,
        ] {
            assert_eq!(AppPage::from_index(page.index()), page, "{page:?}");
        }
    }
}

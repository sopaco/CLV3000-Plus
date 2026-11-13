use crate::i18n::I18n;
use crate::prelude::*;
use crate::services::apps::{AppScanPoll, poll_app_scan, spawn_app_scan};
use crate::services::{
    cleanup::{CleanupPoll, poll_cleanup, spawn_cleanup},
    scan::{ScanPoll, poll_scan, spawn_scan},
};
use chrono::Utc;
use clv_core::{
    AppEntry, AppScanReport, AppSettings, CleanupBucket, CleanupHistory, CleanupHistoryRecord,
    FailedCleanupItem, Language, RiskLevel, ScanItem, ScanReport, TrashedEntry, TrashedEntryKind,
    cross_volume_bytes, default_selected_item_ids, detect_agent_projects, format_bytes,
    item_cleanup_bucket, load_last_app_scan, load_last_scan, purge_all_trash, purge_old_trash,
    resolve_language, restore_trashed, rule_description_matches_query, save_last_app_scan,
    save_last_scan, save_settings, scan_phase_preparing, scan_reminder_days, trash_dir,
    trash_usage,
};
use clv_platform::{MountTable, pick_folders, primary_disk_usage};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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
}

impl AppPage {
    pub fn title(self, i18n: &I18n) -> &'static str {
        i18n.page_title(self)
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
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupFilter {
    All,
    SafeOnly,
    ProjectBuildCache,
    SharedToolCache,
    DevEnvironment,
    AiGenerated,
    /// Conservative orphan residue from `clv_core::orphans`.
    OrphanResidue,
    /// App caches, browser caches and expensive-to-rebuild caches.
    SystemCache,
}

pub struct AppStore {
    pub settings: AppSettings,
    pub page: AppPage,
    pub last_report: Option<ScanReport>,
    pub selected_item_ids: HashSet<String>,
    pub scanning: bool,
    pub cleaning: bool,
    pub scan_phase: String,
    pub scan_items_found: usize,
    pub scan_bytes_found: u64,
    pub scan_current_path: Option<String>,
    pub cleanup_completed: usize,
    pub cleanup_total: usize,
    pub cleanup_freed_bytes: u64,
    pub cleanup_current_path: Option<String>,
    pub status_message: Option<String>,
    pub cleanup_filter: CleanupFilter,
    pub search_query: String,
    pub disk_total: u64,
    pub disk_used: u64,
    pub startup_count: usize,
    pub process_refresh_trigger: u64,
    pub cleanup_history: CleanupHistory,
    pub pending_cleanup_notification: Option<String>,
    /// Bytes sitting in the recycle area: cleaned but not yet returned to the OS.
    pub pending_trash_bytes: u64,
    pub pending_trash_count: usize,
    pub purging_trash: bool,
    /// Days since the last scan when the weekly checkup reminder should show.
    pub scan_reminder_days: Option<i64>,
    // ── App uninstaller (apps view) state ─────────────────────────────────
    /// On-demand app scan report; separate from `last_report` so dashboard
    /// figures never absorb app-residue bytes.
    pub app_report: Option<AppScanReport>,
    pub app_scanning: bool,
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
}

impl AppStore {
    pub fn i18n(&self) -> I18n {
        I18n::from_settings(&self.settings)
    }

    pub fn language(&self) -> Language {
        resolve_language(self.settings.language)
    }

    pub fn new(settings: AppSettings, cx: &mut Context<Self>) -> Self {
        let last_report = load_last_scan();
        let selected_item_ids = last_report
            .as_ref()
            .map(|r| default_selected_item_ids(&r.items))
            .unwrap_or_default();
        let cleanup_history = CleanupHistory::load();
        let scan_reminder = if settings.auto_scan_weekly {
            scan_reminder_days(
                last_report.as_ref().and_then(|report| report.scanned_at),
                Utc::now(),
            )
        } else {
            None
        };
        let trash_days = settings.soft_delete_days;
        // A cached app report may predate a cleanup (or a manual delete in
        // Finder): demote entries whose bundle is gone before the first
        // render, so rows never claim a deleted app is still installed.
        let app_report = load_last_app_scan().map(|mut report| {
            report.normalize_install_state();
            report
        });

        let mut store = Self {
            settings,
            page: AppPage::Dashboard,
            last_report,
            selected_item_ids,
            scanning: false,
            cleaning: false,
            scan_phase: String::new(),
            scan_items_found: 0,
            scan_bytes_found: 0,
            scan_current_path: None,
            cleanup_completed: 0,
            cleanup_total: 0,
            cleanup_freed_bytes: 0,
            cleanup_current_path: None,
            status_message: None,
            cleanup_filter: CleanupFilter::All,
            search_query: String::new(),
            disk_total: 0,
            disk_used: 0,
            startup_count: 0,
            process_refresh_trigger: 0,
            cleanup_history,
            pending_cleanup_notification: None,
            pending_trash_bytes: 0,
            pending_trash_count: 0,
            purging_trash: false,
            scan_reminder_days: scan_reminder,
            app_report,
            app_scanning: false,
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
        };
        store.purge_expired_trash(trash_days, cx);
        // Persist the reconciliation so the cached report stops claiming that
        // a vanished bundle is installed even if the app is closed right away.
        if let Some(report) = &store.app_report {
            let _ = save_last_app_scan(report);
        }
        store.refresh_disk_usage_async(cx);
        store
    }

    /// Age-based purge of the recycle area, run once at startup. Keeps the
    /// dashboard's "pending release" figure honest by re-reading the history
    /// afterwards.
    fn purge_expired_trash(&mut self, days: u32, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let _ = cx
                .background_spawn(async move { purge_old_trash(days) })
                .await;
            weak.update(cx, |store, cx| {
                store.cleanup_history.prune_missing_trash();
                let _ = store.cleanup_history.save();
                store.refresh_pending_trash(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn refresh_pending_trash(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let (bytes, count) = cx.background_spawn(async { trash_usage() }).await;
            weak.update(cx, |store, cx| {
                store.pending_trash_bytes = bytes;
                store.pending_trash_count = count;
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
        self.purging_trash = true;
        self.status_message = Some(self.i18n().purge_in_progress().into());
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let result = cx.background_spawn(async move { purge_all_trash() }).await;
            weak.update(cx, |store, cx| {
                store.purging_trash = false;
                let i18n = store.i18n();
                match result {
                    Ok((freed, removed, remaining)) => {
                        store.cleanup_history.prune_missing_trash();
                        let _ = store.cleanup_history.save();
                        store.refresh_pending_trash(cx);
                        let size = format_bytes(freed);
                        store.status_message = Some(i18n.purge_done(&size, removed));
                        store.pending_cleanup_notification =
                            Some(i18n.purge_done_notification(&size, remaining));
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
        trash_dir()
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

    /// All / Safe / Project / Shared / DevEnv / Ai / Orphan / SystemCache
    /// counts (ignores search).
    pub fn cleanup_filter_counts(&self) -> [usize; 8] {
        let Some(report) = &self.last_report else {
            return [0; 8];
        };
        let expert = self.settings.expert_mode;
        let mut counts = [0usize; 8];
        for item in &report.items {
            if !expert && item.risk == RiskLevel::Protected {
                continue;
            }
            counts[0] += 1;
            if item.risk == RiskLevel::Safe {
                counts[1] += 1;
            }
            match item_cleanup_bucket(item) {
                CleanupBucket::ProjectBuildCache => counts[2] += 1,
                CleanupBucket::SharedToolCache => counts[3] += 1,
                CleanupBucket::DevEnvironment => counts[4] += 1,
                CleanupBucket::AiGenerated => counts[5] += 1,
                CleanupBucket::OrphanResidue => counts[6] += 1,
                CleanupBucket::SystemCache => counts[7] += 1,
                // App-residue items live in the apps view's own report and
                // never appear in `last_report.items`.
                CleanupBucket::AppResidue => {}
            }
        }
        counts
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let Some(report) = &self.last_report else {
            return Vec::new();
        };
        let expert = self.settings.expert_mode;
        let q = self.search_query.to_lowercase();

        report
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if !expert && item.risk == RiskLevel::Protected {
                    return false;
                }
                let bucket_ok = match self.cleanup_filter {
                    CleanupFilter::All => true,
                    CleanupFilter::SafeOnly => item.risk == RiskLevel::Safe,
                    CleanupFilter::ProjectBuildCache => {
                        item_cleanup_bucket(item) == CleanupBucket::ProjectBuildCache
                    }
                    CleanupFilter::SharedToolCache => {
                        item_cleanup_bucket(item) == CleanupBucket::SharedToolCache
                    }
                    CleanupFilter::DevEnvironment => {
                        item_cleanup_bucket(item) == CleanupBucket::DevEnvironment
                    }
                    CleanupFilter::AiGenerated => {
                        item_cleanup_bucket(item) == CleanupBucket::AiGenerated
                    }
                    CleanupFilter::OrphanResidue => {
                        item_cleanup_bucket(item) == CleanupBucket::OrphanResidue
                    }
                    CleanupFilter::SystemCache => {
                        item_cleanup_bucket(item) == CleanupBucket::SystemCache
                    }
                };
                if !bucket_ok {
                    return false;
                }
                if q.is_empty() {
                    true
                } else {
                    item.name.to_lowercase().contains(&q)
                        || item.path.to_string_lossy().to_lowercase().contains(&q)
                        || rule_description_matches_query(item.description, &q)
                }
            })
            .map(|(i, _)| i)
            .collect()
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
            .filter(|i| self.is_item_selected(&i.id))
            .count()
    }

    pub fn selected_bytes(&self) -> u64 {
        let Some(report) = &self.last_report else {
            return 0;
        };
        report
            .items
            .iter()
            .filter(|i| self.is_item_selected(&i.id))
            .map(|i| i.size_bytes)
            .sum()
    }

    pub fn set_item_selected(&mut self, id: &str, selected: bool) {
        if selected {
            self.selected_item_ids.insert(id.to_string());
        } else {
            self.selected_item_ids.remove(id);
        }
    }

    pub fn toggle_item(&mut self, id: &str) {
        if self.selected_item_ids.contains(id) {
            self.selected_item_ids.remove(id);
        } else {
            self.selected_item_ids.insert(id.to_string());
        }
    }

    pub fn select_all_filtered(&mut self, selected: bool) {
        let ids: Vec<String> = {
            let Some(report) = &self.last_report else {
                return;
            };
            self.filtered_indices()
                .into_iter()
                .filter_map(|i| report.items.get(i).map(|item| item.id.clone()))
                .collect()
        };
        if selected {
            self.selected_item_ids.extend(ids);
        } else {
            for id in ids {
                self.selected_item_ids.remove(&id);
            }
        }
    }

    pub fn select_project_items(&mut self, project_path: &Path) {
        if let Some(report) = &self.last_report {
            for item in &report.items {
                if item.project_root.as_deref() == Some(project_path) {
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
                            if let Some(current) = &store.app_report {
                                if store
                                    .selected_app_id
                                    .as_ref()
                                    .is_none_or(|id| !current.apps.iter().any(|a| &a.id == id))
                                {
                                    store.selected_app_id =
                                        current.apps.first().map(|a| a.id.clone());
                                }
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

    pub fn app_selected_count(&self) -> usize {
        self.all_app_selected_items().len()
    }

    pub fn start_scan(&mut self, cx: &mut Context<Self>) {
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
                            store.last_report = Some(report);
                            if let Some(current) = &store.last_report {
                                let _ = save_last_scan(current);
                            }
                            store.status_message = Some(if cancelled {
                                store.i18n().scan_cancelled().into()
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

    pub fn run_cleanup(&mut self, cx: &mut Context<Self>) -> bool {
        let selected = self.selected_items();
        self.start_cleanup(selected, cx)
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

        // Soft delete moves entries into the recycle area. Entries on another
        // volume are copied there first, so a cleanup can fill the system drive
        // before anything is removed. Refuse up front instead of failing
        // halfway through with a half-cleaned tree.
        if self.settings.soft_delete {
            if let Some(trash) = trash_dir() {
                let mounts = MountTable::detect();
                let cross = cross_volume_bytes(&selected, &trash, |path| mounts.key(path));
                if cross > 0 {
                    let free = mounts.free_bytes(&trash).unwrap_or(0);
                    if cross > free {
                        self.status_message = Some(
                            self.i18n()
                                .cross_volume_blocked(&format_bytes(cross), &format_bytes(free)),
                        );
                        cx.notify();
                        return false;
                    }
                }
            }
        }

        self.cleaning = true;
        self.cleanup_completed = 0;
        self.cleanup_total = selected.len();
        self.cleanup_freed_bytes = 0;
        self.cleanup_current_path = None;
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
                    CleanupPoll::Done(result, removed_paths) => {
                        weak.update(cx, |store, cx| {
                            store.cleaning = false;
                            store.cleanup_cancel = None;
                            store.cleanup_completed = 0;
                            store.cleanup_total = 0;
                            store.cleanup_freed_bytes = 0;
                            store.cleanup_current_path = None;
                            store.status_message = Some(
                                store
                                    .i18n()
                                    .cleanup_summary(&result, store.settings.soft_delete),
                            );
                            store.pending_cleanup_notification =
                                Some(store.i18n().cleanup_complete_notification(
                                    &result,
                                    store.settings.soft_delete,
                                ));

                            let record = CleanupHistoryRecord {
                                timestamp: Utc::now(),
                                freed_bytes: result.freed_bytes,
                                success_count: result.success_count,
                                failed_count: result.failed.len(),
                                trashed: result.trashed_entries.clone(),
                                failed: result
                                    .failed
                                    .iter()
                                    .map(|(path, reason)| FailedCleanupItem {
                                        path: path.clone(),
                                        reason: reason.clone(),
                                    })
                                    .collect(),
                                protected_count: result.protected.len(),
                            };
                            store.cleanup_history.append(record);
                            let _ = store.cleanup_history.save();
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
                                    .flat_map(|a| a.related_items.iter().map(|r| r.item.id.clone()))
                                    .chain(
                                        app_report.stray_executables.iter().map(|i| i.id.clone()),
                                    )
                                    .collect();
                                store
                                    .app_selected_item_ids
                                    .retain(|id| live_ids.contains(id));
                                if store
                                    .selected_app_id
                                    .as_ref()
                                    .is_some_and(|id| !app_report.apps.iter().any(|a| &a.id == id))
                                {
                                    store.selected_app_id =
                                        app_report.apps.first().map(|a| a.id.clone());
                                }
                                let _ = save_last_app_scan(app_report);
                            }

                            store.refresh_disk_usage_async(cx);
                            cx.notify();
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
        cx.spawn(async move |weak, cx| {
            let restore_result = cx
                .background_spawn({
                    let entry = entry.clone();
                    async move {
                        if entry.kind == TrashedEntryKind::RegistryKey {
                            clv_platform::restore_registry_backup(&entry)
                        } else {
                            restore_trashed(&entry)
                        }
                    }
                })
                .await;
            weak.update(cx, |store, cx| {
                match restore_result {
                    Ok(()) => {
                        store.cleanup_history.remove_trashed(&entry.trash_path);
                        let _ = store.cleanup_history.save();
                        store.refresh_pending_trash(cx);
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

    /// Windows uninstall orchestration (Revo-style three stages): run the
    /// official uninstaller, wait for it to exit, then rescan residue so the
    /// user can clean what the uninstaller left behind. The button is only
    /// rendered when `uninstall_string` is present.
    pub fn run_app_uninstaller(&mut self, app: AppEntry, cx: &mut Context<Self>) {
        let Some(command) = app.uninstall_string.clone() else {
            return;
        };
        self.status_message = Some(self.i18n().app_uninstaller_running(&app.name));
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(async move { clv_platform::run_uninstaller(&command) })
                .await;
            weak.update(cx, |store, cx| {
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

fn truncate_path_display(path: &Path, max_chars: usize) -> String {
    ui::truncate_middle(&path.display().to_string(), max_chars)
}

fn default_disk_usage() -> (u64, u64) {
    (0, 0)
}

fn disk_usage() -> (u64, u64) {
    primary_disk_usage().unwrap_or_else(default_disk_usage)
}

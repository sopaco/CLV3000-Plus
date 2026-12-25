use crate::category::CleanupCategory;
use crate::locale::{
    resolve_language, scan_phase_agent_sessions, scan_phase_discovering,
    scan_phase_installer_cache, scan_phase_orphan_residue, scan_phase_preparing,
    scan_phase_scanning_path, scan_phase_scanning_projects, scan_phase_system_caches,
    scan_phase_volume_advisor,
};
use crate::messages::{AgentReasonPart, RuleDescription};
use crate::models::{
    MAX_SCAN_ERRORS, RiskLevel, ScanError, ScanItem, ScanProgress, ScanReport, TechStack,
};
use crate::settings::{
    AppSettings, CleanupRule, CustomRule, ExcludePath, ExcludeScope, agent_marker_files,
    agent_name_patterns, covered, custom_glob_matches, global_cache_rules,
    is_protected_system_path, project_marker_files, project_rules, resolve_global_path,
};
use chrono::{DateTime, Utc};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use walkdir::WalkDir;

/// Ignore scan hits smaller than this threshold to reduce list noise.
pub const MIN_SCAN_ITEM_BYTES: u64 = 1024 * 1024;

/// Maximum age of a cached directory size before it must be recomputed.
///
/// Recursive directory contents can change without touching any single
/// directory's mtime: a file added three levels down only updates its direct
/// parent. Encoding that signal in one mtime (the old implementation used the
/// parent's) silently froze sizes for days. A short TTL bounds staleness
/// without depending on an unreliable signal: repeated scans within the
/// window stay cheap, anything older is measured again.
pub const REUSE_TTL: Duration = Duration::from_secs(15 * 60);

// The error-list cap lives in `models` so `ScanReport::coverage` can flag its
// own per-kind counts as lower bounds. It stays a hard limit here so a
// permission-heavy volume cannot bloat the serialized `last_scan.json`.

/// A worktree touched within this window counts as actively developed. Safe
/// rules under it are downgraded to Caution so build caches still in use are
/// never pre-selected.
const ACTIVE_PROJECT_DAYS: i64 = 3;
/// Bounded deep scan used only for the activity signal. Keeping both limits
/// small matters: this runs once per project root, not once per rule.
const ACTIVITY_SCAN_DEPTH: usize = 3;
const ACTIVITY_SCAN_ENTRIES: usize = 2_000;

/// Emit a throttled progress tick at least every N walked entries. Combined
/// with `ProgressThrottle`'s time gate this gives count + time reporting even
/// for shallow trees where `depth() % 5 == 0` never fires.
const PROGRESS_ENTRY_INTERVAL: usize = 32;

struct ProgressThrottle<F> {
    inner: F,
    last_emit: Instant,
    interval: Duration,
}

impl<F: FnMut(ScanProgress)> ProgressThrottle<F> {
    fn new(inner: F) -> Self {
        Self {
            inner,
            last_emit: Instant::now() - Duration::from_secs(1),
            interval: Duration::from_millis(300),
        }
    }

    fn emit(&mut self, progress: ScanProgress, force: bool) {
        if force || self.last_emit.elapsed() >= self.interval {
            (self.inner)(progress);
            self.last_emit = Instant::now();
        }
    }
}

/// Sizes measured by a previous scan, usable for conservative incremental
/// reuse. Only built when the scan-root set is unchanged (see
/// `build_reuse_cache`).
struct ReuseCache {
    sizes: HashMap<PathBuf, u64>,
    scanned_at: Option<DateTime<Utc>>,
}

/// Cross-cutting state shared by all scan phases. Kept out of `Scanner` so the
/// public API stays immutable and every report field is produced in one place.
struct ScanContext {
    started: Instant,
    deadline: Option<Instant>,
    max_depth: usize,
    large_file: crate::large_files::LargeFileConfig,
    errors: Vec<ScanError>,
    budget_exceeded: bool,
    disabled_rules: HashSet<RuleDescription>,
    exclude_paths: Vec<ExcludePath>,
    reuse: Option<ReuseCache>,
    custom_rules: Vec<CustomRule>,
    roots_done: usize,
    roots_total: usize,
    /// Paths skipped because the user excluded them. `Cell` so the walk filter
    /// (which borrows an immutable `excludes` clone) can keep counting while
    /// the loop body mutates the rest of the context.
    excluded_hits: std::cell::Cell<usize>,
    /// One activity decision per project root. Without this, every rule that
    /// matches under the same project would repeat the bounded deep scan.
    active_projects: HashMap<PathBuf, bool>,
}

impl ScanContext {
    fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn project_is_active(&mut self, root: &Path) -> bool {
        let key = root.to_path_buf();
        *self
            .active_projects
            .entry(key)
            .or_insert_with(|| is_likely_active_project(root))
    }

    /// Latch and report once the global time budget is spent. Once true the
    /// scan must stop adding items and mark the report incomplete.
    fn past_deadline(&mut self) -> bool {
        if self.budget_exceeded {
            return true;
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.budget_exceeded = true;
            tracing::warn!(
                elapsed_ms = self.elapsed_ms(),
                "scan budget exceeded; stopping early"
            );
            return true;
        }
        false
    }

    fn record_error(&mut self, path: &Path, kind: &str, err: Option<&std::io::Error>) {
        if self.errors.len() >= MAX_SCAN_ERRORS {
            return;
        }
        tracing::warn!(path = %path.display(), kind = %kind, error = ?err, "scan path skipped");
        self.errors.push(ScanError {
            path: path.to_path_buf(),
            kind: kind.to_string(),
            raw_os_error: err.and_then(|e| e.raw_os_error()),
        });
    }

    fn excluded(&self, path: &Path) -> bool {
        covered(path, &self.exclude_paths, ExcludeScope::Cleanup)
    }

    /// The large-files consumer. A path excluded only from the large-files list
    /// still contributes cleanup items, and vice versa.
    fn large_file_excluded(&self, path: &Path) -> bool {
        covered(path, &self.exclude_paths, ExcludeScope::LargeFiles)
    }

    /// A subtree that protects every consumer this walk serves can be pruned
    /// instead of read. One-scope exclusions keep the walk going, because the
    /// other consumer still needs it.
    fn fully_excluded(&self, path: &Path) -> bool {
        self.excluded(path) && self.large_file_excluded(path)
    }

    /// Record one path the scan skipped because of a user exclusion. Counts
    /// decisions, not distinct paths: a path checked twice (candidate + walk)
    /// is reported twice, which only ever makes the number conservative.
    fn add_excluded_hits(&self, hits: usize) {
        if hits > 0 {
            self.excluded_hits.set(self.excluded_hits.get() + hits);
        }
    }

    fn rule_disabled(&self, description: RuleDescription) -> bool {
        self.disabled_rules.contains(&description)
    }

    fn progress(
        &self,
        phase: String,
        current_path: Option<PathBuf>,
        items_found: usize,
        bytes_found: u64,
    ) -> ScanProgress {
        ScanProgress {
            phase,
            current_path,
            items_found,
            bytes_found,
            roots_done: self.roots_done,
            roots_total: self.roots_total,
            elapsed_ms: self.elapsed_ms(),
        }
    }
}

pub struct Scanner {
    settings: AppSettings,
    /// Windows registry / AppData inputs collected by `clv-platform` and
    /// injected by the app layer. Only the Windows branch of the orphan scan
    /// reads it; on other hosts `collect_windows_scan_inputs()` returns an
    /// empty value.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    windows_inputs: crate::apps::WindowsScanInputs,
}

impl Scanner {
    pub fn new(settings: AppSettings) -> Self {
        Self {
            settings,
            windows_inputs: crate::apps::WindowsScanInputs::default(),
        }
    }

    /// Supplies OS-specific inputs for the Windows orphan-residue source.
    /// Keeping platform data out of the core keeps the dependency one-way
    /// (`clv-platform` → `clv-core`) and makes the decision chain testable
    /// with synthetic inputs on any host.
    pub fn with_windows_inputs(mut self, inputs: crate::apps::WindowsScanInputs) -> Self {
        self.windows_inputs = inputs;
        self
    }

    pub fn scan<F>(&self, on_progress: F) -> ScanReport
    where
        F: FnMut(ScanProgress),
    {
        self.scan_cancellable(on_progress, &AtomicBool::new(false))
    }

    pub fn scan_cancellable<F>(&self, on_progress: F, cancel: &AtomicBool) -> ScanReport
    where
        F: FnMut(ScanProgress),
    {
        let lang = resolve_language(self.settings.language);
        let mut on_progress = ProgressThrottle::new(on_progress);
        let started = Instant::now();
        let deadline = (self.settings.scan_budget_ms > 0)
            .then(|| started + Duration::from_millis(self.settings.scan_budget_ms));
        let max_depth = self.settings.max_scan_depth.clamp(1, 32);

        // Only reuse previous sizes when the set of scannable roots is exactly
        // the same as last time; otherwise a new/changed root invalidates every
        // measurement.
        let current_roots: HashSet<PathBuf> = self
            .settings
            .scan_paths
            .iter()
            .filter(|root| root.exists() && !is_protected_system_path(root))
            .cloned()
            .collect();

        let mut ctx = ScanContext {
            started,
            deadline,
            max_depth,
            large_file: crate::large_files::LargeFileConfig {
                threshold_bytes: self
                    .settings
                    .large_file_threshold_mb
                    .saturating_mul(1024 * 1024),
                max_files: self.settings.large_file_max_count,
                max_depth: max_depth.min(crate::large_files::LARGE_FILE_MAX_DEPTH),
            },
            errors: Vec::new(),
            budget_exceeded: false,
            disabled_rules: disabled_rule_set(&self.settings.disabled_rule_ids),
            exclude_paths: self.settings.exclude_paths.clone(),
            reuse: build_reuse_cache(crate::settings::load_last_scan(), &current_roots),
            custom_rules: effective_custom_rules(&self.settings.custom_rules, project_rules()),
            roots_done: 0,
            roots_total: self.settings.scan_paths.len(),
            active_projects: HashMap::new(),
            excluded_hits: std::cell::Cell::new(0),
        };

        let mut items = Vec::new();
        let mut roots_scanned = Vec::new();
        let mut seen_paths: HashSet<PathBuf> = HashSet::new();
        let mut bytes_found = 0u64;
        let mut sizes_truncated = false;
        let mut agent_roots: HashSet<PathBuf> = HashSet::new();
        let mut large_files: Vec<crate::large_files::LargeFileEntry> = Vec::new();
        let mut cancelled = false;
        let mut installer_summary = crate::installer_cache::InstallerCacheSummary::default();

        on_progress.emit(ctx.progress(scan_phase_preparing(lang), None, 0, 0), true);

        // Global caches under home / known env locations
        for rule in global_cache_rules() {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            if ctx.past_deadline() {
                break;
            }
            let Some(path) = resolve_global_path(rule.relative) else {
                continue;
            };
            // Exclusions are enforced before a global rule can claim a path.
            if ctx.excluded(&path) {
                continue;
            }
            // `$TEMP` and `%LOCALAPPDATA%\Temp` usually resolve to the same
            // directory. The first rule to reach a path owns it, so the second
            // cannot rediscover the same children (and the whole-root item is
            // never emitted twice).
            if seen_paths.contains(&path) {
                continue;
            }
            // The system-temp root is a container, not a single cleanup target.
            // Replace the whole-tree item with per-child hotspots so a large
            // test-artifact folder is visible and individually actionable.
            if rule.category == CleanupCategory::SystemTemp
                && crate::temp_hotspots::is_temp_root_rule_path(&path)
                && !ctx.rule_disabled(rule.description)
            {
                let hotspots =
                    crate::temp_hotspots::discover_temp_hotspots(&path, cancel, Utc::now());
                // Reserve the root even when nothing qualifies: the whole-tree
                // item is never the right granularity here. Falling back to it
                // would also expose recently written, possibly in-use children
                // that the per-child view deliberately keeps separate.
                seen_paths.insert(path.clone());
                for hotspot in hotspots {
                    if ctx.past_deadline() {
                        break;
                    }
                    if !seen_paths.insert(hotspot.path.clone()) {
                        continue;
                    }
                    bytes_found += hotspot.size_bytes;
                    items.push(hotspot);
                }
                on_progress.emit(
                    ctx.progress(
                        scan_phase_system_caches(lang),
                        Some(path.clone()),
                        items.len(),
                        bytes_found,
                    ),
                    false,
                );
                continue;
            }
            self.try_add_rule_path(
                &path,
                None,
                rule,
                &mut items,
                &mut seen_paths,
                None,
                &mut bytes_found,
                &mut sizes_truncated,
                &mut on_progress,
                cancel,
                &mut ctx,
            );
        }

        // System-level caches and orphan residue (Clean page). Running after
        // the fixed rules means `seen_paths` lets the rule table win whenever
        // a path is named by both sources; `drop_nested_items` then prunes any
        // remaining parent/child overlaps.
        if !cancelled
            && !ctx.past_deadline()
            && self.settings.include_system_cleanup
            && let Some(home) = crate::paths::user_home_dir()
        {
            let caches = crate::system_caches::discover_system_caches(&home, cancel, Utc::now());
            self.add_discovered_items(
                caches,
                scan_phase_system_caches(lang),
                &mut items,
                &mut seen_paths,
                &mut bytes_found,
                &mut on_progress,
                &mut ctx,
            );
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
            }
        }
        if !cancelled
            && !ctx.past_deadline()
            && self.settings.include_system_cleanup
            && let Some(home) = crate::paths::user_home_dir()
        {
            let advisories = crate::volume_advisor::discover_volume_advisories(&home, cancel);
            self.add_discovered_items(
                advisories,
                scan_phase_volume_advisor(lang),
                &mut items,
                &mut seen_paths,
                &mut bytes_found,
                &mut on_progress,
                &mut ctx,
            );
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
            }
        }
        if !cancelled && !ctx.past_deadline() && self.settings.include_system_cleanup {
            let orphans = self.orphan_residue_items(cancel);
            self.add_discovered_items(
                orphans,
                scan_phase_orphan_residue(lang),
                &mut items,
                &mut seen_paths,
                &mut bytes_found,
                &mut on_progress,
                &mut ctx,
            );
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
            }
        }

        if !cancelled && !ctx.past_deadline() && self.settings.include_installer_cache {
            let installer = self.installer_cache_report(cancel);
            installer_summary = installer.summary.clone();
            self.add_discovered_items(
                installer.items,
                scan_phase_installer_cache(lang),
                &mut items,
                &mut seen_paths,
                &mut bytes_found,
                &mut on_progress,
                &mut ctx,
            );
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
            }
        }

        if !cancelled && !ctx.past_deadline() && self.settings.include_agent_heuristics {
            for target in crate::agent_sessions::discover_agent_session_targets() {
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                if ctx.past_deadline() {
                    break;
                }
                self.try_add_agent_session(
                    &target,
                    &mut items,
                    &mut seen_paths,
                    &mut bytes_found,
                    &mut sizes_truncated,
                    &mut on_progress,
                    cancel,
                    &mut ctx,
                );
            }
        }

        // User-configured scan roots
        if !cancelled && !ctx.past_deadline() {
            for root in &self.settings.scan_paths {
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                if ctx.past_deadline() {
                    break;
                }
                ctx.roots_done += 1;
                // A root excluded from every consumer this walk serves has
                // nothing left to contribute. Excluded only from cleanup, it is
                // still walked for large files.
                if !root.exists() || is_protected_system_path(root) || ctx.fully_excluded(root) {
                    continue;
                }
                roots_scanned.push(root.clone());

                on_progress.emit(
                    ctx.progress(
                        scan_phase_scanning_path(lang, root),
                        Some(root.clone()),
                        items.len(),
                        bytes_found,
                    ),
                    true,
                );

                if !self.scan_tree(
                    root,
                    lang,
                    &mut items,
                    &mut seen_paths,
                    &mut bytes_found,
                    &mut sizes_truncated,
                    &mut agent_roots,
                    &mut large_files,
                    &mut on_progress,
                    cancel,
                    &mut ctx,
                ) {
                    cancelled = true;
                    break;
                }
            }
        }

        items = drop_nested_items(items);

        let mut report = ScanReport {
            items,
            agent_projects: Vec::new(),
            large_files: crate::large_files::finalize_large_files(large_files),
            scanned_at: Some(Utc::now()),
            scan_duration_ms: started.elapsed().as_millis() as u64,
            roots_scanned,
            cancelled,
            sizes_truncated,
            budget_exceeded: ctx.budget_exceeded,
            errors: std::mem::take(&mut ctx.errors),
            excluded_hits: ctx.excluded_hits.get(),
            large_file_threshold_mb: Some(self.settings.large_file_threshold_mb),
            installer_cache: installer_summary,
        };

        if self.settings.include_agent_heuristics {
            let extra: Vec<PathBuf> = agent_roots.into_iter().collect();
            report.agent_projects = crate::agent::detect_agent_projects(&report.items, &extra);
            self.tag_agent_items(&mut report);
        }

        report
    }

    /// Merge a system-level scan source into the main report. A path already
    /// claimed by a fixed rule is left to that rule; the rest become ordinary
    /// `ScanItem`s so the existing cleanup executor needs no changes.
    /// Orphan residue is the one Clean-page source with genuinely different
    /// evidence per platform: bundle ids under `~/Library` on macOS, uninstall
    /// keys and AppData folders on Windows. Both produce the same `ScanItem`
    /// shape, so de-duplication, progress and cleanup stay shared.
    fn orphan_residue_items(&self, cancel: &AtomicBool) -> Vec<ScanItem> {
        #[cfg(target_os = "windows")]
        {
            crate::orphans_windows::discover_windows_orphan_residue(
                &self.windows_inputs,
                cancel,
                Utc::now(),
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            let Some(home) = crate::paths::user_home_dir() else {
                return Vec::new();
            };
            let roots = crate::orphans::default_app_roots(&home);
            crate::orphans::discover_orphan_residue(&home, &roots, cancel, Utc::now())
        }
    }

    /// Windows Installer cache: root-level `.msi` / `.msp` packages that no
    /// installed product or patch references. The decision chain lives in
    /// `clv-core::installer_cache`; the platform layer only supplies the census.
    /// Non-Windows hosts have no such folder and report nothing.
    fn installer_cache_report(
        &self,
        cancel: &AtomicBool,
    ) -> crate::installer_cache::InstallerCacheReport {
        #[cfg(target_os = "windows")]
        {
            crate::installer_cache::classify(
                &self.windows_inputs.installer_cache,
                Utc::now(),
                cancel,
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = cancel;
            crate::installer_cache::InstallerCacheReport::default()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_discovered_items<F>(
        &self,
        discovered: Vec<ScanItem>,
        phase: String,
        items: &mut Vec<ScanItem>,
        seen: &mut HashSet<PathBuf>,
        bytes_found: &mut u64,
        on_progress: &mut ProgressThrottle<F>,
        ctx: &mut ScanContext,
    ) where
        F: FnMut(ScanProgress),
    {
        for item in discovered {
            if ctx.past_deadline() {
                break;
            }
            // System-advisor items intentionally point at OS-owned paths
            // (WinSxS, hiberfil.sys) to make them visible for diagnosis. They
            // are Protected and the executor refuses to delete them, so the
            // normal protected-path filter must not drop them here.
            let advisory = item.category == CleanupCategory::SystemAdvisor;
            if (!advisory && is_protected_system_path(&item.path))
                || ctx.excluded(&item.path)
                || !seen.insert(item.path.clone())
            {
                continue;
            }
            *bytes_found += item.size_bytes;
            let current_path = item.path.clone();
            items.push(item);
            on_progress.emit(
                ctx.progress(phase.clone(), Some(current_path), items.len(), *bytes_found),
                false,
            );
        }
    }

    fn tag_agent_items(&self, report: &mut ScanReport) {
        let agent_roots: HashSet<PathBuf> = report
            .agent_projects
            .iter()
            .map(|p| p.path.clone())
            .collect();
        for item in &mut report.items {
            if let Some(root) = &item.project_root
                && agent_roots.contains(root)
            {
                item.stack = TechStack::Agent;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_tree<F>(
        &self,
        root: &Path,
        lang: crate::locale::Language,
        items: &mut Vec<ScanItem>,
        seen: &mut HashSet<PathBuf>,
        bytes_found: &mut u64,
        sizes_truncated: &mut bool,
        agent_roots: &mut HashSet<PathBuf>,
        large_files: &mut Vec<crate::large_files::LargeFileEntry>,
        on_progress: &mut ProgressThrottle<F>,
        cancel: &AtomicBool,
        ctx: &mut ScanContext,
    ) -> bool
    where
        F: FnMut(ScanProgress),
    {
        let rules = project_rules();
        let max_depth = ctx.max_depth;
        let large_cfg = ctx.large_file;
        // Clone the small config tables out of `ctx` so the walk closure can
        // borrow them while the loop body mutates `ctx`.
        let excludes = ctx.exclude_paths.clone();
        let custom_rules = ctx.custom_rules.clone();
        let prune_roots: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
        // Walk-level exclusion count. The `filter_entry` closure cannot touch
        // `ctx` (the loop body holds it mutably), so it counts locally and the
        // total is folded in once the walk is over.
        let walk_excluded = std::cell::Cell::new(0usize);
        let mut entries_seen = 0usize;
        let mut large_files_full = false;

        for entry_result in WalkDir::new(root)
            .follow_links(false)
            .min_depth(1)
            .max_depth(max_depth)
            .into_iter()
            .filter_entry(|e| {
                let path = e.path();
                // Only a subtree that protects every consumer of this walk can
                // be pruned instead of read. A cleanup-only exclusion must keep
                // the walk going so its large files are still found, and vice
                // versa.
                let pruned = covered(path, &excludes, ExcludeScope::Cleanup)
                    && covered(path, &excludes, ExcludeScope::LargeFiles);
                if pruned {
                    walk_excluded.set(walk_excluded.get() + 1);
                    return false;
                }
                !should_skip_dir(path) && !is_under_prune_root(path, &prune_roots.borrow())
            })
        {
            if cancel.load(Ordering::Relaxed) {
                ctx.add_excluded_hits(walk_excluded.get());
                return false;
            }
            if ctx.past_deadline() {
                break;
            }

            let entry = match entry_result {
                Ok(entry) => entry,
                Err(err) => {
                    ctx.record_error(err.path().unwrap_or(root), "walkdir", err.io_error());
                    continue;
                }
            };

            let path = entry.path();
            if is_protected_system_path(path) {
                continue;
            }
            if is_inaccessible_path(path) {
                ctx.record_error(path, "inaccessible", None);
                continue;
            }

            let file_name = entry.file_name().to_str().unwrap_or_default();
            maybe_record_agent_root(path, file_name, agent_roots);

            if entry.file_type().is_file()
                && !large_files_full
                && !covered(path, &excludes, ExcludeScope::LargeFiles)
            {
                match entry.metadata() {
                    Ok(meta) => {
                        // Stop this branch once the collector reports it is full.
                        if crate::large_files::consider_large_file_with(
                            path,
                            &meta,
                            entry.depth(),
                            large_files,
                            &large_cfg,
                        ) {
                            large_files_full = true;
                        }
                    }
                    Err(err) => {
                        // walkdir::DirEntry::metadata() yields a walkdir::Error.
                        ctx.record_error(path, "metadata", err.io_error())
                    }
                }
            }

            // Count + time dual reporting: a count tick, then the throttle
            // applies the 300ms time gate.
            entries_seen += 1;
            if entries_seen.is_multiple_of(PROGRESS_ENTRY_INTERVAL) {
                on_progress.emit(
                    ctx.progress(
                        scan_phase_scanning_projects(lang),
                        Some(path.to_path_buf()),
                        items.len(),
                        *bytes_found,
                    ),
                    false,
                );
            }

            for rule in rules {
                if ctx.rule_disabled(rule.description) {
                    continue;
                }
                if !rule_matches_dir_name(file_name, rule) || !rule_matches_parent(path, rule) {
                    continue;
                }
                let project_root = find_project_root(path);
                if !rule_matches_marker(project_root.as_deref(), rule) {
                    continue;
                }
                self.try_add_rule_path(
                    path,
                    project_root,
                    rule,
                    items,
                    seen,
                    Some(&prune_roots),
                    bytes_found,
                    sizes_truncated,
                    on_progress,
                    cancel,
                    ctx,
                );
            }

            // Custom rules run after built-ins so a built-in match wins the
            // path via `seen` and a custom name can never duplicate a rule.
            if entry.file_type().is_dir() && !ctx.rule_disabled(RuleDescription::R160) {
                for custom in &custom_rules {
                    if !custom_rule_matches(file_name, custom) {
                        continue;
                    }
                    let rule = CleanupRule::project(
                        "",
                        TechStack::Other,
                        RiskLevel::Caution,
                        CleanupCategory::BuildCache,
                        RuleDescription::R160,
                    );
                    self.try_add_rule_path(
                        path,
                        None,
                        &rule,
                        items,
                        seen,
                        Some(&prune_roots),
                        bytes_found,
                        sizes_truncated,
                        on_progress,
                        cancel,
                        ctx,
                    );
                    break;
                }
            }
        }
        ctx.add_excluded_hits(walk_excluded.get());
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn try_add_agent_session<F>(
        &self,
        target: &crate::agent_sessions::AgentSessionTarget,
        items: &mut Vec<ScanItem>,
        seen: &mut HashSet<PathBuf>,
        bytes_found: &mut u64,
        sizes_truncated: &mut bool,
        on_progress: &mut ProgressThrottle<F>,
        cancel: &AtomicBool,
        ctx: &mut ScanContext,
    ) where
        F: FnMut(ScanProgress),
    {
        let path = &target.path;
        if ctx.rule_disabled(target.description) || !path.exists() {
            return;
        }
        let key = path.to_path_buf();
        if seen.contains(&key) || is_protected_system_path(path) || ctx.excluded(path) {
            return;
        }

        let (size, truncated) = measured_size(path, cancel, ctx);
        *sizes_truncated |= truncated;
        if size == 0 || ctx.past_deadline() {
            return;
        }

        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        seen.insert(key.clone());
        *bytes_found += size;
        items.push(ScanItem {
            id: stable_item_id(path),
            path: key,
            name,
            size_bytes: size,
            stack: target.stack,
            risk: target.risk,
            category: target.category,
            description: target.description,
            project_root: None,
            last_modified: last_modified(path),
        });

        on_progress.emit(
            ctx.progress(
                scan_phase_agent_sessions(resolve_language(self.settings.language)),
                Some(path.to_path_buf()),
                items.len(),
                *bytes_found,
            ),
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn try_add_rule_path<F>(
        &self,
        path: &Path,
        project_root: Option<PathBuf>,
        rule: &CleanupRule,
        items: &mut Vec<ScanItem>,
        seen: &mut HashSet<PathBuf>,
        prune_roots: Option<&RefCell<HashSet<PathBuf>>>,
        bytes_found: &mut u64,
        sizes_truncated: &mut bool,
        on_progress: &mut ProgressThrottle<F>,
        cancel: &AtomicBool,
        ctx: &mut ScanContext,
    ) where
        F: FnMut(ScanProgress),
    {
        if ctx.rule_disabled(rule.description) || !path.exists() {
            return;
        }
        // A whole-directory delete cannot spare a subtree, so a rule whose
        // root contains an expensive-to-rebuild child must not be offered at
        // all. The dedicated child rules (or system-cache discovery) take over.
        if !rule.protected_subpaths(path).is_empty() {
            return;
        }
        // Avoid canonicalize() — on macOS it can block on iCloud / network paths.
        let key = path.to_path_buf();
        if seen.contains(&key) || is_protected_system_path(path) || ctx.excluded(path) {
            return;
        }

        let (size, truncated) = measured_size(path, cancel, ctx);
        *sizes_truncated |= truncated;
        if size < MIN_SCAN_ITEM_BYTES || ctx.past_deadline() {
            return;
        }

        let mut risk = rule.risk;
        if let Some(root) = &project_root
            && ctx.project_is_active(root)
            && risk == RiskLevel::Safe
        {
            risk = RiskLevel::Caution;
        }

        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        let last_modified = last_modified(path);

        seen.insert(key.clone());
        if path.is_dir()
            && let Some(prune_roots) = prune_roots
        {
            prune_roots.borrow_mut().insert(key.clone());
        }
        *bytes_found += size;
        items.push(ScanItem {
            id: stable_item_id(path),
            path: key,
            name,
            size_bytes: size,
            stack: rule.stack,
            risk,
            category: rule.category,
            description: rule.description,
            project_root,
            last_modified,
        });

        on_progress.emit(
            ctx.progress(
                scan_phase_discovering(resolve_language(self.settings.language)),
                Some(path.to_path_buf()),
                items.len(),
                *bytes_found,
            ),
            false,
        );
    }
}

/// Resolve the size for a hit: reuse a previous measurement only when it is
/// still valid, otherwise walk the directory (bounded by the global budget).
fn measured_size(path: &Path, cancel: &AtomicBool, ctx: &mut ScanContext) -> (u64, bool) {
    let (previous_size, scanned_at) = match &ctx.reuse {
        Some(reuse) => (reuse.sizes.get(path).copied(), reuse.scanned_at),
        None => (None, None),
    };
    match reuse_previous_size(previous_size, scanned_at, Utc::now(), REUSE_TTL) {
        Some(size) => (size, false),
        None => scan_dir_size(path, cancel, ctx),
    }
}

fn is_inaccessible_path(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        let s = path.to_string_lossy();
        if s.contains(".icloud") || s.contains("com~apple~CloudDocs") {
            return true;
        }
    }
    let _ = path;
    false
}

/// Public wrapper kept for the other scan sources (`apps`, `orphans`,
/// `system_caches`) which do not participate in the main scan's budget.
pub(crate) fn dir_size(path: &Path, cancel: &AtomicBool) -> (u64, bool) {
    if path.is_file() {
        return (path.metadata().map(|m| m.len()).unwrap_or(0), false);
    }
    scan_dir_size_impl(path, cancel, None)
}

fn scan_dir_size(path: &Path, cancel: &AtomicBool, ctx: &mut ScanContext) -> (u64, bool) {
    if path.is_file() {
        return match path.metadata() {
            Ok(meta) => (meta.len(), false),
            Err(err) => {
                ctx.record_error(path, "metadata", Some(&err));
                (0, false)
            }
        };
    }
    scan_dir_size_impl(path, cancel, Some(ctx))
}

const DIR_SIZE_MAX_ENTRIES: usize = 100_000;

fn scan_dir_size_impl(
    root: &Path,
    cancel: &AtomicBool,
    mut ctx: Option<&mut ScanContext>,
) -> (u64, bool) {
    let mut total = 0u64;
    let mut entries_seen = 0usize;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return (total, false);
        }
        if let Some(c) = ctx.as_deref_mut()
            && c.past_deadline()
        {
            return (total, false);
        }
        let read_dir = match std::fs::read_dir(&dir) {
            Ok(read_dir) => read_dir,
            Err(err) => {
                if let Some(c) = ctx.as_deref_mut() {
                    c.record_error(&dir, "read_dir", Some(&err));
                }
                continue;
            }
        };

        for entry in read_dir {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    if let Some(c) = ctx.as_deref_mut() {
                        c.record_error(&dir, "read_dir_entry", Some(&err));
                    }
                    continue;
                }
            };
            entries_seen += 1;
            if entries_seen > DIR_SIZE_MAX_ENTRIES {
                return (total, true);
            }

            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(err) => {
                    if let Some(c) = ctx.as_deref_mut() {
                        c.record_error(&path, "file_type", Some(&err));
                    }
                    continue;
                }
            };

            if file_type.is_dir() {
                if should_skip_dir(&path) {
                    continue;
                }
                stack.push(path);
            } else if file_type.is_file() {
                match entry.metadata() {
                    Ok(meta) => total += meta.len(),
                    Err(err) => {
                        if let Some(c) = ctx.as_deref_mut() {
                            c.record_error(&path, "metadata", Some(&err));
                        }
                    }
                }
            } else if file_type.is_symlink()
                && let Ok(meta) = entry.metadata()
            {
                total += meta.len();
            }
        }
    }

    (total, false)
}

fn should_skip_dir(path: &Path) -> bool {
    crate::paths::is_scan_skip_dir(path)
}

/// Build a conservative reuse cache. Any mismatch in the scan-root set makes
/// the whole previous report unusable for reuse.
fn build_reuse_cache(last: Option<ScanReport>, roots: &HashSet<PathBuf>) -> Option<ReuseCache> {
    let last = last?;
    let last_roots: HashSet<PathBuf> = last.roots_scanned.iter().cloned().collect();
    if last_roots != *roots {
        return None;
    }
    Some(ReuseCache {
        sizes: last
            .items
            .iter()
            .map(|item| (item.path.clone(), item.size_bytes))
            .collect(),
        scanned_at: last.scanned_at,
    })
}

/// Conservative incremental reuse: a size may be reused only while the
/// previous snapshot is still fresh. Directory contents can grow deep inside
/// the tree without changing any one directory's mtime, so no single mtime is
/// a sound invalidation signal. The TTL bounds staleness instead.
///
/// `None` means "recompute". Kept pure so the time boundary is unit-testable.
fn reuse_previous_size(
    previous_size: Option<u64>,
    scanned_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    ttl: Duration,
) -> Option<u64> {
    let size = previous_size?;
    let at = scanned_at?;
    // A future timestamp (clock skew) is never trusted; only a snapshot in
    // `[now - ttl, now]` is reusable.
    let age = now.signed_duration_since(at);
    let max_age = chrono::Duration::from_std(ttl).ok()?;
    (age >= chrono::Duration::zero() && age <= max_age).then_some(size)
}

fn disabled_rule_set(ids: &[String]) -> HashSet<RuleDescription> {
    let normalized: HashSet<String> = ids.iter().map(|id| id.trim().to_uppercase()).collect();
    RuleDescription::ALL
        .iter()
        .copied()
        .filter(|description| normalized.contains(&description.id()))
        .collect()
}

/// Drop custom rules whose name is already a built-in project rule so a custom
/// entry can never shadow or duplicate a built-in rule.
pub(crate) fn effective_custom_rules(
    customs: &[CustomRule],
    rules: &[CleanupRule],
) -> Vec<CustomRule> {
    let builtin: HashSet<String> = rules
        .iter()
        .filter(|rule| rule.relative_prefix.is_none())
        .map(|rule| rule.relative.to_lowercase())
        .collect();
    customs
        .iter()
        .filter(|custom| !builtin.contains(&custom.normalized()))
        .cloned()
        .collect()
}

fn custom_rule_matches(file_name: &str, custom: &CustomRule) -> bool {
    let normalized = custom.normalized();
    !normalized.is_empty() && custom_glob_matches(&normalized, file_name)
}

/// Stable id derived solely from the normalized path, so re-scanning the same
/// directory preserves `selected_item_ids` across sessions.
fn stable_item_id(path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let key = normalize_path_for_id(path);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    format!("p{:016x}", hasher.finish())
}

fn normalize_path_for_id(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim_end_matches(['/', '\\']);
    #[cfg(target_os = "windows")]
    {
        trimmed.replace('\\', "/").to_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        trimmed.to_string()
    }
}

/// True when `path` is a strict descendant of a directory already matched as a cleanup item.
fn is_under_prune_root(path: &Path, prune_roots: &HashSet<PathBuf>) -> bool {
    prune_roots
        .iter()
        .any(|root| path != root.as_path() && path.starts_with(root))
}

/// Drop items whose path is nested inside another item (e.g. `node_modules/.cache` under `node_modules`).
fn drop_nested_items(mut items: Vec<ScanItem>) -> Vec<ScanItem> {
    items.sort_by(|a, b| a.path.cmp(&b.path));
    let mut kept: Vec<ScanItem> = Vec::with_capacity(items.len());
    for item in items {
        if kept
            .last()
            .is_some_and(|parent| item.path.starts_with(&parent.path) && item.path != parent.path)
        {
            continue;
        }
        kept.push(item);
    }
    kept
}

fn maybe_record_agent_root(path: &Path, file_name: &str, agent_roots: &mut HashSet<PathBuf>) {
    for marker in agent_marker_files() {
        if file_name == *marker {
            if let Some(parent) = path.parent() {
                agent_roots.insert(parent.to_path_buf());
            }
            return;
        }
    }
}

pub fn rule_matches_dir_name(file_name: &str, rule: &CleanupRule) -> bool {
    if let Some(pattern) = rule.relative_prefix {
        if let Some(suffix) = pattern.strip_prefix('*') {
            return file_name.ends_with(suffix);
        }
        return file_name.starts_with(pattern);
    }
    !rule.relative.is_empty() && file_name == rule.relative
}

pub fn rule_matches_parent(path: &Path, rule: &CleanupRule) -> bool {
    let Some(required_parent) = rule.requires_parent else {
        return true;
    };
    path.parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some(required_parent)
}

pub fn rule_matches_marker(project_root: Option<&Path>, rule: &CleanupRule) -> bool {
    let Some(marker) = rule.requires_marker else {
        return true;
    };
    let Some(root) = project_root else {
        return false;
    };
    if marker.contains('*') {
        has_glob(root, marker)
    } else {
        root.join(marker).exists()
    }
}

/// Fail-closed symlink check shared by the system-level scan sources
/// (`orphans`, `system_caches`). An unreadable path counts as a link so a
/// scan location is never followed into somewhere else on disk.
pub(crate) fn is_symlink_or_unreadable(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
}

/// Newest modification time inside `root`, bounded in depth and entry count.
/// `None` means "unknown", which callers must treat as "do not pre-select",
/// never as "old" (same rule as rind's `Size::Unknown`).
pub(crate) fn latest_change_bounded(
    root: &Path,
    max_depth: usize,
    max_entries: usize,
) -> Option<DateTime<Utc>> {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    let mut latest: Option<DateTime<Utc>> = None;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            return None;
        };
        for entry in read.filter_map(|e| e.ok()) {
            seen += 1;
            if seen > max_entries {
                return None;
            }
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                return None;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if let Ok(modified) = meta.modified() {
                let at = DateTime::<Utc>::from(modified);
                latest = Some(latest.map_or(at, |l| l.max(at)));
            }
            if meta.is_dir() && depth + 1 < max_depth {
                stack.push((entry.path(), depth + 1));
            }
        }
    }
    latest
}

fn last_modified(path: &Path) -> Option<DateTime<Utc>> {
    let meta = path.metadata().ok()?;
    let modified = meta.modified().ok()?;
    Some(DateTime::<Utc>::from(modified))
}

fn find_project_root(path: &Path) -> Option<PathBuf> {
    let mut current = path.parent()?;
    for _ in 0..6 {
        if is_project_root(current) {
            return Some(current.to_path_buf());
        }
        current = current.parent()?;
    }
    path.parent().map(|p| p.to_path_buf())
}

fn is_project_root(path: &Path) -> bool {
    for (marker, _) in project_marker_files() {
        if marker.contains('*') {
            continue;
        }
        if path.join(marker).exists() {
            return true;
        }
    }
    false
}

/// Most recent Git activity for a worktree. The reflog is written on every
/// commit, checkout and branch switch, so it tracks real development even
/// when the worktree root's own mtime has not changed for days. Returns
/// `None` for non-repositories or unreadable metadata, never "old".
pub fn git_last_activity(root: &Path) -> Option<DateTime<Utc>> {
    let git_dir = root.join(".git");
    if !git_dir.is_dir() {
        return None;
    }
    let reflog = git_dir.join("logs/HEAD");
    if reflog.is_file() {
        if let Some(at) = last_modified(&reflog) {
            return Some(at);
        }
    }
    // Repos without a reflog still touch HEAD on branch switches and the git
    // directory on most writes; this is weaker but better than nothing.
    last_modified(&git_dir)
}

/// Pure activity decision so the signal trade-off is testable without relying
/// on filesystem mtimes. Any single fresh signal is enough: a false "active"
/// only costs a missed pre-selection, while a false "inactive" can pre-select
/// a cache that is still in use.
fn active_at(
    root: Option<DateTime<Utc>>,
    git: Option<DateTime<Utc>>,
    deep: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    let recent = |at: Option<DateTime<Utc>>| {
        at.is_some_and(|at| (now - at).num_days() < ACTIVE_PROJECT_DAYS)
    };
    recent(root) || recent(git) || recent(deep)
}

fn is_likely_active_project(root: &Path) -> bool {
    // The worktree root's own mtime is unreliable for Git projects, where
    // commits only touch nested `src/` and `.git/`.
    active_at(
        last_modified(root),
        git_last_activity(root),
        latest_change_bounded(root, ACTIVITY_SCAN_DEPTH, ACTIVITY_SCAN_ENTRIES),
        Utc::now(),
    )
}

pub fn agent_path_signals(path: &Path) -> (bool, bool, Vec<AgentReasonPart>) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let mut reasons = Vec::new();
    let mut name_hit = false;
    for pattern in agent_name_patterns() {
        if name.contains(pattern) {
            name_hit = true;
            reasons.push(AgentReasonPart::NameContainsPattern(pattern.to_string()));
            break;
        }
    }

    let mut marker_hit = false;
    for marker in agent_marker_files() {
        if path.join(marker).exists() {
            marker_hit = true;
            reasons.push(AgentReasonPart::HasAgentMarker(marker.to_string()));
            break;
        }
    }

    (name_hit, marker_hit, reasons)
}

pub fn is_agent_project_path(path: &Path) -> (bool, Vec<AgentReasonPart>) {
    let (name_hit, marker_hit, reasons) = agent_path_signals(path);
    (name_hit || marker_hit, reasons)
}

pub fn detect_project_stacks(root: &Path) -> Vec<TechStack> {
    let mut stacks = HashSet::new();
    for (marker, stack) in project_marker_files() {
        if marker.ends_with(".csproj") {
            if has_glob(root, "*.csproj") {
                stacks.insert(*stack);
            }
        } else if root.join(marker).exists() {
            stacks.insert(*stack);
        }
    }
    if root.join("settings.gradle.kts").exists() || root.join("shared/build.gradle.kts").exists() {
        stacks.insert(TechStack::Kmp);
    }
    stacks.into_iter().collect()
}

fn has_glob(dir: &Path, pattern: &str) -> bool {
    let ext = pattern.trim_start_matches('*');
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| ext.trim_start_matches('.') == x.to_string_lossy())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::category::CleanupCategory;
    use crate::messages::RuleDescription;

    #[test]
    fn active_at_treats_git_and_nested_activity_as_live() {
        use chrono::{Duration, TimeZone, Utc as UtcClock};
        let now = UtcClock.with_ymd_and_hms(2026, 12, 4, 9, 0, 0).unwrap();
        let old = now - Duration::days(30);
        let fresh = now - Duration::hours(2);

        // Nothing fresh -> inactive.
        assert!(!active_at(Some(old), None, None, now));
        // Stale worktree root but a recent commit or nested source write:
        // exactly the Git-worktree case the old mtime-only check missed.
        assert!(active_at(Some(old), Some(fresh), None, now));
        assert!(active_at(Some(old), None, Some(fresh), now));
        assert!(active_at(Some(fresh), Some(fresh), Some(fresh), now));
    }

    #[test]
    fn git_last_activity_reads_reflog_and_falls_back_to_git_dir() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(git_last_activity(root).is_none());

        let git_dir = root.join(".git");
        fs::create_dir_all(git_dir.join("logs")).unwrap();
        assert_eq!(git_last_activity(root), last_modified(&git_dir));

        let reflog = git_dir.join("logs/HEAD");
        fs::write(&reflog, "commit\n").unwrap();
        assert_eq!(git_last_activity(root), last_modified(&reflog));
    }

    fn item(path: &str) -> ScanItem {
        ScanItem {
            id: path.to_string(),
            path: PathBuf::from(path),
            name: path.to_string(),
            size_bytes: 1,
            stack: TechStack::Rust,
            risk: RiskLevel::Safe,
            category: CleanupCategory::CompileCache,
            description: RuleDescription::R001,
            project_root: None,
            last_modified: None,
        }
    }

    #[test]
    fn drop_nested_items_is_linear_and_keeps_parents() {
        let kept = drop_nested_items(vec![
            item("/proj/target/debug"),
            item("/proj/target"),
            item("/other/node_modules"),
            item("/other/node_modules/.cache"),
        ]);
        let paths: Vec<_> = kept
            .iter()
            .map(|i| i.path.to_string_lossy().to_string())
            .collect();
        assert_eq!(
            paths,
            vec![
                "/other/node_modules".to_string(),
                "/proj/target".to_string()
            ]
        );
    }

    #[test]
    fn stable_item_ids_are_deterministic_and_path_scoped() {
        let a = Path::new("/Users/me/project/target");
        let b = Path::new("/Users/me/project/node_modules");
        assert_eq!(stable_item_id(a), stable_item_id(a));
        assert_eq!(
            stable_item_id(a),
            stable_item_id(Path::new("/Users/me/project/target/"))
        );
        assert_ne!(stable_item_id(a), stable_item_id(b));
        assert!(stable_item_id(a).starts_with('p'));
    }

    #[test]
    fn reuse_expires_after_ttl_and_never_trusts_future_timestamps() {
        use chrono::{Duration as ChronoDuration, TimeZone, Utc as Utc2};
        let now = Utc2.with_ymd_and_hms(2026, 11, 10, 12, 0, 0).unwrap();
        let ttl = Duration::from_secs(15 * 60);

        // No previous measurement (path changed / new path) -> recompute.
        assert_eq!(reuse_previous_size(None, Some(now), now, ttl), None);
        // Missing scan timestamp -> recompute.
        assert_eq!(reuse_previous_size(Some(42), None, now, ttl), None);
        // Fresh snapshot inside the TTL window -> reuse.
        assert_eq!(
            reuse_previous_size(Some(42), Some(now - ChronoDuration::seconds(30)), now, ttl),
            Some(42)
        );
        // Exactly at the TTL boundary -> still reusable.
        assert_eq!(
            reuse_previous_size(Some(42), Some(now - ChronoDuration::seconds(900)), now, ttl),
            Some(42)
        );
        // One second past the TTL -> recompute, regardless of any mtime.
        assert_eq!(
            reuse_previous_size(Some(42), Some(now - ChronoDuration::seconds(901)), now, ttl),
            None
        );
        // Day-old snapshot (the frozen-report case) -> recompute.
        assert_eq!(
            reuse_previous_size(Some(42), Some(now - ChronoDuration::days(1)), now, ttl),
            None
        );
        // Clock skew: a future timestamp is never trusted.
        assert_eq!(
            reuse_previous_size(Some(42), Some(now + ChronoDuration::seconds(1)), now, ttl),
            None
        );
    }

    #[test]
    fn reuse_does_not_freeze_size_when_contents_grow_under_a_stale_parent() {
        // Reproduces the reported failure: the previous scan was long ago,
        // the parent directory mtime never changed, and the target grew by
        // several GB. The old mtime-only predicate reused the stale size.
        use chrono::{Duration as ChronoDuration, Utc as Utc2};
        let now = Utc2::now();
        let stale = Some(now - ChronoDuration::days(1));
        assert_eq!(
            reuse_previous_size(Some(43 * 1024 * 1024), stale, now, REUSE_TTL),
            None,
            "a day-old size must never be reused even if the parent mtime is stable"
        );
    }

    #[test]
    fn exclude_paths_match_component_prefixes() {
        let excludes = vec![ExcludePath::all(PathBuf::from("/Users/me/Projects/secret"))];
        assert!(covered(
            Path::new("/Users/me/Projects/secret/target"),
            &excludes,
            ExcludeScope::Cleanup
        ));
        assert!(!covered(
            Path::new("/Users/me/Projects/secret-other/target"),
            &excludes,
            ExcludeScope::Cleanup
        ));
        assert!(!covered(
            Path::new("/Users/me/Projects"),
            &excludes,
            ExcludeScope::Cleanup
        ));
    }

    #[test]
    fn custom_rule_name_match_is_case_insensitive() {
        let custom = CustomRule {
            name: "My-Cache".into(),
        };
        assert!(custom_rule_matches("my-cache", &custom));
        assert!(custom_rule_matches("MY-CACHE", &custom));
        assert!(!custom_rule_matches("my-cache2", &custom));
        assert!(!custom_rule_matches("", &custom));
    }

    #[test]
    fn disabled_rule_ids_disable_only_listed_rules() {
        let disabled = disabled_rule_set(&["r001".into(), "R160".into(), "  R015 ".into()]);
        assert!(disabled.contains(&RuleDescription::R001));
        assert!(disabled.contains(&RuleDescription::R160));
        assert!(disabled.contains(&RuleDescription::R015));
        assert!(!disabled.contains(&RuleDescription::R002));
        assert!(!disabled.contains(&RuleDescription::R159));
    }

    /// Settings for an end-to-end scan of a temp tree. Global caches are
    /// disabled by id so the test never reads the real user home.
    fn test_settings(root: &Path) -> AppSettings {
        let mut settings = AppSettings::default();
        settings.include_system_cleanup = false;
        settings.include_agent_heuristics = false;
        settings.scan_paths = vec![root.to_path_buf()];
        settings.disabled_rule_ids = crate::settings::global_cache_rules()
            .iter()
            .map(|rule| rule.description.id())
            .collect();
        settings
    }

    fn big_file(path: &Path) {
        std::fs::write(path, vec![0u8; 2 * 1024 * 1024]).unwrap();
    }

    #[test]
    fn custom_rules_emit_a_caution_item_with_r160() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let junk = project.join("MyJunk");
        std::fs::create_dir_all(&junk).unwrap();
        big_file(&junk.join("blob"));

        let mut settings = test_settings(&project);
        settings.custom_rules = vec![CustomRule {
            name: "myjunk".into(),
        }];
        let report = Scanner::new(settings).scan(|_| {});

        let hit = report.items.iter().find(|i| i.path == junk);
        assert!(
            hit.is_some(),
            "items: {:?}",
            report.items.iter().map(|i| &i.path).collect::<Vec<_>>()
        );
        let hit = hit.unwrap();
        assert_eq!(hit.description, RuleDescription::R160);
        assert_eq!(hit.risk, RiskLevel::Caution);
        assert_eq!(hit.category, CleanupCategory::BuildCache);
    }

    #[test]
    fn disabled_rule_id_suppresses_a_matching_project_rule() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let node_modules = project.join("node_modules");
        std::fs::create_dir_all(node_modules.join("nested")).unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        big_file(&node_modules.join("nested/file"));

        let control = Scanner::new(test_settings(&project)).scan(|_| {});
        assert!(control.items.iter().any(|i| i.path == node_modules));

        let mut settings = test_settings(&project);
        settings.disabled_rule_ids.push("R002".into());
        let disabled = Scanner::new(settings).scan(|_| {});
        assert!(!disabled.items.iter().any(|i| i.path == node_modules));
    }

    #[test]
    fn excluded_paths_are_counted_for_the_coverage_line() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let node_modules = project.join("node_modules");
        std::fs::create_dir_all(node_modules.join("nested")).unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        big_file(&node_modules.join("nested/file"));

        let control = Scanner::new(test_settings(&project)).scan(|_| {});
        assert_eq!(control.excluded_hits, 0);

        let mut settings = test_settings(&project);
        settings.exclude_paths = vec![ExcludePath::all(node_modules.clone())];
        let report = Scanner::new(settings).scan(|_| {});
        assert!(!report.items.iter().any(|i| i.path == node_modules));
        assert!(
            report.excluded_hits > 0,
            "an excluded subtree must be counted, got {}",
            report.excluded_hits
        );
        assert_eq!(report.coverage().excluded, report.excluded_hits);
        // Exclusions alone are not an "omission": the footer line only earns
        // its space next to a real gap (errors / budget / truncation). The
        // exclusion count is then appended as context.
        assert!(!report.coverage().has_omissions());
    }

    #[test]
    fn recovery_area_is_skipped_by_the_scanner() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let trash_target = project.join(".clv-trash").join("old-target");
        std::fs::create_dir_all(&trash_target).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]").unwrap();
        big_file(&trash_target.join("artifact"));

        let report = Scanner::new(test_settings(&project)).scan(|_| {});
        assert!(
            !report
                .items
                .iter()
                .any(|i| crate::paths::path_has_trash_component(&i.path)),
            "items: {:?}",
            report.items.iter().map(|i| &i.path).collect::<Vec<_>>()
        );
    }

    #[test]
    fn exclude_paths_prevent_hits_under_a_prefix() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let allowed = project.join("allowed/target");
        let blocked = project.join("blocked/target");
        std::fs::create_dir_all(&allowed).unwrap();
        std::fs::create_dir_all(&blocked).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]").unwrap();
        big_file(&allowed.join("a"));
        big_file(&blocked.join("b"));

        let mut settings = test_settings(&project);
        settings.exclude_paths = vec![ExcludePath::all(project.join("blocked"))];
        let report = Scanner::new(settings).scan(|_| {});
        assert!(report.items.iter().any(|i| i.path == allowed));
        assert!(!report.items.iter().any(|i| i.path == blocked));
    }

    #[test]
    fn a_cleanup_only_exclusion_keeps_large_files() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let blocked = project.join("blocked");
        let target = blocked.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]").unwrap();
        big_file(&blocked.join("big.bin"));
        big_file(&target.join("artifact"));

        let mut settings = test_settings(&project);
        settings.large_file_threshold_mb = 1;
        settings.exclude_paths = vec![ExcludePath {
            path: blocked.clone(),
            scopes: vec![ExcludeScope::Cleanup],
        }];
        let report = Scanner::new(settings).scan(|_| {});

        // Nothing under the excluded prefix is offered as cleanup...
        assert!(
            !report
                .items
                .iter()
                .any(|item| item.path.starts_with(&blocked)),
            "items: {:?}",
            report
                .items
                .iter()
                .map(|item| &item.path)
                .collect::<Vec<_>>()
        );
        // ...but the walk still descends for the large-files consumer.
        assert!(
            report
                .large_files
                .iter()
                .any(|file| file.path == blocked.join("big.bin")),
            "large files: {:?}",
            report
                .large_files
                .iter()
                .map(|file| &file.path)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            report.excluded_hits, 0,
            "a cleanup-only exclusion must not be reported as a pruned subtree"
        );
    }

    #[test]
    fn a_large_files_only_exclusion_still_offers_cleanup_items() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let blocked = project.join("blocked");
        let target = blocked.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]").unwrap();
        big_file(&blocked.join("big.bin"));
        big_file(&target.join("artifact"));

        let mut settings = test_settings(&project);
        settings.large_file_threshold_mb = 1;
        settings.exclude_paths = vec![ExcludePath {
            path: blocked.clone(),
            scopes: vec![ExcludeScope::LargeFiles],
        }];
        let report = Scanner::new(settings).scan(|_| {});

        assert!(
            report.items.iter().any(|item| item.path == target),
            "cleanup item must survive a large-files-only exclusion; items: {:?}",
            report
                .items
                .iter()
                .map(|item| &item.path)
                .collect::<Vec<_>>()
        );
        assert!(
            !report
                .large_files
                .iter()
                .any(|file| file.path == blocked.join("big.bin")),
            "large files: {:?}",
            report
                .large_files
                .iter()
                .map(|file| &file.path)
                .collect::<Vec<_>>()
        );
        assert_eq!(report.excluded_hits, 0);
    }

    #[test]
    fn item_ids_are_stable_across_repeated_scans() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let node_modules = project.join("node_modules");
        std::fs::create_dir_all(&node_modules).unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        big_file(&node_modules.join("f"));

        let settings = test_settings(&project);
        let first = Scanner::new(settings.clone()).scan(|_| {});
        let second = Scanner::new(settings).scan(|_| {});
        let a = first.items.iter().find(|i| i.path == node_modules).unwrap();
        let b = second
            .items
            .iter()
            .find(|i| i.path == node_modules)
            .unwrap();
        assert_eq!(a.id, b.id, "re-scan must preserve selected_item_ids");
        assert!(!a.id.is_empty());
    }

    #[test]
    fn past_deadline_latches_budget_exceeded() {
        let mut ctx = ScanContext {
            started: Instant::now() - Duration::from_secs(10),
            deadline: Some(Instant::now() - Duration::from_secs(1)),
            max_depth: 8,
            large_file: crate::large_files::LargeFileConfig::default(),
            errors: Vec::new(),
            budget_exceeded: false,
            disabled_rules: HashSet::new(),
            exclude_paths: Vec::new(),
            reuse: None,
            custom_rules: Vec::new(),
            roots_done: 0,
            roots_total: 0,
            active_projects: HashMap::new(),
            excluded_hits: std::cell::Cell::new(0),
        };
        assert!(!ctx.budget_exceeded);
        assert!(ctx.past_deadline());
        assert!(ctx.budget_exceeded, "deadline must latch the flag");
        assert!(ctx.past_deadline());
    }

    #[test]
    fn scan_errors_are_capped_to_avoid_report_bloat() {
        let mut ctx = ScanContext {
            started: Instant::now(),
            deadline: None,
            max_depth: 8,
            large_file: crate::large_files::LargeFileConfig::default(),
            errors: Vec::new(),
            budget_exceeded: false,
            disabled_rules: HashSet::new(),
            exclude_paths: Vec::new(),
            reuse: None,
            custom_rules: Vec::new(),
            roots_done: 0,
            roots_total: 0,
            active_projects: HashMap::new(),
            excluded_hits: std::cell::Cell::new(0),
        };
        for _ in 0..MAX_SCAN_ERRORS + 25 {
            ctx.record_error(Path::new("/tmp/unreadable"), "read_dir", None);
        }
        assert_eq!(ctx.errors.len(), MAX_SCAN_ERRORS);
    }
}

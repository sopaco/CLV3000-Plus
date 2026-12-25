mod exclusions;
mod global_rules;
mod markers;
mod project_rules;
mod rule;

use crate::locale::{LanguagePreference, ThemePreference};
use crate::paths::{default_scan_paths, expand_scan_path};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub use crate::paths::resolve_global_path;
pub use exclusions::{ExcludePath, ExcludeScope, covered, normalize_excludes, paths_for_scope};
pub use global_rules::global_cache_rules;
pub use markers::{agent_marker_files, agent_name_patterns, project_marker_files};
pub use project_rules::project_rules;
pub use rule::CleanupRule;

/// Bump whenever a field changes meaning. `load_settings` runs an explicit
/// migration instead of silently discarding the whole file on a parse error.
pub const SETTINGS_SCHEMA_VERSION: u32 = 3;

/// A user-defined cleanup rule: a directory name or a restricted glob
/// (`*` / `?`), matched case-insensitively inside configured scan roots.
/// Deliberately kept name-only (no path components, no `..`) so a typo cannot
/// widen the deletion scope beyond a single directory level.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomRule {
    pub name: String,
}

impl CustomRule {
    pub fn normalized(&self) -> String {
        self.name.trim().to_lowercase()
    }
}

/// Whether a rule line is safe to use: no path separators or traversal, and
/// only `*` / `?` as wildcards. Everything else is treated as a literal name.
fn is_valid_custom_rule(line: &str) -> bool {
    !line.is_empty()
        && !line.contains('/')
        && !line.contains('\\')
        && !line.contains("..")
        && line
            .chars()
            .all(|c| c.is_alphanumeric() || "-_.*? ".contains(c))
}

pub fn parse_custom_rules(text: &str) -> Vec<CustomRule> {
    let mut seen: HashSet<String> = HashSet::new();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| is_valid_custom_rule(line))
        .filter(|line| seen.insert(line.to_lowercase()))
        .map(|line| CustomRule {
            name: line.to_string(),
        })
        .collect()
}

/// Restricted glob match: `*` matches any run of characters, `?` exactly one;
/// all other characters are literal. Case-insensitive. The caller guarantees
/// the pattern passed validation in [`is_valid_custom_rule`].
pub fn custom_glob_matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let (mut p, mut n) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut retry = 0usize;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            retry = n;
        } else if let Some(s) = star {
            p = s + 1;
            retry += 1;
            n = retry;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub scan_paths: Vec<PathBuf>,
    pub expert_mode: bool,
    /// Cleanup moves entries into the recycle area unless the user explicitly
    /// opts into permanent deletion. Missing from older files means "never
    /// chosen", which resolves to the recoverable default.
    #[serde(default = "default_soft_delete")]
    pub soft_delete: bool,
    pub soft_delete_days: u32,
    pub include_agent_heuristics: bool,
    /// Clean page: system-level cache and orphan-residue discovery. Reads the
    /// user's `~/Library` and standard app roots; disable for very slow volumes.
    #[serde(default = "default_include_system_cleanup")]
    pub include_system_cleanup: bool,
    /// Windows-only: read `C:\Windows\Installer` and offer packages that no
    /// installed product or patch references. The scan is read-only; cleanup
    /// needs administrator rights and stays `Caution`/unselected.
    #[serde(default = "default_include_installer_cache")]
    pub include_installer_cache: bool,
    pub auto_scan_weekly: bool,
    pub onboarding_done: bool,
    #[serde(default)]
    pub language: LanguagePreference,
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub schema_version: u32,
    /// Directory prefixes the scanner must never offer, per consumer. A legacy
    /// plain string reads as "all scopes"; see [`ExcludePath`].
    #[serde(default)]
    pub exclude_paths: Vec<ExcludePath>,
    /// Stable rule ids (`R###`) the user disabled.
    #[serde(default)]
    pub disabled_rule_ids: Vec<String>,
    #[serde(default)]
    pub custom_rules: Vec<CustomRule>,
    #[serde(default = "default_scan_budget_ms")]
    pub scan_budget_ms: u64,
    #[serde(default = "default_max_scan_depth")]
    pub max_scan_depth: usize,
    /// Minimum file size (MiB) surfaced in the large-files view.
    #[serde(default = "default_large_file_threshold_mb")]
    pub large_file_threshold_mb: u64,
    /// Maximum number of large files kept in a scan report.
    #[serde(default = "default_large_file_max_count")]
    pub large_file_max_count: usize,
}

fn default_large_file_threshold_mb() -> u64 {
    100
}

fn default_large_file_max_count() -> usize {
    80
}

fn default_include_system_cleanup() -> bool {
    true
}

fn default_include_installer_cache() -> bool {
    true
}

fn default_scan_budget_ms() -> u64 {
    120_000
}

fn default_max_scan_depth() -> usize {
    8
}

/// Cleanup is reversible by default: entries go to the recycle area and leave
/// it after [`AppSettings::soft_delete_days`]. Permanent deletion is opt-in.
fn default_soft_delete() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            scan_paths: default_scan_paths(),
            expert_mode: false,
            // Reclaiming space must not be the only way this tool works:
            // cleanup is reversible unless the user turns that off.
            soft_delete: default_soft_delete(),
            soft_delete_days: 7,
            include_agent_heuristics: true,
            include_system_cleanup: true,
            include_installer_cache: true,
            auto_scan_weekly: false,
            onboarding_done: false,
            language: LanguagePreference::default(),
            theme: ThemePreference::default(),
            schema_version: SETTINGS_SCHEMA_VERSION,
            exclude_paths: Vec::new(),
            disabled_rule_ids: Vec::new(),
            custom_rules: Vec::new(),
            scan_budget_ms: default_scan_budget_ms(),
            max_scan_depth: default_max_scan_depth(),
            large_file_threshold_mb: default_large_file_threshold_mb(),
            large_file_max_count: default_large_file_max_count(),
        }
    }
}

/// How the space-analysis page draws the folder it is looking at. Persisted in
/// `ui_session.json` (not settings) because it is a view choice, not a
/// preference: a corrupt session can reset it without touching scan roots.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisViewMode {
    /// The measured list with shares, selection and delete. Still the only
    /// place with destructive actions, so it stays one click away from the
    /// graphic.
    List,
    /// Squarified treemap of the same children; drill-only, no deletion.
    /// Default: someone who has never chosen sees the graphic first.
    #[default]
    Graphic,
}

/// Transient UI context (selection, filters, page) that survives a restart.
/// Stored separately from settings.json so a UI-state parse failure can never
/// reset the user's scan roots or language.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UiSession {
    /// `None` means "no session saved yet" — distinct from an empty but
    /// deliberate selection, which must not fall back to select-all-safe.
    #[serde(default)]
    pub selected_item_ids: Option<Vec<String>>,
    #[serde(default)]
    pub scope_index: usize,
    #[serde(default)]
    pub safe_only: bool,
    #[serde(default)]
    pub search_query: String,
    #[serde(default)]
    pub page_index: usize,
    #[serde(default)]
    pub analysis_view: AnalysisViewMode,
    /// Whether the user ever picked a mode. A whole-session snapshot writes
    /// every field, so `analysis_view` alone cannot distinguish "chose list"
    /// from "was the default when the file was written"; without this flag a
    /// stored `list` would silently outrank the graphic default.
    #[serde(default)]
    pub analysis_view_chosen: bool,
}

impl UiSession {
    /// The mode the analysis page should open in. Only an explicit choice
    /// outranks the default; a session written before this flag existed reads
    /// as "never chose", so it starts on the graphic.
    pub fn effective_analysis_view(&self) -> AnalysisViewMode {
        if self.analysis_view_chosen {
            self.analysis_view
        } else {
            AnalysisViewMode::Graphic
        }
    }
}

pub fn settings_path() -> Option<PathBuf> {
    crate::paths::app_config_dir().map(|dir| dir.join("settings.json"))
}

fn ui_session_path() -> Option<PathBuf> {
    crate::paths::app_config_dir().map(|dir| dir.join("ui_session.json"))
}

/// Crash logs, release logs and diagnostics exports live here.
pub fn diagnostics_dir() -> Option<PathBuf> {
    crate::paths::app_data_dir().map(|dir| dir.join("diagnostics"))
}

pub fn load_settings() -> AppSettings {
    let Some(path) = settings_path() else {
        return AppSettings::default();
    };
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    match serde_json::from_str::<AppSettings>(&contents) {
        Ok(mut settings) => {
            let migrated = migrate_settings(&mut settings);
            // A pre-scope file stores bare strings; deserializing already gives
            // them all three scopes, so only the raw shape can tell that the
            // file should be rewritten as objects.
            if normalize_settings(&mut settings) || migrated || excludes_use_legacy_shape(&contents)
            {
                let _ = save_settings(&settings);
            }
            settings
        }
        Err(e) => {
            // Keep the unreadable file for support instead of silently
            // resetting every preference to defaults.
            let backup = path.with_extension("json.bak");
            let _ = std::fs::write(&backup, &contents);
            tracing::warn!(
                "settings.json could not be parsed ({e}); backed up to {}",
                backup.display()
            );
            AppSettings::default()
        }
    }
}

/// Linux-only descriptions that moved when 1.5.1 reused R219/R220.
///
/// Order mirrors `scripts/rule-description-translations.json`, where the five
/// Linux entries now follow the two upstream residue entries.
#[cfg(target_os = "linux")]
fn linux_rule_id_remap(id: &str) -> Option<&'static str> {
    match id {
        "R219" => Some("R221"), // Linux /tmp
        "R220" => Some("R222"), // desktop thumbnails
        "R221" => Some("R223"), // Playwright cache
        "R222" => Some("R224"), // Electron download cache
        "R223" => Some("R225"), // pnpm global store
        _ => None,
    }
}

fn migrate_settings(settings: &mut AppSettings) -> bool {
    if settings.schema_version >= SETTINGS_SCHEMA_VERSION {
        return false;
    }
    let from = settings.schema_version;
    settings.schema_version = SETTINGS_SCHEMA_VERSION;
    // v2 wrote `soft_delete: false` on every save because that was the default,
    // so a stored `false` cannot be told apart from "never chosen". v3 makes
    // recoverable deletion the default and flips pre-v3 files once: a user who
    // really wants permanent deletion can turn it back on in settings, while
    // everyone else stops losing data irreversibly. Files already at v3 keep
    // whatever they store, so an explicit choice is never revisited.
    if from < 3 {
        settings.soft_delete = default_soft_delete();
        // Linux 1.3.1 shipped five Linux-only descriptions as R219–R223. 1.5.1
        // added two Windows/macOS orphan-residue descriptions at R219/R220, so
        // the Linux ones moved to R221–R225. A pre-v3 settings file written on
        // Linux can only contain the old meaning (those two residue rules never
        // existed there), so remapping keeps a user's disabled rules disabled.
        #[cfg(target_os = "linux")]
        {
            for id in &mut settings.disabled_rule_ids {
                if let Some(remapped) = linux_rule_id_remap(id) {
                    *id = remapped.to_string();
                }
            }
        }
    }
    // v1 allowed a zero-day retention, which made the startup purge delete
    // everything in the recycle area.
    settings.soft_delete_days = settings.soft_delete_days.clamp(1, 365);
    if settings.scan_budget_ms == 0 {
        settings.scan_budget_ms = default_scan_budget_ms();
    }
    if settings.max_scan_depth == 0 {
        settings.max_scan_depth = default_max_scan_depth();
    }
    settings.max_scan_depth = settings.max_scan_depth.min(32);
    if settings.large_file_threshold_mb == 0 {
        settings.large_file_threshold_mb = default_large_file_threshold_mb();
    }
    settings.large_file_threshold_mb = settings.large_file_threshold_mb.clamp(1, 1024);
    if settings.large_file_max_count == 0 {
        settings.large_file_max_count = default_large_file_max_count();
    }
    settings.large_file_max_count = settings.large_file_max_count.clamp(10, 1000);
    true
}

/// Drop empty entries, union repeated paths and keep every scope list in the
/// order the UI renders. Runs on every load (not only on a schema bump) so a
/// hand-edited or partially-written file still resolves to one shape, and
/// reports whether the file on disk should be rewritten.
/// True when `exclude_paths` in the raw file still uses the pre-scope shape
/// (an array of bare strings). Such a file must be rewritten so the next read
/// stores explicit scopes, without a schema-version bump.
fn excludes_use_legacy_shape(contents: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(contents)
        .ok()
        .and_then(|value| value.get("exclude_paths").cloned())
        .and_then(|value| value.as_array().cloned())
        .is_some_and(|items| items.iter().any(serde_json::Value::is_string))
}

fn normalize_settings(settings: &mut AppSettings) -> bool {
    let before = settings.exclude_paths.clone();
    settings.exclude_paths = normalize_excludes(std::mem::take(&mut settings.exclude_paths));
    settings.exclude_paths != before
}

pub fn load_ui_session() -> UiSession {
    ui_session_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

pub fn save_ui_session(session: &UiSession) {
    let Some(path) = ui_session_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(session)
        && let Err(e) = crate::cleanup::atomic_write(&path, &json)
    {
        tracing::warn!("ui session could not be persisted: {e}");
    }
}

pub fn format_scan_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn parse_scan_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(expand_scan_path)
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

/// Stored exclusions that are not absolute: they were saved before relative
/// entries were rejected, and `is_under` can never match them against absolute
/// scan items. Returned as display text so the UI can name them.
pub fn non_absolute_excludes(paths: &[ExcludePath]) -> Vec<String> {
    paths
        .iter()
        .filter(|entry| !entry.path.is_absolute())
        .map(|entry| entry.path.display().to_string())
        .collect()
}

/// Policy-protected subdirectories that deleting `item` would remove.
///
/// The scanner no longer offers a rule whose root contains an expensive child,
/// but a cached report (`last_scan.json`) outlives that change. This mirrors the
/// user-exclude re-check in `CleanupExecutor::validate_item`: the rule table is
/// a safety promise too.
pub fn policy_protected_subpaths(item: &crate::models::ScanItem) -> Vec<PathBuf> {
    let mut roots: Vec<(&CleanupRule, PathBuf)> = Vec::new();
    for rule in global_cache_rules() {
        if let Some(root) = resolve_global_path(rule.relative) {
            roots.push((rule, root));
        }
    }
    // Only global rules can be matched this way. A project item's path is not
    // necessarily `project.join(rule.relative)`: prefix (`cmake-build-*`) and
    // marker rules match a directory name anywhere inside the project, so the
    // join below would compare the wrong path and silently find no protection.
    // `project_rules_declare_no_exclude_subpaths` locks the invariant; extend
    // this lookup before giving a project rule `.excluding(..)`.
    if let Some(project) = &item.project_root {
        for rule in project_rules() {
            roots.push((rule, project.join(rule.relative)));
        }
    }
    protected_subpaths_from(&roots, &item.path)
}

fn protected_subpaths_from(roots: &[(&CleanupRule, PathBuf)], item_path: &Path) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|(rule, root)| !rule.exclude_subpaths.is_empty() && root == item_path)
        .flat_map(|(rule, root)| rule.protected_subpaths(root))
        .collect()
}

/// Path the settings UI hands to the exclusion list: only an absolute path can
/// ever match a scan item, because `is_under` compares components.
pub fn exclude_path_is_usable(path: &Path) -> bool {
    path.is_absolute()
}

pub fn save_settings(settings: &AppSettings) -> anyhow::Result<()> {
    let Some(path) = settings_path() else {
        anyhow::bail!("cannot resolve settings path");
    };
    // One shape on disk: repeated paths merged and empty scope lists dropped
    // even when a caller assembled the list by hand.
    let mut settings = settings.clone();
    settings.exclude_paths = normalize_excludes(settings.exclude_paths);
    let json = serde_json::to_string_pretty(&settings)?;
    crate::cleanup::atomic_write(&path, &json)
}

pub fn trash_dir() -> Option<PathBuf> {
    crate::paths::app_data_dir().map(|dir| dir.join("trash"))
}

fn last_scan_path() -> Option<PathBuf> {
    crate::paths::app_config_dir().map(|dir| dir.join("last_scan.json"))
}

pub fn load_last_scan() -> Option<crate::models::ScanReport> {
    let path = last_scan_path()?;
    let json = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&json).ok()
}

pub fn save_last_scan(report: &crate::models::ScanReport) -> anyhow::Result<()> {
    let Some(path) = last_scan_path() else {
        anyhow::bail!("cannot resolve last scan path");
    };
    let json = serde_json::to_string(&report)?;
    crate::cleanup::atomic_write(&path, &json)
}

fn last_app_scan_path() -> Option<PathBuf> {
    crate::paths::app_config_dir().map(|dir| dir.join("last_app_scan.json"))
}

pub fn load_last_app_scan() -> Option<crate::apps::AppScanReport> {
    let path = last_app_scan_path()?;
    let json = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&json).ok()
}

pub fn save_last_app_scan(report: &crate::apps::AppScanReport) -> anyhow::Result<()> {
    let Some(path) = last_app_scan_path() else {
        anyhow::bail!("cannot resolve last app scan path");
    };
    let json = serde_json::to_string(&report)?;
    crate::cleanup::atomic_write(&path, &json)
}

/// System paths that must never be scanned or deleted.
pub fn is_protected_system_path(path: &Path) -> bool {
    crate::paths::is_protected_system_path(path)
}

/// Days since the last scan when the weekly checkup reminder is due.
///
/// Returns `None` when there is no scan history yet, or when the last scan is
/// younger than seven days. A future timestamp (clock skew) also yields `None`
/// so a bad clock cannot produce a "scanned -3 days ago" banner.
pub fn scan_reminder_days(
    last_scanned_at: Option<chrono::DateTime<chrono::Utc>>,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<i64> {
    let scanned_at = last_scanned_at?;
    let days = (now - scanned_at).num_days();
    (days >= 7).then_some(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::category::CleanupCategory;
    use crate::messages::RuleDescription;
    use crate::models::{RiskLevel, TechStack};
    use chrono::{Duration, TimeZone, Utc};

    fn at(days_ago: i64) -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 2, 12, 0, 0).unwrap() - Duration::days(days_ago)
    }

    #[test]
    fn reminder_is_due_exactly_on_the_seventh_day() {
        let now = at(0);
        assert_eq!(scan_reminder_days(Some(at(7)), now), Some(7));
    }

    #[test]
    fn reminder_is_not_due_before_seven_days() {
        let now = at(0);
        assert_eq!(scan_reminder_days(Some(at(6)), now), None);
    }

    #[test]
    fn reminder_needs_a_previous_scan() {
        assert_eq!(scan_reminder_days(None, at(0)), None);
    }

    #[test]
    fn reminder_ignores_future_timestamps() {
        let now = at(0);
        assert_eq!(scan_reminder_days(Some(at(-3)), now), None);
    }

    /// A Linux 1.3.1 settings file can only contain the five Linux-only ids in
    /// their old numbering: the two upstream entries that now own R219/R220
    /// (orphan residue) never existed on Linux before 1.5.1. Migration must
    /// therefore carry the user's "disabled" choice across the renumbering.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_rule_ids_are_remapped_when_following_1_5_1() {
        let mut settings = AppSettings {
            schema_version: 2,
            disabled_rule_ids: vec![
                "R219".into(),
                "R220".into(),
                "R221".into(),
                "R222".into(),
                "R223".into(),
                "R060".into(),
            ],
            ..Default::default()
        };
        assert!(migrate_settings(&mut settings));
        assert_eq!(
            settings.disabled_rule_ids,
            vec!["R221", "R222", "R223", "R224", "R225", "R060"]
        );
        // v3 files are never revisited, so a user who disabled R219 (now
        // orphan residue) keeps that meaning.
        let mut current = AppSettings {
            schema_version: SETTINGS_SCHEMA_VERSION,
            disabled_rule_ids: vec!["R219".into()],
            ..Default::default()
        };
        assert!(!migrate_settings(&mut current));
        assert_eq!(current.disabled_rule_ids, vec!["R219"]);
    }

    #[test]
    fn migration_clamps_dangerous_retention_and_budget() {
        let mut settings = AppSettings {
            schema_version: 1,
            soft_delete_days: 0,
            scan_budget_ms: 0,
            max_scan_depth: 0,
            ..Default::default()
        };

        assert!(migrate_settings(&mut settings));
        assert_eq!(settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(settings.soft_delete_days, 1);
        assert_eq!(settings.scan_budget_ms, default_scan_budget_ms());
        assert_eq!(settings.max_scan_depth, default_max_scan_depth());
        assert!(!migrate_settings(&mut settings));
    }

    #[test]
    fn new_users_default_to_recoverable_deletion() {
        // Cleanup goes to the recycle area by default; permanent deletion is
        // an explicit choice and survives migration once made on v3.
        assert!(AppSettings::default().soft_delete);

        let mut legacy_false = AppSettings {
            schema_version: 2,
            soft_delete: false,
            ..Default::default()
        };
        assert!(migrate_settings(&mut legacy_false));
        assert!(
            legacy_false.soft_delete,
            "pre-v3 false was the old default, not a choice"
        );

        let mut explicit_false = AppSettings {
            schema_version: 3,
            soft_delete: false,
            ..Default::default()
        };
        assert!(!migrate_settings(&mut explicit_false));
        assert!(
            !explicit_false.soft_delete,
            "a v3 explicit choice must be respected forever"
        );
    }

    #[test]
    fn custom_rules_reject_paths_and_duplicates() {
        let rules = parse_custom_rules("dist\nDIST\n# comment\n../etc\nnested/path\n");
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].normalized(), "dist");
    }

    #[test]
    fn custom_rules_accept_restricted_globs() {
        let rules = parse_custom_rules("__snapshots__\n*.log\nbuild-*");
        assert_eq!(rules.len(), 3);
        assert!(custom_glob_matches(&rules[0].normalized(), "__snapshots__"));
        assert!(custom_glob_matches(&rules[1].normalized(), "debug.log"));
        assert!(custom_glob_matches(&rules[2].normalized(), "build-debug"));
        assert!(!custom_glob_matches(&rules[1].normalized(), "debug.txt"));
        // Path separators and traversal stay refused even with wildcards.
        assert!(parse_custom_rules("**/node_modules\n..\nfoo?bar\n").len() == 1);
    }

    #[test]
    fn large_file_settings_default_and_migration() {
        let settings = AppSettings::default();
        assert_eq!(settings.large_file_threshold_mb, 100);
        assert_eq!(settings.large_file_max_count, 80);

        let mut legacy = AppSettings {
            schema_version: 1,
            large_file_threshold_mb: 0,
            large_file_max_count: 0,
            ..Default::default()
        };
        assert!(migrate_settings(&mut legacy));
        assert_eq!(legacy.large_file_threshold_mb, 100);
        assert_eq!(legacy.large_file_max_count, 80);
    }

    #[test]
    fn settings_without_soft_delete_fall_back_to_recoverable() {
        // Hand-edited or very old files may omit the key entirely.
        let json = r#"{
            "scan_paths": [],
            "expert_mode": false,
            "soft_delete_days": 7,
            "include_agent_heuristics": true,
            "auto_scan_weekly": false,
            "onboarding_done": false
        }"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert!(settings.soft_delete);
    }

    #[test]
    fn docker_data_directories_are_diagnostic_only() {
        // The Docker data root holds images and named volumes; deleting it
        // destroys user volumes, so it must never be offered for cleanup.
        // The rule table is per-OS: R082 on Windows, R135 elsewhere.
        #[cfg(target_os = "windows")]
        let ids = [RuleDescription::R082];
        #[cfg(not(target_os = "windows"))]
        let ids = [RuleDescription::R135];
        for id in ids {
            let rule = global_cache_rules()
                .iter()
                .find(|rule| rule.description == id)
                .unwrap_or_else(|| panic!("{} is missing from the global rules", id.id()));
            assert_eq!(rule.category, CleanupCategory::SystemAdvisor);
            assert_eq!(rule.risk, RiskLevel::Protected);
        }
    }

    #[test]
    fn exclude_paths_must_be_absolute_to_protect_anything() {
        // A relative exclusion compares against absolute scan items and can
        // never match, so the add action must refuse it.
        assert!(!exclude_path_is_usable(Path::new("cache")));
        #[cfg(target_os = "windows")]
        assert!(exclude_path_is_usable(Path::new("C:\\Users\\me\\cache")));
        #[cfg(not(target_os = "windows"))]
        assert!(exclude_path_is_usable(Path::new("/home/me/cache")));
    }

    #[test]
    fn legacy_settings_files_keep_their_exclusions_across_scope_introduction() {
        // Pre-scope files stored bare strings. They must keep protecting every
        // consumer, not silently become "no scopes" (which would un-protect a
        // tree the user explicitly excluded).
        let legacy = serde_json::json!({
            "scan_paths": [],
            "expert_mode": false,
            "soft_delete_days": 7,
            "include_agent_heuristics": true,
            "auto_scan_weekly": false,
            "onboarding_done": false,
            "exclude_paths": ["/home/me/cache"],
        });
        let text = serde_json::to_string(&legacy).unwrap();
        // The raw shape is what marks the file for a rewrite; the in-memory
        // value is already "all scopes" the moment it is parsed.
        assert!(excludes_use_legacy_shape(&text));
        let mut settings: AppSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(settings.exclude_paths.len(), 1);
        assert!(settings.exclude_paths[0].covers_all());
        assert!(!normalize_settings(&mut settings));
        assert!(settings.exclude_paths[0].covers_all());
        // Writing it back stores objects, so the next load is canonical.
        let saved = serde_json::to_string(&settings).unwrap();
        assert!(
            saved.contains(
                r#""path":"/home/me/cache","scopes":["cleanup","large_files","analysis"]"#
            )
        );
        assert!(!excludes_use_legacy_shape(&saved));
    }

    #[test]
    fn non_absolute_stored_excludes_are_reported() {
        let stored = vec![
            ExcludePath::all(PathBuf::from("cache")),
            ExcludePath::all(PathBuf::from("/home/me/models")),
            ExcludePath::all(PathBuf::from(".\\tmp")),
        ];
        #[cfg(target_os = "windows")]
        assert_eq!(
            non_absolute_excludes(&stored),
            vec![
                "cache".to_string(),
                "/home/me/models".to_string(),
                ".\\tmp".to_string()
            ]
        );
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            non_absolute_excludes(&stored),
            vec!["cache".to_string(), ".\\tmp".to_string()]
        );
    }

    #[test]
    fn policy_protected_subpaths_follow_the_rule_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".cache");
        std::fs::create_dir_all(root.join("huggingface")).unwrap();
        let rule = CleanupRule::project(
            ".cache",
            TechStack::Other,
            RiskLevel::Caution,
            CleanupCategory::GlobalCache,
            RuleDescription::R071,
        )
        .excluding(&["huggingface", "torch"]);
        let roots = [(&rule, root.clone())];

        // Only an existing excluded child is reported, and only for the rule root.
        assert_eq!(
            protected_subpaths_from(&roots, &root),
            vec![root.join("huggingface")]
        );
        assert!(protected_subpaths_from(&roots, &root.join("huggingface")).is_empty());
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn broad_cache_rules_declare_expensive_excludes() {
        // R071 on Windows, R174 elsewhere: both target `.cache` and must name
        // the same protected children.
        let broad = global_cache_rules()
            .iter()
            .find(|rule| rule.relative == ".cache")
            .expect("the broad .cache rule must exist on every platform");
        assert_eq!(
            broad.exclude_subpaths,
            &["huggingface", "torch", "ms-playwright"],
            "a broad cache rule must protect expensive children"
        );
    }

    #[test]
    fn project_rules_declare_no_exclude_subpaths() {
        // The execution-time gate maps a project rule to `project.join(relative)`,
        // which is wrong for prefix/marker rules (see `policy_protected_subpaths`).
        // Keeping project rules exclude-free means the gate cannot silently pass.
        for rule in project_rules() {
            assert!(
                rule.exclude_subpaths.is_empty(),
                "project rule {:?} declares excludes, but policy_protected_subpaths \
                 cannot resolve its item path; extend that lookup first",
                rule.description
            );
        }
    }

    #[test]
    fn settings_without_new_fields_still_deserialize() {
        let json = r#"{
            "scan_paths": ["/tmp/projects"],
            "expert_mode": false,
            "soft_delete": true,
            "soft_delete_days": 7,
            "include_agent_heuristics": true,
            "auto_scan_weekly": false,
            "onboarding_done": false
        }"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.schema_version, 0);
        assert!(settings.exclude_paths.is_empty());
        assert!(settings.custom_rules.is_empty());
        assert_eq!(settings.scan_budget_ms, default_scan_budget_ms());
    }

    /// The dry-run switch is gone. An old settings.json may still carry
    /// `"dry_run": true`; it must load without error and the field is simply
    /// ignored, so cleanup always runs for real. Round-tripping the parsed
    /// settings proves nothing reads it back.
    #[test]
    fn legacy_dry_run_field_is_ignored() {
        let json = r#"{
            "scan_paths": ["/tmp/projects"],
            "expert_mode": false,
            "soft_delete": true,
            "soft_delete_days": 7,
            "include_agent_heuristics": true,
            "auto_scan_weekly": false,
            "onboarding_done": false,
            "dry_run": true
        }"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert!(settings.soft_delete);
        let reserialized = serde_json::to_string(&settings).unwrap();
        assert!(
            !reserialized.contains("dry_run"),
            "the field is gone, so it must not be written back"
        );
    }

    #[test]
    fn ui_session_without_the_analysis_view_defaults_to_the_graphic() {
        let old = r#"{"scope_index":0,"safe_only":false,"search_query":"","page_index":9}"#;
        let session: UiSession = serde_json::from_str(old).unwrap();
        assert!(!session.analysis_view_chosen);
        assert_eq!(session.effective_analysis_view(), AnalysisViewMode::Graphic);
    }

    #[test]
    fn a_stored_list_without_a_choice_does_not_beat_the_default() {
        // Whole-session snapshots always wrote `analysis_view`, so a `list`
        // without `analysis_view_chosen` is a default value, not a decision.
        let old = r#"{"analysis_view":"list"}"#;
        let session: UiSession = serde_json::from_str(old).unwrap();
        assert!(!session.analysis_view_chosen);
        assert_eq!(session.effective_analysis_view(), AnalysisViewMode::Graphic);
    }

    #[test]
    fn ui_session_keeps_an_explicit_list_choice() {
        let json = r#"{"analysis_view":"list","analysis_view_chosen":true}"#;
        let session: UiSession = serde_json::from_str(json).unwrap();
        assert_eq!(session.effective_analysis_view(), AnalysisViewMode::List);
    }

    #[test]
    fn ui_session_round_trips_the_graphic_view() {
        let json = r#"{"analysis_view":"graphic","analysis_view_chosen":true}"#;
        let session: UiSession = serde_json::from_str(json).unwrap();
        assert_eq!(session.effective_analysis_view(), AnalysisViewMode::Graphic);
        let text = serde_json::to_string(&session).unwrap();
        assert!(text.contains(r#""analysis_view":"graphic""#));
        assert!(text.contains(r#""analysis_view_chosen":true"#));
    }

    #[test]
    fn ui_session_round_trips_both_view_fields() {
        let session = UiSession {
            analysis_view: AnalysisViewMode::List,
            analysis_view_chosen: true,
            ..UiSession::default()
        };
        let text = serde_json::to_string(&session).unwrap();
        let back: UiSession = serde_json::from_str(&text).unwrap();
        assert_eq!(back.analysis_view, AnalysisViewMode::List);
        assert!(back.analysis_view_chosen);
        assert_eq!(back.effective_analysis_view(), AnalysisViewMode::List);
    }
}

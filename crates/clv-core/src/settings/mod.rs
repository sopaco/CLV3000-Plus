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
pub use global_rules::global_cache_rules;
pub use markers::{agent_marker_files, agent_name_patterns, project_marker_files};
pub use project_rules::project_rules;
pub use rule::CleanupRule;

/// Bump whenever a field changes meaning. `load_settings` runs an explicit
/// migration instead of silently discarding the whole file on a parse error.
pub const SETTINGS_SCHEMA_VERSION: u32 = 2;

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
    /// Directory prefixes the scanner must never descend into.
    #[serde(default)]
    pub exclude_paths: Vec<PathBuf>,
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
    /// Report what a cleanup would remove without touching the filesystem.
    #[serde(default)]
    pub dry_run: bool,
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

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            scan_paths: default_scan_paths(),
            expert_mode: false,
            // Permanent deletion is the default: the tool's primary job is
            // reclaiming space now. Soft delete stays opt-in via settings.
            soft_delete: false,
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
            dry_run: false,
        }
    }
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
}

pub fn settings_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.config_dir().join("settings.json"))
}

fn ui_session_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.config_dir().join("ui_session.json"))
}

/// Crash logs, release logs and diagnostics exports live here.
pub fn diagnostics_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.data_local_dir().join("diagnostics"))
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
            if migrate_settings(&mut settings) {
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

fn migrate_settings(settings: &mut AppSettings) -> bool {
    if settings.schema_version >= SETTINGS_SCHEMA_VERSION {
        return false;
    }
    settings.schema_version = SETTINGS_SCHEMA_VERSION;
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
    settings
        .exclude_paths
        .retain(|path| !path.as_os_str().is_empty());
    true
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

pub fn save_settings(settings: &AppSettings) -> anyhow::Result<()> {
    let Some(path) = settings_path() else {
        anyhow::bail!("cannot resolve settings path");
    };
    let json = serde_json::to_string_pretty(settings)?;
    crate::cleanup::atomic_write(&path, &json)
}

pub fn trash_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.data_local_dir().join("trash"))
}

fn last_scan_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.config_dir().join("last_scan.json"))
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
    directories::ProjectDirs::from("com", "clv3000", "plus")
        .map(|d| d.config_dir().join("last_app_scan.json"))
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
    fn new_users_default_to_permanent_deletion() {
        // The tool's primary job is reclaiming space immediately; soft delete
        // is opt-in. Existing settings.json values are never overwritten by
        // this default (serde only fills in missing fields).
        assert!(!AppSettings::default().soft_delete);
        let stored: AppSettings = serde_json::from_str(
            r#"{"scan_paths":[],"soft_delete":true,"soft_delete_days":7,"expert_mode":false,"include_agent_heuristics":true,"auto_scan_weekly":false,"onboarding_done":false}"#,
        )
        .unwrap();
        assert!(stored.soft_delete, "migration must not flip a saved choice");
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
}

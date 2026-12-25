use crate::category::CleanupCategory;
use crate::installer_cache::{InstallerCacheSkipReason, InstallerCacheSummary};
use crate::messages::{AgentReasonPart, RuleDescription};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TechStack {
    Rust,
    NodeWeb,
    Android,
    Ios,
    Flutter,
    Kmp,
    Kotlin,
    Harmony,
    Java,
    Python,
    DotNet,
    Cpp,
    Go,
    Ruby,
    Php,
    Unity,
    Infra,
    Agent,
    System,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RiskLevel {
    Safe = 0,
    Caution = 1,
    Protected = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CleanupBucket {
    /// 各项目目录内的编译/构建临时文件，删后重新打开项目通常会再生成。
    ProjectBuildCache,
    /// npm、Cargo 等工具在用户目录下的共用下载缓存，删后需重新下载。
    SharedToolCache,
    /// 虚拟环境、工具链、项目依赖等，删后需重新安装或配置。
    DevEnvironment,
    /// Cursor / Claude 等 AI 工具的会话、缓存与试验项目相关文件。
    AiGenerated,
    /// 系统级缓存清理：逐应用缓存、浏览器白名单缓存、重建代价高的缓存与归档。
    SystemCache,
    /// 孤儿残留：应用中已不存在、但 ~/Library 下仍留有数据的条目。
    /// 由 `orphans` 扫描源产出，进入主清理视图；与 apps 页的 AppEntry 报告相互独立。
    OrphanResidue,
    /// 应用清理页专属：以应用为中心识别的本体与 Library 关联残留。
    /// 不进入主清理视图的过滤器，只在应用清理页展示。
    AppResidue,
    /// Windows Installer 缓存：`C:\Windows\Installer` 下已无产品/补丁引用的
    /// `.msi` / `.msp` 文件。独占一个过滤器，因为证据链（产品/补丁记录）与
    /// 普通系统缓存不同。
    InstallerCache,
    /// 空间分析页删除的目录。独立分桶：这些目录不是规则识别的缓存，
    /// 历史里必须如实标成「用户从空间分析中清理」。
    Analysis,
}

pub fn item_cleanup_bucket(item: &ScanItem) -> CleanupBucket {
    // The system-level scan sources own their bucket by category. Keeping this
    // ahead of the path heuristic makes Clean-page filter counts stable even
    // when a cache or residue path happens to contain an AI-tool marker.
    if matches!(
        item.category,
        CleanupCategory::SystemAppCache
            | CleanupCategory::BrowserCache
            | CleanupCategory::ExpensiveCache
            | CleanupCategory::OrphanResidue
            | CleanupCategory::InstallerCache
            | CleanupCategory::SystemAdvisor
            | CleanupCategory::AnalysisItem
    ) {
        return item.category.cleanup_bucket();
    }

    if item.stack == TechStack::Agent {
        return CleanupBucket::AiGenerated;
    }

    let path = item.path.to_string_lossy().to_lowercase();
    for marker in [
        ".claude",
        ".agents",
        ".cursor",
        ".codex",
        ".codebuddy",
        ".aider",
        ".copilot",
        ".windsurf",
        ".trae",
        ".opencode",
    ] {
        if path.contains(marker) {
            return CleanupBucket::AiGenerated;
        }
    }

    item.category.cleanup_bucket()
}

/// Item ids that should be selected by default after a scan (safe-risk only).
pub fn default_selected_item_ids(items: &[ScanItem]) -> HashSet<String> {
    items
        .iter()
        .filter(|i| i.risk == RiskLevel::Safe)
        .map(|i| i.id.clone())
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanItem {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub stack: TechStack,
    pub risk: RiskLevel,
    pub category: CleanupCategory,
    pub description: RuleDescription,
    pub project_root: Option<PathBuf>,
    pub last_modified: Option<DateTime<Utc>>,
}

impl ScanItem {
    pub fn size_human(&self) -> String {
        format_bytes(self.size_bytes)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProject {
    pub path: PathBuf,
    pub name: String,
    pub total_bytes: u64,
    pub stacks: Vec<TechStack>,
    pub last_modified: Option<DateTime<Utc>>,
    pub days_inactive: Option<i64>,
    pub reason_parts: Vec<AgentReasonPart>,
    pub items: Vec<ScanItem>,
}

impl AgentProject {
    pub fn size_human(&self) -> String {
        format_bytes(self.total_bytes)
    }
}

/// A path the scanner had to skip, together with the reason. Aggregated into
/// `ScanReport` so permission / IO failures are visible instead of silently
/// producing a smaller, still "successful" looking report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanError {
    pub path: PathBuf,
    pub kind: String,
    #[serde(default)]
    pub raw_os_error: Option<i32>,
}

/// Upper bound on the recorded `ScanReport::errors` list. Past this the scan
/// keeps going but stops recording, so every per-kind count derived from the
/// list is a lower bound (`ScanCoverage::errors_capped`).
pub const MAX_SCAN_ERRORS: usize = 200;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanReport {
    pub items: Vec<ScanItem>,
    pub agent_projects: Vec<AgentProject>,
    pub large_files: Vec<crate::large_files::LargeFileEntry>,
    pub scanned_at: Option<DateTime<Utc>>,
    pub scan_duration_ms: u64,
    pub roots_scanned: Vec<PathBuf>,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub sizes_truncated: bool,
    /// True when the global `scan_budget_ms` deadline stopped the scan early.
    /// Such a report is deliberately incomplete and must not be shown as a
    /// clean, finished scan.
    #[serde(default)]
    pub budget_exceeded: bool,
    /// Skipped paths and the reason they were skipped (capped by the scanner).
    #[serde(default)]
    pub errors: Vec<ScanError>,
    /// Paths skipped because they matched a user exclusion. Counted during the
    /// scan (`ScanContext`) and persisted so a reloaded report can still say
    /// "this is why the number looks small".
    #[serde(default)]
    pub excluded_hits: usize,
    /// The large-file threshold (MB) that actually produced `large_files`.
    /// Stored rather than read back from the settings: the user can change the
    /// threshold after a scan, and the page must not then label a 5 MB list with
    /// "> 100 MB". `None` on reports written before this field existed.
    #[serde(default)]
    pub large_file_threshold_mb: Option<u64>,
    /// Windows Installer cache outcome: how much was offered, how much was
    /// deliberately left alone, and why the source was skipped when it was.
    #[serde(default)]
    pub installer_cache: InstallerCacheSummary,
}

impl ScanReport {
    /// What this scan did **not** look at, aggregated from the recorded error
    /// reasons and the completion flags.
    ///
    /// Derived on purpose: every input already has a `#[serde(default)]`, so an
    /// older `last_scan.json` gets an honest (if sparse) coverage summary
    /// instead of failing to load. Per-kind counts are lower bounds once the
    /// error list hits [`MAX_SCAN_ERRORS`] (`ScanCoverage::errors_capped`).
    pub fn coverage(&self) -> ScanCoverage {
        let mut coverage = ScanCoverage {
            excluded: self.excluded_hits,
            errors_capped: self.errors.len() >= MAX_SCAN_ERRORS,
            installer_cache_skipped: self.installer_cache.skipped,
            budget_exceeded: self.budget_exceeded,
            sizes_truncated: self.sizes_truncated,
            cancelled: self.cancelled,
            ..Default::default()
        };
        for error in &self.errors {
            match error.kind.as_str() {
                // `inaccessible` is recorded before descending, so it is the
                // only kind that reliably means "permission denied".
                "inaccessible" => coverage.permission_denied += 1,
                "walkdir" | "read_dir" | "read_dir_entry" | "file_type" | "metadata" => {
                    coverage.read_errors += 1
                }
                _ => coverage.other_errors += 1,
            }
        }
        coverage
    }

    pub fn total_reclaimable(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.risk != RiskLevel::Protected)
            .map(|i| i.size_bytes)
            .sum()
    }

    pub fn total_reclaimable_human(&self) -> String {
        format_bytes(self.total_reclaimable())
    }

    pub fn safe_reclaimable(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.risk == RiskLevel::Safe)
            .map(|i| i.size_bytes)
            .sum()
    }

    pub fn safe_item_count(&self) -> usize {
        self.items
            .iter()
            .filter(|i| i.risk == RiskLevel::Safe)
            .count()
    }

    /// Bytes that need an explicit user decision (`RiskLevel::Caution`).
    /// Protected items are deliberately excluded from both halves: they are
    /// not offered for cleanup at all outside Expert Mode.
    pub fn caution_reclaimable(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.risk == RiskLevel::Caution)
            .map(|i| i.size_bytes)
            .sum()
    }

    pub fn caution_item_count(&self) -> usize {
        self.items
            .iter()
            .filter(|i| i.risk == RiskLevel::Caution)
            .count()
    }
}

/// Aggregated "what the scan skipped" summary derived from [`ScanReport`].
///
/// Kept free of UI copy: the app layer turns these counters into one sentence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanCoverage {
    /// Paths refused for permission reasons (`ScanError.kind == "inaccessible"`).
    pub permission_denied: usize,
    /// Walk errors: unreadable directories, entries and metadata.
    pub read_errors: usize,
    /// Error kinds this crate does not classify yet.
    pub other_errors: usize,
    /// True when the error list hit [`MAX_SCAN_ERRORS`]: all counts are lower
    /// bounds and the UI must say "at least".
    pub errors_capped: bool,
    /// Paths the user excluded, skipped by the scanner.
    pub excluded: usize,
    /// Why the installer-cache source contributed nothing, when it didn't.
    pub installer_cache_skipped: Option<InstallerCacheSkipReason>,
    pub budget_exceeded: bool,
    pub sizes_truncated: bool,
    pub cancelled: bool,
}

impl ScanCoverage {
    /// Recorded errors only (exclusions are a user decision, not a failure).
    pub fn recorded_errors(&self) -> usize {
        self.permission_denied + self.read_errors + self.other_errors
    }

    /// True when something actually went wrong or the report is deliberately
    /// partial: recorded errors, a hit time budget, truncated sizes or a
    /// cancelled scan.
    ///
    /// User-declared exclusions alone do not qualify — they are a choice, not a
    /// gap — but they are still reported whenever this is true. A skipped
    /// installer cache is likewise left to its own banner so the same news is
    /// not printed twice.
    pub fn has_omissions(&self) -> bool {
        self.recorded_errors() > 0 || self.budget_exceeded || self.sizes_truncated || self.cancelled
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanProgress {
    pub phase: String,
    pub current_path: Option<PathBuf>,
    pub items_found: usize,
    pub bytes_found: u64,
    /// Progress through the configured scan roots.
    pub roots_done: usize,
    pub roots_total: usize,
    /// Wall-clock time since the scan started, in milliseconds.
    pub elapsed_ms: u64,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_scan_report_deserializes_with_new_field_defaults() {
        // A last_scan.json written before budget/errors existed must still load.
        let json = r#"{
            "items": [],
            "agent_projects": [],
            "large_files": [],
            "scanned_at": null,
            "scan_duration_ms": 12,
            "roots_scanned": [],
            "cancelled": false,
            "sizes_truncated": false
        }"#;
        let report: ScanReport = serde_json::from_str(json).unwrap();
        assert!(!report.budget_exceeded);
        assert!(report.errors.is_empty());
        assert_eq!(report.excluded_hits, 0);
        assert!(!report.coverage().has_omissions());
    }

    #[test]
    fn coverage_groups_errors_and_flags_the_cap() {
        let error = |kind: &str| ScanError {
            path: PathBuf::from("/tmp/x"),
            kind: kind.to_string(),
            raw_os_error: None,
        };
        let report = ScanReport {
            errors: vec![
                error("inaccessible"),
                error("inaccessible"),
                error("read_dir"),
                error("walkdir"),
                error("metadata"),
                error("collector"),
            ],
            excluded_hits: 3,
            sizes_truncated: true,
            ..Default::default()
        };
        let coverage = report.coverage();
        assert_eq!(coverage.permission_denied, 2);
        assert_eq!(coverage.read_errors, 3);
        assert_eq!(coverage.other_errors, 1);
        assert_eq!(coverage.recorded_errors(), 6);
        assert_eq!(coverage.excluded, 3);
        assert!(coverage.sizes_truncated);
        assert!(!coverage.errors_capped);
        assert!(coverage.has_omissions());
    }

    #[test]
    fn coverage_marks_counts_as_lower_bounds_at_the_error_cap() {
        let report = ScanReport {
            errors: (0..MAX_SCAN_ERRORS)
                .map(|_| ScanError {
                    path: PathBuf::from("/tmp/x"),
                    kind: "inaccessible".to_string(),
                    raw_os_error: None,
                })
                .collect(),
            ..Default::default()
        };
        let coverage = report.coverage();
        assert!(coverage.errors_capped);
        assert_eq!(coverage.permission_denied, MAX_SCAN_ERRORS);
    }

    #[test]
    fn empty_coverage_reports_nothing_to_explain() {
        let coverage = ScanReport::default().coverage();
        assert!(!coverage.has_omissions());
        assert_eq!(coverage.recorded_errors(), 0);
        assert_eq!(coverage.installer_cache_skipped, None);
    }

    #[test]
    fn safe_and_caution_totals_exclude_protected() {
        let item = |risk, size| ScanItem {
            id: format!("{risk:?}-{size}"),
            path: PathBuf::from("C:/tmp/x"),
            name: "x".into(),
            size_bytes: size,
            stack: TechStack::Other,
            risk,
            category: CleanupCategory::TempFiles,
            description: RuleDescription::R016,
            project_root: None,
            last_modified: None,
        };
        let report = ScanReport {
            items: vec![
                item(RiskLevel::Safe, 10),
                item(RiskLevel::Caution, 100),
                item(RiskLevel::Protected, 1000),
            ],
            ..Default::default()
        };
        assert_eq!(report.safe_reclaimable(), 10);
        assert_eq!(report.safe_item_count(), 1);
        assert_eq!(report.caution_reclaimable(), 100);
        assert_eq!(report.caution_item_count(), 1);
        // The legacy aggregate still excludes protected items.
        assert_eq!(report.total_reclaimable(), 110);
    }

    #[test]
    fn scan_error_round_trips_with_os_code() {
        let report = ScanReport {
            errors: vec![ScanError {
                path: PathBuf::from("/private/var/cache"),
                kind: "read_dir".to_string(),
                raw_os_error: Some(13),
            }],
            budget_exceeded: true,
            ..Default::default()
        };
        let json = serde_json::to_string(&report).unwrap();
        let back: ScanReport = serde_json::from_str(&json).unwrap();
        assert!(back.budget_exceeded);
        assert_eq!(back.errors.len(), 1);
        assert_eq!(back.errors[0].raw_os_error, Some(13));
        assert_eq!(back.errors[0].kind, "read_dir");
    }
}

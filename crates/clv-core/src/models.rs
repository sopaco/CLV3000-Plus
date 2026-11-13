use crate::category::CleanupCategory;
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
}

impl ScanReport {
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
}

#[derive(Debug, Clone)]
pub struct ScanProgress {
    pub phase: String,
    pub current_path: Option<PathBuf>,
    pub items_found: usize,
    pub bytes_found: u64,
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

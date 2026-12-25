use crate::models::CleanupBucket;
use serde::{Deserialize, Serialize};

/// Typed cleanup item category — drives bucket classification and i18n keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupCategory {
    AgentCache,
    AgentSession,
    BuildCache,
    BuildDir,
    BuildOutput,
    BytecodeCache,
    CompileCache,
    Dependency,
    Dependencies,
    DependencyCache,
    EditorCache,
    GlobalCache,
    GradleCache,
    IntermediateOutput,
    LintCache,
    Logs,
    PluginCache,
    ProviderCache,
    SystemTemp,
    TempFiles,
    TestCache,
    TestEnv,
    TestOutput,
    ToolCache,
    Toolchain,
    TypeCheckCache,
    VirtualEnv,
    XcodeCache,
    /// Clean page: one entry per app under the user cache root, discovered by
    /// `system_caches` (mirrors rind's `AppCaches` category).
    SystemAppCache,
    /// Clean page: allow-listed cache folders inside a browser profile. The
    /// profile itself, cookies and local storage are never listed.
    BrowserCache,
    /// Clean page: expensive-to-rebuild caches and Xcode archives. Listed but
    /// never pre-selected (mirrors rind's `NeedsReview` category).
    ExpensiveCache,
    AppBinary,
    AppSupport,
    AppCache,
    AppPreference,
    AppContainer,
    AppGroupContainer,
    AppSavedState,
    AppWebData,
    AppLaunchItem,
    AppLog,
    StrayExecutable,
    OrphanResidue,
    /// Windows: `HKCU\Software\<vendor>` keys left behind (M2). Removed only
    /// after a `reg export` backup; `HKLM` counterparts are `Protected`.
    RegistryLeftover,
    /// Windows: Start Menu / Desktop `.lnk` shortcuts (M2).
    AppShortcut,
    /// Windows: cached `.msi` / `.msp` packages in `C:\Windows\Installer` that
    /// no installed product or patch references any more.
    InstallerCache,
    /// Advisory-only system items (hibernation file, page file, WinSxS, large
    /// files on the volume). They are surfaced for diagnosis and never
    /// deleted: `CleanupExecutor::validate_item` refuses this category even
    /// in Expert Mode, and `ScanReport` excludes them from reclaimable totals.
    SystemAdvisor,
    /// Space-analysis page: a folder the user picked from the drill-down list.
    /// Deleted through the same `CleanupExecutor` + per-volume recovery area as
    /// every other cleanup, so "restorable" still holds. Never part of the
    /// rule-driven scan report.
    AnalysisItem,
}

impl CleanupCategory {
    pub fn cleanup_bucket(self) -> CleanupBucket {
        match self {
            Self::AgentCache | Self::AgentSession => CleanupBucket::AiGenerated,
            Self::GlobalCache | Self::SystemTemp => CleanupBucket::SharedToolCache,
            Self::SystemAppCache
            | Self::BrowserCache
            | Self::ExpensiveCache
            | Self::SystemAdvisor => CleanupBucket::SystemCache,
            // Orphan residue is a first-class Clean-page bucket; the apps
            // view keeps its own AppEntry report untouched.
            Self::OrphanResidue => CleanupBucket::OrphanResidue,
            // Space-analysis deletions are audited under their own bucket so
            // the history never files a user-picked folder under "build cache".
            Self::AnalysisItem => CleanupBucket::Analysis,
            // Windows Installer cache: its own bucket because the evidence
            // (product/patch records) and the review story differ from
            // ordinary system caches.
            Self::InstallerCache => CleanupBucket::InstallerCache,
            Self::Toolchain
            | Self::VirtualEnv
            | Self::TestEnv
            | Self::Dependencies
            | Self::Dependency
            | Self::DependencyCache
            | Self::ProviderCache => CleanupBucket::DevEnvironment,
            Self::CompileCache
            | Self::BuildCache
            | Self::BuildOutput
            | Self::BytecodeCache
            | Self::IntermediateOutput
            | Self::XcodeCache
            | Self::BuildDir
            | Self::TestCache
            | Self::ToolCache
            | Self::TestOutput
            | Self::LintCache
            | Self::TypeCheckCache
            | Self::GradleCache
            | Self::PluginCache
            | Self::EditorCache
            | Self::TempFiles
            | Self::Logs => CleanupBucket::ProjectBuildCache,
            // App-uninstaller categories never appear in the rule-driven scan;
            // they only materialize inside the apps view's own report.
            Self::AppBinary
            | Self::AppSupport
            | Self::AppCache
            | Self::AppPreference
            | Self::AppContainer
            | Self::AppGroupContainer
            | Self::AppSavedState
            | Self::AppWebData
            | Self::AppLaunchItem
            | Self::AppLog
            | Self::StrayExecutable
            | Self::RegistryLeftover
            | Self::AppShortcut => CleanupBucket::AppResidue,
        }
    }
}

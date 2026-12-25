use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, TechStack};
use crate::settings::rule::CleanupRule;
use std::sync::LazyLock;

/// Expensive-to-rebuild children of the broad `~/.cache` rule.
///
/// Deleting `~/.cache` whole would take these with it, and they cost real time
/// and bandwidth to fetch again. The rule is therefore not offered while any of
/// them exists; the dedicated rules (huggingface / torch) or system-cache
/// discovery handle them instead. Paths are relative to the rule root.
///
/// Only the macOS/Windows tables carry a whole-`.cache` rule; the Linux table
/// deliberately omits it, so the constant is unused there.
#[cfg(any(target_os = "windows", target_os = "macos"))]
const BROAD_CACHE_PROTECTED_SUBPATHS: &[&str] = &["huggingface", "torch", "ms-playwright"];

pub fn global_cache_rules() -> &'static [CleanupRule] {
    #[cfg(target_os = "windows")]
    {
        static RULES: LazyLock<Vec<CleanupRule>> = LazyLock::new(|| {
            vec![
                // --- Rust / Python toolchains ---
                CleanupRule::global(
                    ".cargo/registry/cache",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R060,
                ),
                CleanupRule::global(
                    ".cargo/git",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R061,
                ),
                CleanupRule::global(
                    ".cargo/registry/index",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R062,
                ),
                CleanupRule::global(
                    ".rustup/toolchains",
                    TechStack::Rust,
                    RiskLevel::Protected,
                    CleanupCategory::Toolchain,
                    RuleDescription::R063,
                ),
                CleanupRule::global(
                    ".pyenv/versions",
                    TechStack::Python,
                    RiskLevel::Protected,
                    CleanupCategory::Toolchain,
                    RuleDescription::R064,
                ),
                // --- Node / Web ---
                CleanupRule::global(
                    "$LOCALAPPDATA/npm-cache/_cacache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R065,
                ),
                CleanupRule::global(
                    ".npm/_cacache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R066,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/pnpm/store",
                    TechStack::NodeWeb,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R067,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Yarn/Cache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R068,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/bun/install/cache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R069,
                ),
                CleanupRule::global(
                    ".bun/install/cache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R070,
                ),
                CleanupRule::global(
                    ".cache",
                    TechStack::NodeWeb,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R071,
                )
                .excluding(BROAD_CACHE_PROTECTED_SUBPATHS),
                // --- Java / Android / .NET / Flutter ---
                CleanupRule::global(
                    ".gradle/caches",
                    TechStack::Android,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R072,
                ),
                CleanupRule::global(
                    ".gradle/wrapper/dists",
                    TechStack::Android,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R073,
                ),
                CleanupRule::global(
                    ".m2/repository",
                    TechStack::Java,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R074,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/uv/cache",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R075,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/pip/Cache",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R076,
                ),
                CleanupRule::global(
                    ".nuget/packages",
                    TechStack::DotNet,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R077,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Pub/Cache",
                    TechStack::Flutter,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R078,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Microsoft/MSBuild",
                    TechStack::DotNet,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R079,
                ),
                // --- Go / Docker ---
                CleanupRule::global(
                    "$LOCALAPPDATA/go-build",
                    TechStack::Go,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R080,
                ),
                CleanupRule::global(
                    "go/pkg/mod",
                    TechStack::Go,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R081,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Docker",
                    TechStack::Other,
                    // Docker's data root holds images and named volumes. Those
                    // are user data, not rebuildable cache: deleting them
                    // destroys volumes. Diagnostic only, like the volume
                    // advisor, so it stays visible but can never be cleaned
                    // here. Use `docker system prune` instead.
                    RiskLevel::Protected,
                    CleanupCategory::SystemAdvisor,
                    RuleDescription::R082,
                ),
                // --- IDE / Editor ---
                CleanupRule::global(
                    "$APPDATA/Code/Cache",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R083,
                ),
                CleanupRule::global(
                    "$APPDATA/Code/CachedData",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R084,
                ),
                CleanupRule::global(
                    "$APPDATA/Code/CachedExtensionVSIXs",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R085,
                ),
                CleanupRule::global(
                    "$APPDATA/Cursor/Cache",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R086,
                ),
                CleanupRule::global(
                    "$APPDATA/Cursor/CachedData",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R087,
                ),
                CleanupRule::global(
                    "$APPDATA/Cursor/logs",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R088,
                ),
                CleanupRule::global(
                    "$APPDATA/Windsurf/Cache",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R089,
                ),
                CleanupRule::global(
                    "$APPDATA/Windsurf/CachedData",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R090,
                ),
                CleanupRule::global(
                    "$APPDATA/Trae/Cache",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R091,
                ),
                CleanupRule::global(
                    "$APPDATA/Trae/CachedData",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R092,
                ),
                CleanupRule::global(
                    "$APPDATA/Trae/logs",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R093,
                ),
                CleanupRule::global(
                    "$APPDATA/Trae CN/Cache",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R094,
                ),
                CleanupRule::global(
                    "$APPDATA/Trae CN/CachedData",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R095,
                ),
                CleanupRule::global(
                    "$APPDATA/Trae CN/logs",
                    TechStack::Agent,
                    RiskLevel::Safe,
                    CleanupCategory::AgentCache,
                    RuleDescription::R096,
                ),
                // --- Windows system temp / junk ---
                CleanupRule::global(
                    "$TEMP",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R097,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Temp",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R098,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/CrashDumps",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R099,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/D3DSCache",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R100,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Microsoft/Windows/INetCache",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R101,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Microsoft/Windows/DeliveryOptimization/Cache",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R102,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Microsoft/Windows/Explorer",
                    TechStack::System,
                    RiskLevel::Caution,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R103,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Google/Chrome/User Data/Default/Cache",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R138,
                ),
                CleanupRule::global(
                    "$LOCALAPPDATA/Microsoft/Edge/User Data/Default/Cache",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R139,
                ),
                // --- Application auto-updater caches ---
                CleanupRule::global(
                    "$LOCALAPPDATA/@genieworkbuddy-desktop-updater",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R217,
                ),
            ]
        });
        RULES.as_slice()
    }
    #[cfg(target_os = "macos")]
    {
        static RULES: LazyLock<Vec<CleanupRule>> = LazyLock::new(|| {
            vec![
                CleanupRule::global(
                    ".cargo/registry/cache",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R060,
                ),
                CleanupRule::global(
                    ".cargo/git",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R061,
                ),
                CleanupRule::global(
                    ".rustup/toolchains",
                    TechStack::Rust,
                    RiskLevel::Protected,
                    CleanupCategory::Toolchain,
                    RuleDescription::R063,
                ),
                CleanupRule::global(
                    ".pyenv/versions",
                    TechStack::Python,
                    RiskLevel::Protected,
                    CleanupCategory::Toolchain,
                    RuleDescription::R064,
                ),
                CleanupRule::global(
                    ".npm/_cacache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R065,
                ),
                CleanupRule::global(
                    "Library/Caches/pnpm",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R104,
                ),
                CleanupRule::global(
                    "Library/Caches/Yarn",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R068,
                ),
                CleanupRule::global(
                    ".bun/install/cache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R070,
                ),
                CleanupRule::global(
                    "Library/Caches/Homebrew",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R134,
                ),
                CleanupRule::global(
                    "Library/Containers/com.docker.docker/Data",
                    TechStack::System,
                    // VM disk image plus named volumes: user data, not cache.
                    RiskLevel::Protected,
                    CleanupCategory::SystemAdvisor,
                    RuleDescription::R135,
                ),
                CleanupRule::global(
                    "/var/lib/docker",
                    TechStack::System,
                    // Images and named volumes live here; deletion destroys
                    // volumes. Diagnostic only; use `docker system prune`.
                    RiskLevel::Protected,
                    CleanupCategory::SystemAdvisor,
                    RuleDescription::R135,
                ),
                CleanupRule::global(
                    "Library/Developer/Xcode/DerivedData",
                    TechStack::Ios,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R105,
                ),
                CleanupRule::global(
                    ".gradle/caches",
                    TechStack::Android,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R072,
                ),
                CleanupRule::global(
                    "Library/Caches/uv",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R075,
                ),
                CleanupRule::global(
                    ".cache/uv",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R075,
                ),
                // Model/dataset caches are rebuildable but expensive to fetch
                // again, so they are listed as Caution and never pre-selected.
                CleanupRule::global(
                    ".cache/huggingface",
                    TechStack::Python,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R192,
                ),
                CleanupRule::global(
                    ".cache/torch",
                    TechStack::Python,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R193,
                ),
                CleanupRule::global(
                    "Library/Caches/pypoetry",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R194,
                ),
                CleanupRule::global(
                    ".cache/pypoetry",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R194,
                ),
                CleanupRule::global(
                    "Library/Caches/pip",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R076,
                ),
                CleanupRule::global(
                    ".nuget/packages",
                    TechStack::DotNet,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R077,
                ),
                CleanupRule::global(
                    ".pub-cache",
                    TechStack::Flutter,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R078,
                ),
                CleanupRule::global(
                    "Library/Logs",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::Logs,
                    RuleDescription::R136,
                ),
                CleanupRule::global(
                    "Library/Caches/com.apple.Safari",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R137,
                ),
                CleanupRule::global(
                    "Library/Caches/Google/Chrome",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R138,
                ),
                CleanupRule::global(
                    "Library/Caches/com.microsoft.Edge",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R139,
                ),
                CleanupRule::global(
                    "Library/Caches/Firefox",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R140,
                ),
                // --- macOS VS Code caches (Windows already has R083-085) ---
                CleanupRule::global(
                    "Library/Application Support/Code/Cache",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R083,
                ),
                CleanupRule::global(
                    "Library/Application Support/Code/CachedData",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R084,
                ),
                CleanupRule::global(
                    "Library/Application Support/Code/CachedExtensionVSIXs",
                    TechStack::Other,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R085,
                ),
                CleanupRule::global(
                    ".cargo/registry/index",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R062,
                ),
                // Gradle Wrapper distributions are pruned at `.gradle` inside
                // project trees, so this belongs to the global cache table.
                CleanupRule::global(
                    ".gradle/wrapper/dists",
                    TechStack::Android,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R170,
                ),
                // Java/Kotlin Maven repository: already present on Windows,
                // but the macOS branch had no equivalent.
                CleanupRule::global(
                    ".m2/repository",
                    TechStack::Java,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R074,
                ),
                CleanupRule::global(
                    "Library/Caches/CocoaPods",
                    TechStack::Ios,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R209,
                ),
                CleanupRule::global(
                    ".composer/cache",
                    TechStack::Php,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R210,
                ),
                CleanupRule::global(
                    ".ohpm/cache",
                    TechStack::Harmony,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R211,
                ),
                CleanupRule::global(
                    ".npm/_logs",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::Logs,
                    RuleDescription::R171,
                ),
                CleanupRule::global(
                    "Library/Caches/npm",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R172,
                ),
                CleanupRule::global(
                    "Library/pnpm/store",
                    TechStack::NodeWeb,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R173,
                ),
                // Broad by nature: listed but never pre-selected. It is also
                // withheld while an expensive child (huggingface / torch /
                // ms-playwright) exists, because a whole-directory delete
                // cannot spare it.
                CleanupRule::global(
                    ".cache",
                    TechStack::Other,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R174,
                )
                .excluding(BROAD_CACHE_PROTECTED_SUBPATHS),
            ]
        });
        RULES.as_slice()
    }
    // Linux keeps user data and caches in XDG directories, so the macOS
    // `Library/...` table cannot be reused. The `~/.cache` entries mirror the
    // fixed cache families, while the broad whole-`~/.cache` rule is
    // deliberately omitted: `system_caches` enumerates its children one by
    // one instead of offering a single unsafe target.
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        static RULES: LazyLock<Vec<CleanupRule>> = LazyLock::new(|| {
            vec![
                // --- Rust / Python toolchains ---
                CleanupRule::global(
                    ".cargo/registry/cache",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R060,
                ),
                CleanupRule::global(
                    ".cargo/git",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R061,
                ),
                CleanupRule::global(
                    ".cargo/registry/index",
                    TechStack::Rust,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R062,
                ),
                CleanupRule::global(
                    ".rustup/toolchains",
                    TechStack::Rust,
                    RiskLevel::Protected,
                    CleanupCategory::Toolchain,
                    RuleDescription::R063,
                ),
                CleanupRule::global(
                    ".pyenv/versions",
                    TechStack::Python,
                    RiskLevel::Protected,
                    CleanupCategory::Toolchain,
                    RuleDescription::R064,
                ),
                // --- Node / Web ---
                CleanupRule::global(
                    ".npm/_cacache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R065,
                ),
                CleanupRule::global(
                    ".npm/_logs",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::Logs,
                    RuleDescription::R171,
                ),
                CleanupRule::global(
                    ".bun/install/cache",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R070,
                ),
                CleanupRule::global(
                    ".cache/yarn",
                    TechStack::NodeWeb,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R068,
                ),
                CleanupRule::global(
                    ".local/share/pnpm/store",
                    TechStack::NodeWeb,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R225,
                ),
                // --- Java / Android / .NET / Flutter ---
                CleanupRule::global(
                    ".gradle/caches",
                    TechStack::Android,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R072,
                ),
                CleanupRule::global(
                    ".gradle/wrapper/dists",
                    TechStack::Android,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R170,
                ),
                CleanupRule::global(
                    ".m2/repository",
                    TechStack::Java,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R074,
                ),
                CleanupRule::global(
                    ".nuget/packages",
                    TechStack::DotNet,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R077,
                ),
                CleanupRule::global(
                    ".pub-cache",
                    TechStack::Flutter,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R078,
                ),
                // --- Python caches under the XDG cache root ---
                CleanupRule::global(
                    ".cache/uv",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R075,
                ),
                CleanupRule::global(
                    ".cache/pip",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R076,
                ),
                CleanupRule::global(
                    ".cache/pypoetry",
                    TechStack::Python,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R194,
                ),
                CleanupRule::global(
                    ".cache/huggingface",
                    TechStack::Python,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R192,
                ),
                CleanupRule::global(
                    ".cache/torch",
                    TechStack::Python,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R193,
                ),
                // --- Go / PHP / Harmony ---
                CleanupRule::global(
                    ".cache/go-build",
                    TechStack::Go,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R080,
                ),
                CleanupRule::global(
                    "go/pkg/mod",
                    TechStack::Go,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R081,
                ),
                CleanupRule::global(
                    ".composer/cache",
                    TechStack::Php,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R210,
                ),
                CleanupRule::global(
                    ".ohpm/cache",
                    TechStack::Harmony,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R211,
                ),
                // --- Desktop / tool download caches ---
                CleanupRule::global(
                    ".cache/thumbnails",
                    TechStack::System,
                    RiskLevel::Safe,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R222,
                ),
                CleanupRule::global(
                    ".cache/ms-playwright",
                    TechStack::NodeWeb,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R223,
                ),
                CleanupRule::global(
                    ".cache/electron",
                    TechStack::Other,
                    RiskLevel::Caution,
                    CleanupCategory::GlobalCache,
                    RuleDescription::R224,
                ),
                // The scanner replaces this whole-tree item with per-child
                // hotspots (`temp_hotspots`), so `/tmp` itself is never a
                // single cleanup target.
                CleanupRule::global(
                    "$TEMP",
                    TechStack::System,
                    RiskLevel::Caution,
                    CleanupCategory::SystemTemp,
                    RuleDescription::R221,
                ),
                // Docker's data root holds images and named volumes. Those are
                // user data, not cache, so it is listed as Protected and only
                // for diagnosis; `docker system prune` is the supported path.
                CleanupRule::global(
                    "/var/lib/docker",
                    TechStack::System,
                    RiskLevel::Protected,
                    CleanupCategory::SystemAdvisor,
                    RuleDescription::R135,
                ),
            ]
        });
        RULES.as_slice()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_global_rule_is_marked_global_and_has_a_path() {
        let rules = global_cache_rules();
        assert!(!rules.is_empty());
        assert!(rules.iter().all(|r| r.global && !r.relative.is_empty()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_global_rules_include_vscode_and_new_cache_families() {
        let paths: Vec<&str> = global_cache_rules().iter().map(|r| r.relative).collect();
        for expected in [
            "Library/Application Support/Code/Cache",
            "Library/Application Support/Code/CachedData",
            "Library/Application Support/Code/CachedExtensionVSIXs",
            ".cargo/registry/index",
            ".gradle/wrapper/dists",
            ".npm/_logs",
            "Library/Caches/npm",
            "Library/pnpm/store",
            ".cache",
            ".cache/huggingface",
            ".cache/torch",
            "Library/Caches/pypoetry",
            ".cache/pypoetry",
            ".m2/repository",
            "Library/Caches/CocoaPods",
            ".composer/cache",
            ".ohpm/cache",
        ] {
            assert!(
                paths.contains(&expected),
                "missing macOS global rule: {expected}"
            );
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    #[test]
    fn linux_global_rules_use_xdg_cache_layout() {
        let paths: Vec<&str> = global_cache_rules().iter().map(|r| r.relative).collect();
        for expected in [
            ".cache/pip",
            ".cache/uv",
            ".cache/pypoetry",
            ".cache/huggingface",
            ".cache/torch",
            ".cache/go-build",
            ".cache/thumbnails",
            ".cache/yarn",
            ".local/share/pnpm/store",
            ".m2/repository",
            ".gradle/wrapper/dists",
            "$TEMP",
        ] {
            assert!(
                paths.contains(&expected),
                "missing Linux global rule: {expected}"
            );
        }
        // The macOS layout must not leak into the Linux table: a broad
        // `Library/Caches` path would never resolve on this host.
        assert!(!paths.iter().any(|p| p.starts_with("Library/")));
        // `~/.cache` is enumerated child by child, not as one target.
        assert!(!paths.contains(&".cache"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_global_rules_keep_expected_minimum_count() {
        // Windows already carries the VS Code, browser and system-temp families.
        assert!(global_cache_rules().len() >= 40);
    }
}

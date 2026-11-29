//! System-level cache discovery for the Clean page.
//!
//! The rule table already covers fixed package-manager caches (`npm`, `cargo`,
//! `uv`, `pip`, `Homebrew`, Xcode `DerivedData`, …). What it cannot express is
//! *"one entry per app"* or *"only these cache folders inside a browser
//! profile"*. This module borrows rind's `cleanup.rs` classification:
//!
//! * `AppCaches` — the first-level children of the user cache root, minus
//!   Apple-owned names and names already claimed by the rule table.
//! * `BrowserCaches` — **allow-listed cache folder names only**. A browser
//!   profile itself, `Cookies`, `Local Storage`, `Extensions` and
//!   `places.sqlite` are never listed.
//! * `NeedsReview` — expensive-to-rebuild caches and Xcode archives. Rind
//!   deliberately puts these in their own category rather than leaving them
//!   unchecked inside "app caches", because that would break the promise that
//!   everything in the safe category is safe to select. Here the equivalent
//!   is [`CleanupCategory::ExpensiveCache`] + [`RiskLevel::Caution`].
//!
//! Safety rules carried over: never follow a symlinked search location, never
//! write `0` or guess a size, and never pre-select an entry whose last write
//! cannot be determined. `RiskLevel` already plays the role of rind's
//! `suggested` boolean: `Safe` is pre-selected by the app, `Caution` is not.
//!
//! The output is a flat `Vec<ScanItem>` so it flows through the existing
//! `CleanupExecutor` recycle-area pipeline. `Scanner` de-duplicates it against
//! the rule-driven items through `seen_paths` and `drop_nested_items`.

use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, ScanItem, TechStack};
use crate::scanner::{
    MIN_SCAN_ITEM_BYTES, dir_size, is_symlink_or_unreadable, latest_change_bounded,
};
use crate::settings::{global_cache_rules, is_protected_system_path};
use chrono::{DateTime, Utc};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Chromium-family cache folder names. Matching is case-insensitive and exact —
/// anything else inside a profile is user data, not a cache.
const CHROMIUM_CACHE_NAMES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "GPUPersistentCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GrShaderCache",
    "GraphiteDawnCache",
    "ShaderCache",
    "component_crx_cache",
];

const FIREFOX_CACHE_NAMES: &[&str] = &["cache2", "startupCache"];

/// Lower-case prefixes. Rebuilding these is expensive (IDE indexes, language
/// servers, browser drivers, downloaded toolchains), so they are listed for
/// review but never pre-selected.
const EXPENSIVE_CACHE_NAMES: &[&str] = &[
    "jetbrains",
    "jdtls",
    "dotslash",
    "vscode-cpptools",
    "clangd",
    "coursier",
    "lima",
    "colima",
    "ms-playwright",
    "gradle",
    "cocoapods",
    "go-build",
    "huggingface",
];

/// Mirrors rind's "still written" demotion: a cache written this recently may
/// belong to a running app, so it is listed but not pre-selected.
const RECENT_WRITE_DAYS: i64 = 7;
const MAX_DIR_ENTRIES: usize = 500;
const CHANGE_DEPTH: usize = 3;
const CHANGE_ENTRIES: usize = 2_000;
/// Whole-source time budget, mirroring rind's `size_budget`. Each size probe
/// is bounded, but hundreds of app caches still need a global ceiling.
const SCAN_BUDGET: Duration = Duration::from_secs(20);

struct BrowserRoot {
    path: PathBuf,
    firefox: bool,
}

/// Discover app caches, browser caches and expensive-to-rebuild caches.
///
/// `now` is injected for deterministic tests; production passes `Utc::now()`.
pub fn discover_system_caches(
    home: &Path,
    cancel: &AtomicBool,
    now: DateTime<Utc>,
) -> Vec<ScanItem> {
    let mut items = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let claimed = claimed_cache_children();
    let deadline = Instant::now() + SCAN_BUDGET;
    let expired = |c: &AtomicBool| c.load(Ordering::Relaxed) || Instant::now() >= deadline;

    // 1. Per-app caches: one item per first-level child of the cache root.
    if let Some(root) = cache_root(home) {
        if !is_symlink_or_unreadable(&root) {
            if let Ok(read) = std::fs::read_dir(&root) {
                for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
                    if expired(cancel) {
                        return items;
                    }
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('.')
                        || is_apple_name(&name)
                        || claimed.contains(&name.to_ascii_lowercase())
                    {
                        continue;
                    }
                    let path = entry.path();
                    if !path.is_dir() || is_symlink_or_unreadable(&path) {
                        continue;
                    }
                    if is_expensive_cache_name(&name) {
                        push_item(
                            &mut items,
                            &mut seen,
                            path,
                            name,
                            CleanupCategory::ExpensiveCache,
                            RiskLevel::Caution,
                            RuleDescription::R157,
                            cancel,
                        );
                    } else {
                        let modified = latest_change_bounded(&path, CHANGE_DEPTH, CHANGE_ENTRIES);
                        let risk = if recently_written(modified, now) {
                            RiskLevel::Caution
                        } else {
                            RiskLevel::Safe
                        };
                        push_item(
                            &mut items,
                            &mut seen,
                            path,
                            name,
                            CleanupCategory::SystemAppCache,
                            risk,
                            RuleDescription::R155,
                            cancel,
                        );
                    }
                }
            }
        }
    }

    // 2. Browser caches: the root plus each profile are "places"; only
    //    allow-listed cache folder names inside a place become items.
    for browser in browser_roots(home) {
        if expired(cancel) {
            return items;
        }
        if is_symlink_or_unreadable(&browser.path) {
            continue;
        }
        let mut places = vec![browser.path.clone()];
        if let Ok(read) = std::fs::read_dir(&browser.path) {
            for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.')
                    || is_cache_name(&name, browser.firefox)
                    || is_symlink_or_unreadable(&entry.path())
                    || !entry.path().is_dir()
                {
                    continue;
                }
                places.push(entry.path());
            }
        }
        for place in places {
            if is_symlink_or_unreadable(&place) {
                continue;
            }
            let Ok(read) = std::fs::read_dir(&place) else {
                continue;
            };
            for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
                let name = entry.file_name().to_string_lossy().to_string();
                if !is_cache_name(&name, browser.firefox) {
                    continue;
                }
                let path = entry.path();
                if !path.is_dir() || is_symlink_or_unreadable(&path) {
                    continue;
                }
                push_item(
                    &mut items,
                    &mut seen,
                    path,
                    name,
                    CleanupCategory::BrowserCache,
                    RiskLevel::Safe,
                    RuleDescription::R156,
                    cancel,
                );
            }
        }
    }

    // 3a. Xcode archives / device-support folders: one item per archive or
    //     OS version, never the folder itself.
    for folder in review_children_folders(home) {
        if is_symlink_or_unreadable(&folder) {
            continue;
        }
        let Ok(read) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
            let path = entry.path();
            if !path.is_dir() || is_symlink_or_unreadable(&path) {
                continue;
            }
            push_item(
                &mut items,
                &mut seen,
                path.clone(),
                entry.file_name().to_string_lossy().to_string(),
                CleanupCategory::ExpensiveCache,
                RiskLevel::Caution,
                RuleDescription::R157,
                cancel,
            );
        }
    }

    // 3b. Whole-download caches that are expensive to rebuild.
    for path in review_whole_paths(home) {
        if expired(cancel) {
            return items;
        }
        if !path.is_dir() || is_symlink_or_unreadable(&path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        push_item(
            &mut items,
            &mut seen,
            path,
            name,
            CleanupCategory::ExpensiveCache,
            RiskLevel::Caution,
            RuleDescription::R157,
            cancel,
        );
    }

    items.sort_by(|a, b| a.path.cmp(&b.path));
    items
}

#[allow(clippy::too_many_arguments)]
fn push_item(
    items: &mut Vec<ScanItem>,
    seen: &mut HashSet<PathBuf>,
    path: PathBuf,
    name: String,
    category: CleanupCategory,
    risk: RiskLevel,
    description: RuleDescription,
    cancel: &AtomicBool,
) {
    if is_protected_system_path(&path) || !seen.insert(path.clone()) {
        return;
    }
    let (size, _truncated) = dir_size(&path, cancel);
    if size < MIN_SCAN_ITEM_BYTES {
        return;
    }
    items.push(ScanItem {
        id: Uuid::new_v4().to_string(),
        path: path.clone(),
        name,
        size_bytes: size,
        stack: TechStack::System,
        risk,
        category,
        description,
        project_root: None,
        last_modified: latest_change_bounded(&path, CHANGE_DEPTH, CHANGE_ENTRIES),
    });
}

fn is_cache_name(name: &str, firefox: bool) -> bool {
    let names = if firefox {
        FIREFOX_CACHE_NAMES
    } else {
        CHROMIUM_CACHE_NAMES
    };
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

fn is_apple_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("com.apple.")
        || lower.starts_with("group.com.apple.")
        || lower.starts_with("apple.")
}

fn is_expensive_cache_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    EXPENSIVE_CACHE_NAMES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn recently_written(modified: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    match modified {
        // Unknown is never treated as old: do not pre-select it.
        None => true,
        Some(at) => now.signed_duration_since(at).num_days() < RECENT_WRITE_DAYS,
    }
}

/// First-level cache names already covered by a fixed global rule. Listing
/// them again would either duplicate the item or be pruned as a nested child.
fn claimed_cache_children() -> HashSet<String> {
    let mut out = HashSet::new();
    for rule in global_cache_rules() {
        if let Some(rest) = rule.relative.strip_prefix("Library/Caches/") {
            if let Some(first) = rest.split('/').next() {
                if !first.is_empty() {
                    out.insert(first.to_ascii_lowercase());
                }
            }
        }
    }
    out
}

// ── Platform path tables ──────────────────────────────────────────────────────

#[cfg(target_os = "windows")]
fn cache_root(_home: &Path) -> Option<PathBuf> {
    // %LOCALAPPDATA% mixes caches with profiles and credentials; listing its
    // children by name would be unsafe. The browser allow-list below covers
    // the Windows locations we can name precisely.
    None
}

#[cfg(not(target_os = "windows"))]
fn cache_root(home: &Path) -> Option<PathBuf> {
    Some(home.join("Library/Caches"))
}

#[cfg(target_os = "macos")]
fn browser_roots(home: &Path) -> Vec<BrowserRoot> {
    // Only `Application Support` roots are used. Cache-side browser roots are
    // already claimed by fixed rules as whole directories; their descendants
    // would be pruned by `drop_nested_items`.
    let support = home.join("Library/Application Support");
    [
        (support.join("Google/Chrome"), false),
        (support.join("Microsoft Edge"), false),
        (support.join("BraveSoftware/Brave-Browser"), false),
        (support.join("Arc/User Data"), false),
        (support.join("Firefox/Profiles"), true),
    ]
    .into_iter()
    .map(|(path, firefox)| BrowserRoot { path, firefox })
    .collect()
}

#[cfg(target_os = "windows")]
fn browser_roots(_home: &Path) -> Vec<BrowserRoot> {
    let mut out = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        out.push(BrowserRoot {
            path: local.join("Google/Chrome/User Data"),
            firefox: false,
        });
        out.push(BrowserRoot {
            path: local.join("Microsoft/Edge/User Data"),
            firefox: false,
        });
        out.push(BrowserRoot {
            path: local.join("BraveSoftware/Brave-Browser/User Data"),
            firefox: false,
        });
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        out.push(BrowserRoot {
            path: roaming.join("Mozilla/Firefox/Profiles"),
            firefox: true,
        });
    }
    out
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn browser_roots(home: &Path) -> Vec<BrowserRoot> {
    vec![
        BrowserRoot {
            path: home.join(".config/google-chrome"),
            firefox: false,
        },
        BrowserRoot {
            path: home.join(".config/chromium"),
            firefox: false,
        },
        BrowserRoot {
            path: home.join(".cache/mozilla/firefox"),
            firefox: true,
        },
    ]
}

#[cfg(target_os = "windows")]
fn review_children_folders(_home: &Path) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(target_os = "windows"))]
fn review_children_folders(home: &Path) -> Vec<PathBuf> {
    let xcode = home.join("Library/Developer/Xcode");
    [
        "Archives",
        "iOS DeviceSupport",
        "watchOS DeviceSupport",
        "tvOS DeviceSupport",
        "visionOS DeviceSupport",
    ]
    .iter()
    .map(|dir| xcode.join(dir))
    .collect()
}

fn review_whole_paths(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".m2/repository"),
        home.join("go/pkg/mod"),
        home.join(".cache/huggingface"),
    ]
}

// The fixtures below assume the macOS/Linux `~/Library` layout. Windows uses a
// deliberately different root table (`cache_root` returns `None` and
// `browser_roots` reads `%LOCALAPPDATA%`), so these assertions cannot apply
// there; keep them on the targets whose layout they describe.
#[cfg(all(test, not(target_os = "windows")))]
mod tests {
    use super::*;
    use chrono::Duration;

    fn cache_dir(home: &Path, relative: &str, bytes: usize) -> PathBuf {
        let path = home.join(relative);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("data.bin"), "x".repeat(bytes)).unwrap();
        path
    }

    const SIZE: usize = 2 * 1024 * 1024;

    #[cfg(target_os = "macos")]
    #[test]
    fn browser_scan_lists_only_allow_listed_cache_folders() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let profile = home.join("Library/Application Support/Google/Chrome/Default");
        let cache = cache_dir(
            home,
            "Library/Application Support/Google/Chrome/Default/Cache",
            SIZE,
        );
        std::fs::create_dir_all(profile.join("Local Storage")).unwrap();
        std::fs::write(profile.join("Local Storage/data.bin"), "x".repeat(SIZE)).unwrap();
        std::fs::create_dir_all(profile.join("Cookies")).unwrap();
        std::fs::write(profile.join("Cookies/data.bin"), "x".repeat(SIZE)).unwrap();

        let items = discover_system_caches(home, &AtomicBool::new(false), Utc::now());
        let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
        assert!(paths.contains(&cache), "cache missing: {paths:?}");
        assert!(
            !paths
                .iter()
                .any(|p| p.to_string_lossy().contains("Local Storage")
                    || p.to_string_lossy().contains("Cookies")),
            "profile data must never be listed: {paths:?}"
        );
        assert!(
            items
                .iter()
                .filter(|i| i.category == CleanupCategory::BrowserCache)
                .all(|i| i.risk == RiskLevel::Safe)
        );
    }

    #[test]
    fn app_caches_skip_apple_and_rule_claimed_names() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        cache_dir(home, "Library/Caches/com.apple.Safari", SIZE);
        cache_dir(home, "Library/Caches/Homebrew", SIZE); // claimed by a fixed rule
        let kept = cache_dir(home, "Library/Caches/com.example.editor", SIZE);

        // Look 200 days ahead so a freshly written cache is not "recent".
        let now = Utc::now() + Duration::days(200);
        let items = discover_system_caches(home, &AtomicBool::new(false), now);
        let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
        assert!(paths.contains(&kept), "expected app cache: {paths:?}");
        assert!(!paths.iter().any(|p| p.to_string_lossy().contains("Safari")));
        assert!(
            !paths
                .iter()
                .any(|p| p.to_string_lossy().contains("Homebrew"))
        );
        let item = items.iter().find(|i| i.path == kept).unwrap();
        assert_eq!(item.category, CleanupCategory::SystemAppCache);
        assert_eq!(item.risk, RiskLevel::Safe);
    }

    #[test]
    fn expensive_and_recently_written_caches_are_not_pre_selected() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        cache_dir(home, "Library/Caches/JetBrains", SIZE);
        cache_dir(home, "Library/Caches/com.example.fresh", SIZE);

        let items = discover_system_caches(home, &AtomicBool::new(false), Utc::now());
        let expensive = items
            .iter()
            .find(|i| i.name == "JetBrains")
            .expect("JetBrains cache should be listed");
        assert_eq!(expensive.category, CleanupCategory::ExpensiveCache);
        assert_eq!(expensive.risk, RiskLevel::Caution);
        let fresh = items
            .iter()
            .find(|i| i.name == "com.example.fresh")
            .unwrap();
        assert_eq!(fresh.risk, RiskLevel::Caution);
    }

    #[test]
    fn xcode_archives_are_listed_per_archive_and_never_preselected() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        cache_dir(
            home,
            "Library/Developer/Xcode/Archives/MyApp.xcarchive",
            SIZE,
        );
        let items = discover_system_caches(home, &AtomicBool::new(false), Utc::now());
        let archive = items
            .iter()
            .find(|i| i.name == "MyApp.xcarchive")
            .expect("archive should be listed");
        assert_eq!(archive.category, CleanupCategory::ExpensiveCache);
        assert_eq!(archive.risk, RiskLevel::Caution);
        assert!(!items.iter().any(|i| i.name == "Archives"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_cache_root_is_not_followed() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let elsewhere = temp.path().join("elsewhere");
        cache_dir(&elsewhere, "com.example.editor", SIZE);
        std::fs::create_dir_all(home.join("Library")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, home.join("Library/Caches")).unwrap();

        let items = discover_system_caches(home, &AtomicBool::new(false), Utc::now());
        assert!(
            !items.iter().any(|i| i.name == "com.example.editor"),
            "symlinked cache root must be skipped: {items:?}"
        );
    }
}

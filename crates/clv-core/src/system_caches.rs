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
    let claimed = claimed_cache_children(home);
    let deadline = Instant::now() + SCAN_BUDGET;
    let expired = |c: &AtomicBool| c.load(Ordering::Relaxed) || Instant::now() >= deadline;

    // 1. Per-app caches: one item per first-level child of the cache root.
    if let Some(root) = cache_root(home)
        && !is_symlink_or_unreadable(&root)
        && let Ok(read) = std::fs::read_dir(&root)
    {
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
fn claimed_cache_children(home: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let root = cache_root(home);
    // macOS keeps caches under `~/Library/Caches`, Linux under `~/.cache` or a
    // custom `$XDG_CACHE_HOME`. Only a rule anchored at the *active* root can
    // claim a name; otherwise a custom XDG root would silently lose entries.
    let roots = [
        ("Library/Caches/", home.join("Library/Caches")),
        (".cache/", home.join(".cache")),
    ];
    for rule in global_cache_rules() {
        for (prefix, base) in &roots {
            if root.as_ref() != Some(base) {
                continue;
            }
            if let Some(rest) = rule.relative.strip_prefix(*prefix)
                && let Some(first) = rest.split('/').next()
                && !first.is_empty()
            {
                out.insert(first.to_ascii_lowercase());
            }
        }
    }
    // Browser cache roots are enumerated with an allow-list by `browser_roots`.
    // Without this they would also surface as one whole app-cache item.
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    for name in [
        "google-chrome",
        "chromium",
        "microsoft-edge",
        "bravesoftware",
        "mozilla",
    ] {
        out.insert(name.to_string());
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

#[cfg(target_os = "macos")]
fn cache_root(home: &Path) -> Option<PathBuf> {
    Some(home.join("Library/Caches"))
}

/// XDG cache root. `XDG_CACHE_HOME` is an absolute override; the spec's
/// default is `~/.cache`.
///
/// Inside a Flatpak sandbox `XDG_CACHE_HOME` points at the app's *private*
/// cache directory, so the user's real caches — the whole point of this app —
/// are only reachable through `HOST_XDG_CACHE_HOME`, which Flatpak exports
/// when the sandbox is granted access to them.
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn cache_root(home: &Path) -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    Some(
        absolute("HOST_XDG_CACHE_HOME")
            .or_else(|| absolute("XDG_CACHE_HOME"))
            .unwrap_or_else(|| home.join(".cache")),
    )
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
    // Chromium-family caches live under `~/.cache/<vendor>`, not inside the
    // `~/.config` profile directory, so the cache-side roots are what the
    // allow-list below must inspect. Firefox profiles carry `cache2` under
    // `~/.cache/mozilla/firefox`.
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".cache"));
    vec![
        BrowserRoot {
            path: cache.join("google-chrome"),
            firefox: false,
        },
        BrowserRoot {
            path: cache.join("chromium"),
            firefox: false,
        },
        BrowserRoot {
            path: cache.join("microsoft-edge"),
            firefox: false,
        },
        BrowserRoot {
            path: cache.join("BraveSoftware/Brave-Browser"),
            firefox: false,
        },
        BrowserRoot {
            path: cache.join("mozilla/firefox"),
            firefox: true,
        },
    ]
}

#[cfg(target_os = "windows")]
fn review_children_folders(_home: &Path) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(target_os = "macos")]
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

/// Linux has no Xcode archives; expensive rebuildable caches are already
/// covered by the per-app `ExpensiveCache` classification.
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn review_children_folders(_home: &Path) -> Vec<PathBuf> {
    Vec::new()
}

fn review_whole_paths(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".m2/repository"),
        home.join("go/pkg/mod"),
        home.join(".cache/huggingface"),
    ]
}

// The fixtures below assume the macOS (`~/Library/Caches`) or Linux
// (`$XDG_CACHE_HOME` / `~/.cache`) layout. Windows uses a deliberately
// different root table (`cache_root` returns `None` and `browser_roots` reads
// `%LOCALAPPDATA%`), so these assertions cannot apply there.
#[cfg(all(test, not(target_os = "windows")))]
mod tests {
    use super::*;
    use chrono::Duration;

    const SIZE: usize = 2 * 1024 * 1024;

    /// Relative cache root, or `None` when `XDG_CACHE_HOME` points outside the
    /// temporary home (the test must not write there).
    fn cache_root_rel(home: &Path) -> Option<PathBuf> {
        let root = cache_root(home)?;
        root.strip_prefix(home).ok().map(Path::to_path_buf)
    }

    fn cache_dir(home: &Path, relative: impl AsRef<Path>, bytes: usize) -> PathBuf {
        let path = home.join(relative);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("data.bin"), "x".repeat(bytes)).unwrap();
        path
    }

    fn big_file(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        std::fs::write(path.join("data.bin"), "x".repeat(SIZE)).unwrap();
    }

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
        big_file(&profile.join("Local Storage"));
        big_file(&profile.join("Cookies"));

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

    /// Linux stores Chromium-family caches under `~/.cache/<vendor>`, so the
    /// cache-side roots must be scanned through the same allow-list.
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    #[test]
    fn linux_browser_caches_are_allow_listed_under_the_cache_root() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let Some(root_rel) = cache_root_rel(home) else {
            return;
        };
        let browser_root = home.join(&root_rel).join("google-chrome");
        let profile = browser_root.join("Default");
        let cache = cache_dir(home, root_rel.join("google-chrome/Default/Cache"), SIZE);
        big_file(&profile.join("Local Storage"));
        big_file(&profile.join("Cookies"));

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
        // The browser root is claimed by `browser_roots`, not listed whole.
        assert!(
            !items
                .iter()
                .any(|i| i.path == browser_root && i.category == CleanupCategory::SystemAppCache),
            "browser root must not be a whole app-cache item: {paths:?}"
        );
    }

    #[test]
    fn app_caches_skip_apple_and_rule_claimed_names() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let Some(root) = cache_root_rel(home) else {
            return;
        };
        cache_dir(home, root.join("com.apple.Safari"), SIZE);
        // A fixed rule already claims this name; the per-app pass must not
        // list it a second time.
        #[cfg(target_os = "macos")]
        let claimed = "Homebrew";
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let claimed = "uv";
        cache_dir(home, root.join(claimed), SIZE);
        let kept = cache_dir(home, root.join("com.example.editor"), SIZE);

        // Look 200 days ahead so a freshly written cache is not "recent".
        let now = Utc::now() + Duration::days(200);
        let items = discover_system_caches(home, &AtomicBool::new(false), now);
        let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
        assert!(paths.contains(&kept), "expected app cache: {paths:?}");
        assert!(!paths.iter().any(|p| p.to_string_lossy().contains("Safari")));
        assert!(
            !paths.iter().any(|p| p.ends_with(claimed)),
            "rule-claimed cache must not be listed again: {paths:?}"
        );
        let item = items.iter().find(|i| i.path == kept).unwrap();
        assert_eq!(item.category, CleanupCategory::SystemAppCache);
        assert_eq!(item.risk, RiskLevel::Safe);
    }

    #[test]
    fn expensive_and_recently_written_caches_are_not_pre_selected() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let Some(root) = cache_root_rel(home) else {
            return;
        };
        cache_dir(home, root.join("JetBrains"), SIZE);
        cache_dir(home, root.join("com.example.fresh"), SIZE);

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

    #[cfg(target_os = "macos")]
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
        let Some(root_rel) = cache_root_rel(home) else {
            return;
        };
        let elsewhere = temp.path().join("elsewhere");
        cache_dir(&elsewhere, "com.example.editor", SIZE);
        let root = home.join(&root_rel);
        if let Some(parent) = root.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::os::unix::fs::symlink(&elsewhere, &root).unwrap();

        let items = discover_system_caches(home, &AtomicBool::new(false), Utc::now());
        assert!(
            !items.iter().any(|i| i.name == "com.example.editor"),
            "symlinked cache root must be skipped: {items:?}"
        );
    }
}

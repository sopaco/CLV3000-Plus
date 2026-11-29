//! Conservative orphan-residue discovery for the Clean page.
//!
//! Borrowed from rind (`crates/rind-core/src/orphans.rs`) is the rule that
//! matters most: **owners wide in, evidence strict out**. A false positive is
//! worse than a miss because the user trashes a whole leftover group, so we
//! enumerate every plausible owner first (installed app bundles, non-app
//! bundles such as input methods and preference panes, live launchd labels),
//! and only then report candidates. Apps sitting in the Trash are explicitly
//! not owners — "drag the app to the Trash, then scan for orphans" is the most
//! common way this feature is used.
//!
//! Deliberate differences from rind, to keep this module self-contained:
//! * No Spotlight / `codesign` / Homebrew cask lookup. Missing an owner would
//!   create a false positive, so we compensate with two extra gates: the
//!   candidate's **vendor must have no installed app at all**, and the entry
//!   must be untouched for [`ORPHAN_STALE_DAYS`] (90 days, strictly stronger
//!   than rind's 7-day "still written" demotion).
//! * Candidates come from all the usual Library slots, but a bundle id is
//!   only reported when at least one of its entries sits in a GUI-app-only
//!   slot (Containers / Group Containers / Saved State / WebKit / …). That is
//!   rind's corroboration rule: CLI tools and SDKs also write bundle-id-named
//!   folders under Application Support / Caches / HTTPStorages, so those alone
//!   are not evidence that a GUI app used to exist.
//! * Ordinary folder names are never reported. Only a syntactically valid
//!   reverse-domain bundle id is a signal. This is the single biggest
//!   difference from the apps view's existing orphan heuristic, which reports
//!   any unmatched name above the size/age gates.
//! * Confidence is not modelled: every result is [`RiskLevel::Caution`], which
//!   the app already maps to "listed, never pre-selected".
//!
//! The result is a flat `Vec<ScanItem>` so it flows through the existing
//! [`crate::cleanup::CleanupExecutor`] recycle-area pipeline. The apps view
//! keeps its own `AppScanReport`; the two reports are independent by design.

use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, ScanItem, TechStack};
use crate::scanner::{
    MIN_SCAN_ITEM_BYTES, dir_size, is_symlink_or_unreadable, latest_change_bounded,
};
use crate::settings::is_protected_system_path;
use chrono::{DateTime, Utc};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Use the same 1 MB floor as the rule-driven scanner. The apps view uses
/// 10 MB, but here every item is already `Caution` and never pre-selected, so
/// a smaller residue is still worth listing (rind lists unknown-size items
/// too, it just does not suggest them).
pub const ORPHAN_MIN_BYTES: u64 = MIN_SCAN_ITEM_BYTES;
/// Apps on external drives may come back; the grace period absorbs that.
pub const ORPHAN_STALE_DAYS: i64 = 90;

/// `(slot, app_only)`. `app_only` slots are the corroboration evidence: only
/// GUI apps leave data there. The rest are candidates but never evidence on
/// their own — a CLI tool or SDK writes bundle-id-named folders in them too.
const ORPHAN_SLOTS: &[(&str, bool)] = &[
    ("Containers", true),
    ("Group Containers", true),
    ("Saved Application State", true),
    ("Application Scripts", true),
    ("WebKit", true),
    ("Cookies", true),
    ("Application Support", false),
    ("Caches", false),
    ("HTTPStorages", false),
    ("Logs", false),
];

struct OrphanCandidate {
    path: PathBuf,
    name: String,
    id: String,
    modified: DateTime<Utc>,
    size: u64,
    app_only: bool,
}

/// Bundles that own Library data without being an `.app` (rind's BUNDLE_DIRS).
const BUNDLE_DIRS: &[&str] = &[
    "PreferencePanes",
    "Input Methods",
    "QuickLook",
    "Screen Savers",
    "Spotlight",
    "Internet Plug-Ins",
    "Services",
    "Extensions",
    "Audio Plug-Ins",
    "JavaVirtualMachines",
    "SecurityAgentPlugins",
];

/// Shared / system-owned identifiers that must never be called orphans.
/// Most of these are frameworks, SDK caches or updater services used by many
/// apps at once, so "no app matches" says nothing about whether they are dead.
const NEVER_ORPHANS: &[&str] = &[
    "com.apple",
    "group.com.apple",
    "is.workflow.",
    "org.cups.",
    "com.vix.",
    "com.openssh.",
    "org.openbsd.",
    "org.swift.",
    "org.llvm.",
    "org.sparkle-project.",
    "com.github.electron",
    "com.crashlytics.",
    "io.fabric.",
    "com.plausiblelabs.",
    "com.hockeyapp.",
    "io.sentry",
];

const MAX_DIR_ENTRIES: usize = 500;
const CHANGE_DEPTH: usize = 3;
const CHANGE_ENTRIES: usize = 2_000;
/// Whole-source time budget. Size measurement is bounded per directory but a
/// machine with hundreds of containers must not stall a scan indefinitely.
const SCAN_BUDGET: Duration = Duration::from_secs(20);

/// Standard app roots. `default_app_roots` is kept separate from the scan
/// entry point so tests can inject a temp directory instead of reading the
/// machine's real `/Applications`.
pub fn default_app_roots(home: &Path) -> Vec<PathBuf> {
    vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        home.join("Applications"),
        // Enumerated only so the Trash filter can prove it owns nothing.
        home.join(".Trash"),
    ]
}

/// Find residue of apps that are no longer installed.
///
/// `now` is injected so the staleness gate can be tested without rewriting
/// filesystem timestamps; production callers pass `Utc::now()`.
pub fn discover_orphan_residue(
    home: &Path,
    app_roots: &[PathBuf],
    cancel: &AtomicBool,
    now: DateTime<Utc>,
) -> Vec<ScanItem> {
    let owners = collect_owners(home, app_roots, cancel);
    // No owner evidence at all means we cannot decide anything is unowned.
    // rind marks the report `degraded`; declining to report is the safer
    // equivalent here.
    if owners.is_empty() {
        return Vec::new();
    }
    let owned = owned_prefixes(&owners);
    let live_vendors: HashSet<String> = owners.iter().filter_map(|id| vendor_of(id)).collect();

    let library = home.join("Library");
    if is_symlink_or_unreadable(&library) {
        return Vec::new();
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut candidates: Vec<OrphanCandidate> = Vec::new();
    let deadline = Instant::now() + SCAN_BUDGET;

    for &(slot, app_only) in ORPHAN_SLOTS {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            break;
        }
        let slot_dir = library.join(slot);
        // Never follow a symlinked search location into somewhere else.
        if is_symlink_or_unreadable(&slot_dir) {
            continue;
        }
        let Ok(read) = std::fs::read_dir(&slot_dir) else {
            continue;
        };
        for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
            if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
                break;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Some(id) = bundle_id_of(&name) else {
                continue;
            };
            if is_never_orphan(&id) || has_owner(&id, &owned) {
                continue;
            }
            let Some(vendor) = vendor_of(&id) else {
                continue;
            };
            // Without Spotlight we may have missed an app on another volume.
            // Refusing to report a whole vendor that still has any installed
            // app keeps that blind spot from turning into a false positive.
            if live_vendors.contains(&vendor) {
                continue;
            }

            let path = entry.path();
            if is_symlink_or_unreadable(&path)
                || is_protected_system_path(&path)
                || !seen.insert(path.clone())
            {
                continue;
            }
            let Some(modified) = latest_change_bounded(&path, CHANGE_DEPTH, CHANGE_ENTRIES) else {
                // Unreadable or too large to bound: rind reports "unknown" and
                // never suggests it. We simply leave it out.
                continue;
            };
            if now.signed_duration_since(modified).num_days() < ORPHAN_STALE_DAYS {
                continue;
            }
            let (size, _truncated) = dir_size(&path, cancel);
            if size < ORPHAN_MIN_BYTES {
                continue;
            }

            candidates.push(OrphanCandidate {
                path,
                name,
                id,
                modified,
                size,
                app_only,
            });
        }
    }

    // Corroboration: report a bundle id only when the same id appears in a
    // GUI-app-only slot. Otherwise a `com.foo.bar` folder in Caches might
    // just be a CLI tool that is still installed under a different name.
    let corroborated: HashSet<String> = candidates
        .iter()
        .filter(|c| c.app_only)
        .map(|c| c.id.clone())
        .collect();

    let mut items: Vec<ScanItem> = candidates
        .into_iter()
        .filter(|c| corroborated.contains(&c.id))
        .map(|c| ScanItem {
            id: Uuid::new_v4().to_string(),
            path: c.path,
            name: c.name,
            size_bytes: c.size,
            stack: TechStack::Other,
            risk: RiskLevel::Caution,
            category: CleanupCategory::OrphanResidue,
            description: RuleDescription::R158,
            project_root: None,
            last_modified: Some(c.modified),
        })
        .collect();

    items.sort_by(|a, b| a.path.cmp(&b.path));
    items
}

// ── Owner enumeration ─────────────────────────────────────────────────────────

fn collect_owners(home: &Path, app_roots: &[PathBuf], cancel: &AtomicBool) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut roots: Vec<(PathBuf, usize)> = app_roots.iter().map(|r| (r.clone(), 1)).collect();
    for dir in BUNDLE_DIRS {
        roots.push((home.join("Library").join(dir), 0));
    }
    for (root, depth) in roots {
        if cancel.load(Ordering::Relaxed) || is_in_trash(&root) {
            continue;
        }
        collect_bundle_ids(&root, depth, cancel, &mut ids);
    }

    // A still-labelled launchd job owns its data even if the bundle is gone.
    for base in [
        home.join("Library/LaunchAgents"),
        PathBuf::from("/Library/LaunchAgents"),
        PathBuf::from("/Library/LaunchDaemons"),
    ] {
        if let Ok(read) = std::fs::read_dir(&base) {
            for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
                let name = entry.file_name().to_string_lossy().to_string();
                if let Some(stem) = name.strip_suffix(".plist") {
                    if let Some(id) = bundle_id_of(stem) {
                        ids.insert(id);
                    }
                }
            }
        }
    }
    ids
}

fn collect_bundle_ids(dir: &Path, depth: usize, cancel: &AtomicBool, ids: &mut HashSet<String>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let path = entry.path();
        if is_in_trash(&path) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if is_bundle_dir(&path) {
            for plist in [path.join("Contents/Info.plist"), path.join("Info.plist")] {
                let Ok(value) = plist::Value::from_file(&plist) else {
                    continue;
                };
                if let Some(id) = value
                    .as_dictionary()
                    .and_then(|d| d.get("CFBundleIdentifier"))
                    .and_then(|v| v.as_string())
                {
                    ids.insert(id.trim().to_ascii_lowercase());
                    break;
                }
            }
        } else if depth > 0 && meta.is_dir() {
            collect_bundle_ids(&path, depth - 1, cancel, ids);
        }
    }
}

fn is_bundle_dir(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    [
        ".app",
        ".appex",
        ".bundle",
        ".plugin",
        ".prefPane",
        ".framework",
        ".xpc",
        ".qlgenerator",
        ".saver",
        ".imkplugin",
    ]
    .iter()
    .any(|suffix| name.ends_with(suffix))
}

fn is_in_trash(path: &Path) -> bool {
    path.components().any(|c| {
        let part = c.as_os_str().to_string_lossy();
        part.eq_ignore_ascii_case(".Trash") || part.eq_ignore_ascii_case(".Trashes")
    })
}

// ── Name / identity helpers ───────────────────────────────────────────────────

/// A syntactically valid reverse-domain bundle id, normalised to lowercase.
/// Ordinary folder names ("SomeTool", "Old Project") are deliberately rejected.
fn bundle_id_of(name: &str) -> Option<String> {
    let mut s = name;
    for prefix in ["group.", "groups.", "systemgroup."] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
        }
    }
    if let Some(stem) = s.strip_suffix(".plist") {
        s = stem;
    }
    // Sandbox containers are often prefixed with a 10-character Team ID.
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() > 3
        && parts[0].len() == 10
        && parts[0].chars().all(|c| c.is_ascii_alphanumeric())
    {
        s = &s[parts[0].len() + 1..];
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() < 3 {
        return None;
    }
    let first = parts[0];
    if !(2..=6).contains(&first.len()) || !first.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    if parts[1].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if parts.iter().any(|part| {
        part.is_empty()
            || !part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }) {
        return None;
    }
    Some(s.to_ascii_lowercase())
}

fn vendor_of(id: &str) -> Option<String> {
    let mut parts = id.split('.');
    Some(format!("{}.{}", parts.next()?, parts.next()?).to_ascii_lowercase())
}

/// All dotted parents with at least three segments. `com.acme.app.helper`
/// owns `com.acme.app`, and `com.acme.app` owns `com.acme.app.helper`.
fn owned_prefixes(owners: &HashSet<String>) -> HashSet<String> {
    let mut out = HashSet::new();
    for id in owners {
        let parts: Vec<&str> = id.split('.').collect();
        for n in 3..=parts.len() {
            out.insert(parts[..n].join("."));
        }
    }
    out
}

fn has_owner(id: &str, owned: &HashSet<String>) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    (3..=parts.len()).any(|n| owned.contains(&parts[..n].join(".")))
}

fn is_never_orphan(id: &str) -> bool {
    NEVER_ORPHANS.iter().any(|p| id.starts_with(p)) || id.contains(".com.apple.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use std::sync::atomic::AtomicBool;

    fn write_bundle(root: &Path, file_name: &str, bundle_id: &str) {
        let plist_dir = root.join(file_name).join("Contents");
        std::fs::create_dir_all(&plist_dir).unwrap();
        std::fs::write(
            plist_dir.join("Info.plist"),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\"><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{bundle_id}</string></dict></plist>"
            ),
        )
        .unwrap();
    }

    fn residue(home: &Path, slot: &str, name: &str, bytes: usize) -> PathBuf {
        let path = home.join("Library").join(slot).join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("data.bin"), "x".repeat(bytes)).unwrap();
        path
    }

    fn app_roots(home: &Path) -> Vec<PathBuf> {
        vec![home.join("Applications"), home.join(".Trash")]
    }

    fn scan(home: &Path) -> Vec<ScanItem> {
        // Files are written "now"; looking 200 days ahead makes them stale.
        let now = Utc::now() + Duration::days(200);
        discover_orphan_residue(home, &app_roots(home), &AtomicBool::new(false), now)
    }

    #[test]
    fn only_unclaimed_bundle_ids_are_reported() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(
            &home.join("Applications"),
            "StillHere.app",
            "com.acme.alive",
        );
        let gone = residue(
            home,
            "Containers",
            "com.gonevendor.product",
            11 * 1024 * 1024,
        );
        residue(home, "Containers", "SomeRandomFolder", 11 * 1024 * 1024);
        residue(home, "Containers", "com.acme.old", 11 * 1024 * 1024);

        let items = scan(home);
        let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
        assert_eq!(paths, vec![gone], "got: {paths:?}");
        assert!(items.iter().all(|i| i.risk == RiskLevel::Caution));
        assert!(
            items
                .iter()
                .all(|i| i.category == CleanupCategory::OrphanResidue)
        );
    }

    #[test]
    fn installed_app_owns_its_container() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(&home.join("Applications"), "Alive.app", "com.vendor.alive");
        residue(home, "Containers", "com.vendor.alive", 11 * 1024 * 1024);
        residue(
            home,
            "Containers",
            "com.vendor.alive.helper",
            11 * 1024 * 1024,
        );
        assert!(scan(home).is_empty());
    }

    #[test]
    fn apple_and_shared_sdk_names_are_never_orphans() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(&home.join("Applications"), "Keeper.app", "org.other.keeper");
        residue(home, "Containers", "com.apple.Safari", 11 * 1024 * 1024);
        residue(
            home,
            "Containers",
            "org.sparkle-project.DownloadManager",
            11 * 1024 * 1024,
        );
        assert!(scan(home).is_empty());
    }

    #[test]
    fn small_entries_are_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(&home.join("Applications"), "Keeper.app", "org.other.keeper");
        residue(home, "Containers", "com.gone.small", 1024);
        assert!(scan(home).is_empty());
    }

    #[test]
    fn recently_written_entries_are_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(&home.join("Applications"), "Keeper.app", "org.other.keeper");
        residue(home, "Containers", "com.gone.fresh", 11 * 1024 * 1024);
        // Only 10 days have passed; the 90-day gate must not report it.
        let now = Utc::now() + Duration::days(10);
        assert!(
            discover_orphan_residue(home, &app_roots(home), &AtomicBool::new(false), now)
                .is_empty()
        );
    }

    #[test]
    fn an_app_in_the_trash_does_not_own_its_residue() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(&home.join(".Trash"), "Removed.app", "com.removed.product");
        write_bundle(&home.join("Applications"), "Keeper.app", "org.other.keeper");
        let gone = residue(home, "Containers", "com.removed.product", 11 * 1024 * 1024);
        let items = scan(home);
        assert_eq!(items.len(), 1, "got: {items:?}");
        assert_eq!(items[0].path, gone);
    }

    #[test]
    fn launchd_label_still_owns_its_data() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let agents = home.join("Library/LaunchAgents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("com.service.agent.plist"), "x").unwrap();
        residue(home, "Containers", "com.service.agent", 11 * 1024 * 1024);
        assert!(scan(home).is_empty());
    }

    #[test]
    fn a_cache_only_name_needs_gui_slot_corroboration() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        write_bundle(&home.join("Applications"), "Keeper.app", "org.other.keeper");
        residue(home, "Caches", "com.gone.onlycache", 2 * 1024 * 1024);
        // A CLI tool could have written this; no GUI-app evidence yet.
        assert!(scan(home).is_empty());

        residue(home, "Containers", "com.gone.onlycache", 2 * 1024 * 1024);
        // Now the group has corroboration, so both entries are listed.
        let items = scan(home);
        assert_eq!(items.len(), 2, "got: {items:?}");
        assert!(items.iter().all(|i| i.risk == RiskLevel::Caution));
    }

    #[test]
    fn bundle_id_parser_rejects_ordinary_names() {
        assert_eq!(
            bundle_id_of("com.example.editor"),
            Some("com.example.editor".to_string())
        );
        assert_eq!(
            bundle_id_of("group.com.example.editor.plist"),
            Some("com.example.editor".to_string())
        );
        assert_eq!(bundle_id_of("SomeTool"), None);
        assert_eq!(bundle_id_of("com.123.editor"), None);
        assert_eq!(bundle_id_of("com.example"), None);
    }
}

//! Windows orphan-residue discovery for the Clean page.
//!
//! This is the Windows counterpart of [`crate::orphans`]. The macOS module
//! proves an app is gone from bundle ids and `~/Library` slots; Windows has
//! neither, so the equivalent evidence comes from the registry:
//!
//! * **Owners (wide in):** every record under the three uninstall keys
//!   (`HKLM`, `HKLM\WOW6432Node`, `HKCU`). Anything the registry still calls
//!   installed is treated as alive, including its publisher and install
//!   folder name. Missing an owner is what produces false positives.
//! * **Death evidence (strict out):** a vendor only becomes a candidate when
//!   (a) an installed record's `InstallLocation` no longer exists, or (b) a
//!   `Software\<vendor>` key matches no installed record at all. Both are
//!   concrete statements that software used to exist and no longer does.
//! * **Candidates:** first-level directories under the AppData / LocalLow /
//!   ProgramData residue roots whose normalised name matches a dead vendor.
//!   Ordinary folder names are never reported — the same rule rind applies to
//!   non-bundle-id names on macOS.
//! * **What is offered:** a vendor folder can contain user profiles, saves and
//!   databases, so it is never offered whole. Only its allowlisted cache/log
//!   children (see [`crate::orphan_policy`]) are listed; unknown layouts fail
//!   closed. The whole-directory policy from the macOS module has no Windows
//!   equivalent because every residue root here is mixed.
//!
//! Deliberate boundaries:
//! * Registry keys are **evidence only**. `CleanupExecutor` moves filesystem
//!   paths, while the apps view routes `RegistryLeftover` items through the
//!   platform's `reg export` + delete path. Emitting a synthetic `HKCU\...`
//!   path here would create an item that cannot be cleaned from this page.
//! * The apps view's `match_windows_residue` attributes AppData folders to
//!   *installed* apps. This module only reports folders matching *no*
//!   installed app, so the two reports cannot claim the same path.
//! * Machine-wide `ProgramData` children are skipped by an explicit name
//!   check, regardless of path protection: a shared system location is not a
//!   safe thing to offer as app residue.
//! * Everything is [`RiskLevel::Caution`] and never pre-selected, with 90-day
//!   and 1 MB gates. No confidence model is introduced — `RiskLevel` already
//!   carries rind's `suggested` semantics in this codebase.
//!
//! All platform data arrives through [`WindowsScanInputs`], collected once by
//! `clv-platform` and injected into `Scanner`. The core crate keeps its
//! one-way dependency rule, and the whole decision chain stays unit-testable
//! on any host with synthetic inputs.

use crate::apps::{WindowsScanInputs, normalized};
use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, ScanItem, TechStack};
use crate::orphan_policy::{is_disposable_child_name, is_within_root};
use crate::scanner::{
    MIN_SCAN_ITEM_BYTES, dir_size, is_symlink_or_unreadable, latest_change_bounded,
};
use crate::settings::is_protected_system_path;
use chrono::{DateTime, Utc};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Same floor as the rule-driven scanner and the macOS orphan source.
pub const WINDOWS_ORPHAN_MIN_BYTES: u64 = MIN_SCAN_ITEM_BYTES;
/// A recently written folder may belong to a portable app that never wrote an
/// uninstall key. Ninety days is the same grace period used on macOS.
pub const WINDOWS_ORPHAN_STALE_DAYS: i64 = 90;

const MIN_TOKEN_LEN: usize = 4;
const MAX_DIR_ENTRIES: usize = 500;
const CHANGE_DEPTH: usize = 3;
const CHANGE_ENTRIES: usize = 2_000;
const SCAN_BUDGET: Duration = Duration::from_secs(20);

/// Shared system / container names. These are never app-specific, so they are
/// excluded both when deriving dead vendors and when matching candidates.
/// The platform layer already filters these out of `Software\` enumeration;
/// this list is the second line of defence for injected inputs.
const SHARED_NAMES: &[&str] = &[
    "microsoft",
    "windows",
    "packages",
    "programdata",
    "appdata",
    "locallow",
    "programs",
    "common",
    "system",
    "system32",
    "classes",
    "clients",
    "policies",
    "registeredapplications",
    "wow6432node",
    "intel",
    "nvidia",
    "realtek",
    "crashdumps",
    "inetcache",
    "identitycrl",
    "temp",
];

/// Discover residue of apps that Windows no longer considers installed.
///
/// `now` is injected so the staleness gate can be tested without rewriting
/// filesystem timestamps; production callers pass `Utc::now()`.
pub fn discover_windows_orphan_residue(
    inputs: &WindowsScanInputs,
    cancel: &AtomicBool,
    now: DateTime<Utc>,
) -> Vec<ScanItem> {
    // No registry owners at all means we cannot decide anything is unowned.
    // rind marks its report "degraded"; declining to report is safer here.
    if inputs.registry_apps.is_empty() {
        return Vec::new();
    }
    let owners = owner_tokens(inputs);
    if owners.is_empty() {
        return Vec::new();
    }
    let dead_vendors = dead_vendor_tokens(inputs, &owners);
    if dead_vendors.is_empty() {
        return Vec::new();
    }

    let mut items = Vec::new();
    let mut seen: HashSet<std::path::PathBuf> = HashSet::new();
    let deadline = Instant::now() + SCAN_BUDGET;
    let expired = |c: &AtomicBool| c.load(Ordering::Relaxed) || Instant::now() >= deadline;

    for root in &inputs.residue_roots {
        if expired(cancel) {
            break;
        }
        if is_symlink_or_unreadable(&root.path) || is_skipped_root(&root.path) {
            continue;
        }
        let Ok(read) = std::fs::read_dir(&root.path) else {
            continue;
        };
        for entry in read.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
            if expired(cancel) {
                return items;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let token = normalized(&name);
            if token.len() < MIN_TOKEN_LEN || is_shared_name(&token) {
                continue;
            }
            // Evidence first, then the owner veto. A vendor that still has any
            // installed app is never reported, even under a different name.
            if !matches_dead_vendor(&token, &dead_vendors) || matches_owner(&token, &owners) {
                continue;
            }
            let path = entry.path();
            if !path.is_dir()
                || is_symlink_or_unreadable(&path)
                || is_protected_system_path(&path)
                // A junction under the residue root could point elsewhere;
                // canonicalising proves this vendor really lives in the root.
                || !is_within_root(&root.path, &path)
                || !seen.insert(path.clone())
            {
                continue;
            }
            // The vendor folder may hold user profiles, saves and databases, so
            // the folder itself is never offered. Only allowlisted cache/log
            // children are, and anything unrecognised is left in place.
            let Ok(children) = std::fs::read_dir(&path) else {
                continue;
            };
            for child in children.filter_map(|e| e.ok()).take(MAX_DIR_ENTRIES) {
                if expired(cancel) {
                    return items;
                }
                let child_name = child.file_name().to_string_lossy().to_string();
                if !is_disposable_child_name(&child_name) {
                    continue;
                }
                let child_path = child.path();
                if !child_path.is_dir() || is_symlink_or_unreadable(&child_path) {
                    continue;
                }
                // Canonicalise: a junctioned child must not move the delete
                // target outside the candidate folder.
                if !is_within_root(&path, &child_path) {
                    continue;
                }
                let Some(modified) =
                    latest_change_bounded(&child_path, CHANGE_DEPTH, CHANGE_ENTRIES)
                else {
                    // Unknown age: rind lists it but never suggests it. We leave
                    // it out rather than guessing that "unknown" means "old".
                    continue;
                };
                if now.signed_duration_since(modified).num_days() < WINDOWS_ORPHAN_STALE_DAYS {
                    continue;
                }
                let (size, _truncated) = dir_size(&child_path, cancel);
                if size < WINDOWS_ORPHAN_MIN_BYTES {
                    continue;
                }

                items.push(ScanItem {
                    id: Uuid::new_v4().to_string(),
                    path: child_path,
                    name: format!("{name} ({child_name})"),
                    size_bytes: size,
                    stack: TechStack::Other,
                    risk: RiskLevel::Caution,
                    category: CleanupCategory::OrphanResidue,
                    description: RuleDescription::R219,
                    project_root: None,
                    last_modified: Some(modified),
                });
            }
        }
    }

    items.sort_by(|a, b| a.path.cmp(&b.path));
    items
}

/// A root is skipped when the platform protects it, or when it is the
/// machine-wide `ProgramData` tree. The name check is deliberate: it keeps
/// this rule identical on every host, so the behaviour is unit-testable even
/// where `is_protected_system_path` uses the Unix branch.
fn is_skipped_root(path: &Path) -> bool {
    is_protected_system_path(path)
        || path.components().any(|c| {
            c.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case("programdata")
        })
}

// ── Owner / evidence model ────────────────────────────────────────────────────

fn owner_tokens(inputs: &WindowsScanInputs) -> HashSet<String> {
    let mut out = HashSet::new();
    for app in &inputs.registry_apps {
        // An uninstall record whose install folder has vanished is the
        // evidence of a dead app, not an owner. Treating it as both would
        // veto its own residue (the same way rind excludes apps in the Trash).
        if let Some(location) = &app.install_location
            && location.is_absolute()
            && !location.exists()
        {
            continue;
        }
        push_token(&mut out, &app.display_name);
        if let Some(publisher) = &app.publisher {
            push_token(&mut out, publisher);
        }
        if let Some(location) = &app.install_location
            && let Some(folder) = location.file_name()
        {
            push_token(&mut out, &folder.to_string_lossy());
        }
    }
    out
}

fn push_token(out: &mut HashSet<String>, raw: &str) {
    let token = normalized(raw);
    if token.len() >= MIN_TOKEN_LEN {
        out.insert(token);
    }
}

/// Vendors with hard evidence of being gone. Ordered so the result is stable
/// across runs; only membership is consulted downstream.
fn dead_vendor_tokens(inputs: &WindowsScanInputs, owners: &HashSet<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // (a) The uninstall entry survived but its install folder did not.
    for app in &inputs.registry_apps {
        let Some(location) = &app.install_location else {
            continue;
        };
        if !location.is_absolute() || location.exists() {
            continue;
        }
        push_vendor(&mut out, &mut seen, owners, &app.display_name);
        if let Some(publisher) = &app.publisher {
            push_vendor(&mut out, &mut seen, owners, publisher);
        }
    }

    // (b) A `Software\<vendor>` key that no installed app can claim.
    for candidate in &inputs.registry_residue {
        push_vendor(&mut out, &mut seen, owners, &candidate.name);
    }

    out
}

fn push_vendor(
    out: &mut Vec<String>,
    seen: &mut HashSet<String>,
    owners: &HashSet<String>,
    raw: &str,
) {
    let token = normalized(raw);
    if token.len() < MIN_TOKEN_LEN
        || is_shared_name(&token)
        || seen.contains(&token)
        || matches_owner(&token, owners)
    {
        return;
    }
    seen.insert(token.clone());
    out.push(token);
}

fn is_shared_name(token: &str) -> bool {
    // Only the two unambiguous OS prefixes use containment. Broad prefix
    // matching elsewhere would swallow real vendors — e.g. `intel` is a
    // prefix of `intellij`.
    SHARED_NAMES.iter().any(|name| {
        token == *name || ((*name == "microsoft" || *name == "windows") && token.starts_with(name))
    })
}

/// Any relation in either direction counts as "still owned". Containment is
/// deliberately generous: treating a live vendor as dead is the expensive
/// mistake, while a missed residue is only a smaller cleanup list.
fn matches_owner(token: &str, owners: &HashSet<String>) -> bool {
    owners
        .iter()
        .any(|owner| token == owner || token.contains(owner) || owner.contains(token))
}

/// Candidate names may be longer than the vendor key (`Acme Editor` folder vs
/// an `Acme` registry key), but not shorter — a short generic name must never
/// inherit significance from a longer vendor name.
fn matches_dead_vendor(token: &str, dead: &[String]) -> bool {
    dead.iter()
        .any(|vendor| token == vendor || token.contains(vendor))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{RegistryAppRecord, RegistryHive, RegistryResidueCandidate, ResidueRoot};
    use chrono::Duration as ChronoDuration;
    use std::fs;
    use std::path::PathBuf;

    const BIG: u64 = 2 * 1024 * 1024;

    fn app(name: &str, publisher: Option<&str>, install: Option<PathBuf>) -> RegistryAppRecord {
        RegistryAppRecord {
            display_name: name.to_string(),
            display_version: None,
            publisher: publisher.map(str::to_string),
            install_location: install,
            uninstall_string: None,
            estimated_size_bytes: 0,
            hive: RegistryHive::Machine,
            key_path: format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{name}"),
        }
    }

    fn registry_key(name: &str) -> RegistryResidueCandidate {
        RegistryResidueCandidate {
            name: name.to_string(),
            key_path: format!(r"HKCU\Software\{name}"),
            hive: RegistryHive::User,
        }
    }

    fn root(path: &Path) -> ResidueRoot {
        ResidueRoot {
            path: path.to_path_buf(),
            category: CleanupCategory::AppSupport,
        }
    }

    /// Sparse file: `dir_size` reads metadata length, so tests stay fast.
    fn folder(base: &Path, name: &str, bytes: u64) -> PathBuf {
        let path = base.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::File::create(path.join("data.bin"))
            .unwrap()
            .set_len(bytes)
            .unwrap();
        path
    }

    /// A dead vendor folder holding one child directory of `bytes`.
    fn vendor(base: &Path, name: &str, child: &str, bytes: u64) -> PathBuf {
        let path = base.join(name);
        fs::create_dir_all(&path).unwrap();
        folder(&path, child, bytes);
        path
    }

    fn scan(inputs: &WindowsScanInputs) -> Vec<ScanItem> {
        // Files are written "now"; looking 200 days ahead makes them stale.
        discover_windows_orphan_residue(
            inputs,
            &AtomicBool::new(false),
            Utc::now() + ChronoDuration::days(200),
        )
    }

    fn inputs(
        apps: Vec<RegistryAppRecord>,
        keys: Vec<&str>,
        roots: Vec<ResidueRoot>,
    ) -> WindowsScanInputs {
        WindowsScanInputs {
            registry_apps: apps,
            registry_residue: keys.into_iter().map(registry_key).collect(),
            residue_roots: roots,
            ..WindowsScanInputs::default()
        }
    }

    #[test]
    fn unclaimed_registry_vendor_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        let vendor_dir = vendor(&appdata, "GoneVendor", "Cache", BIG);
        let live = temp.path().join("live");
        fs::create_dir_all(&live).unwrap();
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), Some(live))],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );

        let items = scan(&value);
        assert_eq!(items.len(), 1, "expected the cache child: {items:?}");
        let item = &items[0];
        assert_eq!(item.path, vendor_dir.join("Cache"));
        assert_eq!(item.name, "GoneVendor (Cache)");
        assert_eq!(item.category, CleanupCategory::OrphanResidue);
        assert_eq!(item.risk, RiskLevel::Caution);
        assert_eq!(item.description, RuleDescription::R219);
        assert!(item.size_bytes >= BIG);
        assert!(item.last_modified.is_some());
    }

    #[test]
    fn vendor_with_any_live_app_is_never_reported() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "GoneVendor", "Cache", BIG);
        let value = inputs(
            vec![app("GoneVendor Studio", Some("GoneVendor"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );
        assert!(
            scan(&value).is_empty(),
            "a live owner must veto the candidate"
        );
    }

    #[test]
    fn vanished_install_location_is_death_evidence() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "Acme", "Cache", BIG);
        let missing = temp.path().join("uninstalled-program");
        let value = inputs(
            vec![
                app("Keeper", Some("Other Co"), None),
                app("Acme Editor", Some("Acme"), Some(missing)),
            ],
            vec![],
            vec![root(&appdata)],
        );
        assert_eq!(scan(&value).len(), 1);
    }

    #[test]
    fn ordinary_names_without_registry_evidence_are_ignored() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "SomeTool", "Cache", BIG);
        vendor(&appdata, "Acme", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec![],
            vec![root(&appdata)],
        );
        assert!(
            scan(&value).is_empty(),
            "a bare folder name is not evidence"
        );
    }

    #[test]
    fn shared_system_names_are_never_reported() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "Microsoft", "Cache", BIG);
        vendor(&appdata, "Packages", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["Microsoft", "Packages"],
            vec![root(&appdata)],
        );
        assert!(scan(&value).is_empty());
    }

    #[test]
    fn programdata_root_is_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let programdata = temp.path().join("ProgramData");
        vendor(&programdata, "GoneVendor", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&programdata)],
        );
        assert!(scan(&value).is_empty(), "machine-wide roots are protected");
    }

    #[test]
    fn entries_below_the_size_floor_are_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "TinyVendor", "Cache", 1024);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["TinyVendor"],
            vec![root(&appdata)],
        );
        let items = scan(&value);
        assert!(items.is_empty(), "1 KB cache: {items:?}");
    }

    #[test]
    fn recently_written_entries_are_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "FreshVendor", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["FreshVendor"],
            vec![root(&appdata)],
        );
        let items = discover_windows_orphan_residue(&value, &AtomicBool::new(false), Utc::now());
        assert!(items.is_empty(), "cache written seconds ago: {items:?}");
    }

    #[test]
    fn matching_ignores_case_and_punctuation() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "Gone Vendor!", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );
        assert_eq!(scan(&value).len(), 1);
    }

    #[test]
    fn a_longer_candidate_name_can_inherit_a_vendor_key() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "Acme Editor Data", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["Acme"],
            vec![root(&appdata)],
        );
        assert_eq!(scan(&value).len(), 1);
    }

    #[test]
    fn user_data_children_are_not_offered() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        let vendor_dir = vendor(&appdata, "GoneVendor", "Cache", BIG);
        folder(&vendor_dir, "saves", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );

        let items = scan(&value);
        assert_eq!(items.len(), 1, "only the cache child: {items:?}");
        assert_eq!(items[0].path, vendor_dir.join("Cache"));
    }

    #[test]
    fn vendor_without_disposable_children_is_not_reported() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        let vendor_dir = vendor(&appdata, "GoneVendor", "saves", BIG);
        folder(&vendor_dir, "Documents", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );
        assert!(
            scan(&value).is_empty(),
            "a vendor folder with no cache child must not be offered"
        );
    }

    #[test]
    fn nested_caches_are_not_offered_in_the_first_version() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        let vendor_dir = vendor(&appdata, "GoneVendor", "App", 0);
        folder(&vendor_dir.join("App"), "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );
        assert!(
            scan(&value).is_empty(),
            "depth 2 is deliberately deferred: {value:?}"
        );
    }

    #[test]
    fn empty_or_ownerless_inputs_produce_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "GoneVendor", "Cache", BIG);
        let roots = vec![root(&appdata)];
        assert!(scan(&WindowsScanInputs::default()).is_empty());
        assert!(scan(&inputs(vec![], vec!["GoneVendor"], roots.clone())).is_empty());
        assert!(scan(&inputs(vec![app("Keeper", None, None)], vec![], roots)).is_empty());
    }

    #[test]
    fn cancelled_scan_returns_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        vendor(&appdata, "GoneVendor", "Cache", BIG);
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );
        let cancelled = AtomicBool::new(true);
        let items = discover_windows_orphan_residue(
            &value,
            &cancelled,
            Utc::now() + ChronoDuration::days(200),
        );
        assert!(items.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_candidates_are_skipped() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Roaming");
        fs::create_dir_all(&appdata).unwrap();
        let elsewhere = folder(temp.path(), "elsewhere", BIG);
        symlink(&elsewhere, appdata.join("GoneVendor")).unwrap();
        let value = inputs(
            vec![app("Keeper", Some("Other Co"), None)],
            vec!["GoneVendor"],
            vec![root(&appdata)],
        );
        assert!(scan(&value).is_empty());
    }
}

//! Windows Installer cache (`C:\Windows\Installer`) cleanup.
//!
//! The Windows Installer keeps a cached copy of every `.msi` and `.msp` it has
//! ever needed so that repair, modify and uninstall can run without the
//! original media. Windows stops referencing a package long before it deletes
//! the file, so the folder grows without bound. This module decides which
//! cached packages are safe to offer.
//!
//! Two removal reasons, both proven from records Windows itself keeps:
//!
//! * **Orphaned** — no installed product and no registered patch claims the
//!   file, and the package's own declared ProductCode (or patch code) is not
//!   installed.
//! * **Superseded** — Windows records that a newer patch replaced it, the patch
//!   is not uninstallable, no owning product still has it applied, and no
//!   owning product holds any uninstallable patch that could roll back onto it.
//!
//! Safety model (deliberately biased to false negatives):
//!
//! * **Two independent inventories.** The platform layer enumerates products
//!   and patches through the MSI API *and* reads the registry cache. The
//!   registry pass can only keep files, never offer them, because a registry
//!   key hands over its whole name list at once and cannot look complete while
//!   being short.
//! * **Unreadable means keep.** A package whose declared identity cannot be
//!   read is never offered.
//! * **Incomplete census means nothing is offered.** If any query failed, the
//!   whole source is skipped for that scan rather than guessing.
//! * **Elevation is required.** An unelevated `MsiEnumProductsEx` can report a
//!   product as absent when it is present; that is exactly the false positive
//!   that would delete a live package. The platform reports `elevated: false`
//!   and this module only returns a read-only "space you could review" total.
//! * **Busy installer means nothing is offered.** A running install or a
//!   pending reboot can still be writing the cache.
//!
//! All platform data arrives through [`InstallerCacheCensus`], collected by
//! `clv-platform` and injected into the scanner. The decision chain stays in
//! this crate and remains unit-testable on any host.

use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, ScanItem, TechStack};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Cached packages below this size are left alone: they are not worth the
/// review cost and the rest of the scanner applies the same floor.
pub const INSTALLER_CACHE_MIN_BYTES: u64 = 1024 * 1024;

/// A package written this recently may belong to an install that is still in
/// progress even when the MSI mutex is not held yet. Keep it.
pub const INSTALLER_CACHE_RECENT_SECS: i64 = 60 * 60;

/// Windows' record of a patch's state for one target product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallerPatchState {
    /// Currently applied to the product.
    Applied,
    /// Replaced by a newer patch.
    Superseded,
    /// Microsoft marks the patch obsolete.
    Obsoleted,
    /// Registered but not applied.
    Registered,
    /// The property could not be read.
    Unknown,
}

/// One `(patch, target product)` registration as Windows reports it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallerPatchRecord {
    pub patch_code: String,
    pub product_code: String,
    pub state: InstallerPatchState,
    pub uninstallable: bool,
    /// Cached `.msp` path Windows records for this registration, when any.
    pub local_package: Option<PathBuf>,
}

/// One product Windows Installer reports as installed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallerProductRecord {
    pub product_code: String,
    pub name: Option<String>,
    /// Cached `.msi` path Windows records for this product, when any.
    pub local_package: Option<PathBuf>,
}

/// A root-level `.msi` / `.msp` file found in the installer cache.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallerCacheFile {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub last_modified: Option<DateTime<Utc>>,
    /// `ProductCode` read from the package's own `Property` table (`.msi` only).
    pub declared_product: Option<String>,
    /// Target product codes from a patch's Summary Information (`.msp` only).
    #[serde(default)]
    pub declared_targets: Vec<String>,
    /// Patch code from a patch's Summary Information (`.msp` only).
    pub declared_patch: Option<String>,
}

/// Everything collected by the platform layer before any decision is made.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallerCacheCensus {
    /// `C:\Windows\Installer` (resolved from `%SystemRoot%`, never guessed).
    pub cache_root: Option<PathBuf>,
    pub products: Vec<InstallerProductRecord>,
    pub patches: Vec<InstallerPatchRecord>,
    pub files: Vec<InstallerCacheFile>,
    /// Paths the registry says are cached packages but the MSI API did not
    /// list. Keep-only: a match here removes a file from the candidate list.
    pub registry_claimed_paths: Vec<PathBuf>,
    /// False when any inventory query failed. Nothing is offered in that case.
    pub complete: bool,
    /// False when the process is not running with an elevated token.
    pub elevated: bool,
    /// True when an installer operation or pending reboot is in progress.
    pub installer_busy: bool,
}

/// Why the installer-cache source produced no items. Surfaced to the UI so a
/// skipped source is explained instead of looking like "nothing to clean".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallerCacheSkipReason {
    Disabled,
    NotElevated,
    CensusIncomplete,
    InstallerBusy,
    Unavailable,
}

/// Compact result persisted with the scan report. `left_alone_*` is the trust
/// signal: how much the source deliberately did **not** offer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallerCacheSummary {
    pub left_alone_files: usize,
    pub left_alone_bytes: u64,
    pub orphaned_files: usize,
    pub superseded_files: usize,
    #[serde(default)]
    pub skipped: Option<InstallerCacheSkipReason>,
}

#[derive(Debug, Clone, Default)]
pub struct InstallerCacheReport {
    pub items: Vec<ScanItem>,
    pub summary: InstallerCacheSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileVerdict {
    Keep,
    Orphaned,
    Superseded,
}

/// Classify every cached package. `now` is injected so the recent-write gate
/// is testable without rewriting filesystem timestamps.
pub fn classify(
    census: &InstallerCacheCensus,
    now: DateTime<Utc>,
    cancel: &AtomicBool,
) -> InstallerCacheReport {
    let mut report = InstallerCacheReport::default();

    let Some(root) = census.cache_root.as_deref() else {
        report.summary.skipped = Some(InstallerCacheSkipReason::Unavailable);
        return report;
    };

    let files: Vec<&InstallerCacheFile> = census
        .files
        .iter()
        .filter(|file| is_root_package(root, &file.path))
        .collect();
    let total_bytes: u64 = files.iter().map(|file| file.size_bytes).sum();

    // A census we cannot trust never offers a deletion. Non-elevated runs still
    // report the folder's total so the UI can invite an elevated rescan.
    let skip = if !census.elevated {
        Some(InstallerCacheSkipReason::NotElevated)
    } else if !census.complete {
        Some(InstallerCacheSkipReason::CensusIncomplete)
    } else if census.installer_busy {
        Some(InstallerCacheSkipReason::InstallerBusy)
    } else {
        None
    };
    if let Some(reason) = skip {
        report.summary.skipped = Some(reason);
        report.summary.left_alone_files = files.len();
        report.summary.left_alone_bytes = total_bytes;
        return report;
    }

    let context = VerdictContext::new(census, now);
    for file in files {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        match context.verdict(file) {
            FileVerdict::Keep => {
                report.summary.left_alone_files += 1;
                report.summary.left_alone_bytes += file.size_bytes;
            }
            FileVerdict::Orphaned => {
                report.summary.orphaned_files += 1;
                report.items.push(build_item(file, RuleDescription::R190));
            }
            FileVerdict::Superseded => {
                report.summary.superseded_files += 1;
                report.items.push(build_item(file, RuleDescription::R191));
            }
        }
    }

    report.items.sort_by(|a, b| a.path.cmp(&b.path));
    report
}

/// Re-ask Windows about a single selected item immediately before it is
/// removed. The scan may be hours old; an install that started in between can
/// turn an orphaned package into a live one. Returns `Err(reason)` when the
/// item must not be removed.
pub fn still_removable(census: &InstallerCacheCensus, item: &ScanItem) -> Result<(), String> {
    if !census.elevated {
        return Err("administrator rights are required to verify this item".into());
    }
    if !census.complete {
        return Err("the installer inventory could not be read completely".into());
    }
    if census.installer_busy {
        return Err("an installer operation is in progress".into());
    }
    let Some(root) = census.cache_root.as_deref() else {
        return Err("the Windows Installer cache could not be located".into());
    };
    if !is_root_package(root, &item.path) {
        return Err("the file is no longer a root-level installer package".into());
    }
    let Some(file) = census
        .files
        .iter()
        .find(|file| same_path(&file.path, &item.path))
    else {
        return Err("the file is no longer in the installer cache".into());
    };
    let context = VerdictContext::new(census, Utc::now());
    match context.verdict(file) {
        FileVerdict::Keep => {
            Err("Windows Installer now references this package; left in place".into())
        }
        FileVerdict::Orphaned | FileVerdict::Superseded => Ok(()),
    }
}

fn build_item(file: &InstallerCacheFile, description: RuleDescription) -> ScanItem {
    let name = file
        .path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "installer-package".to_string());
    ScanItem {
        id: format!("installer-cache:{}", file.path.display()),
        path: file.path.clone(),
        name,
        size_bytes: file.size_bytes,
        stack: TechStack::System,
        // Caution, never pre-selected: the evidence is strong but the blast
        // radius of a wrong answer is a broken repair/uninstall path.
        risk: RiskLevel::Caution,
        category: CleanupCategory::InstallerCache,
        description,
        project_root: None,
        last_modified: file.last_modified,
    }
}

struct VerdictContext<'a> {
    installed: HashSet<String>,
    claimed_paths: HashSet<String>,
    patches: HashMap<String, Vec<&'a InstallerPatchRecord>>,
    products_with_uninstallable_patch: HashSet<String>,
    now: DateTime<Utc>,
}

impl<'a> VerdictContext<'a> {
    fn new(census: &'a InstallerCacheCensus, now: DateTime<Utc>) -> Self {
        let mut installed = HashSet::new();
        let mut claimed_paths = HashSet::new();
        for product in &census.products {
            installed.insert(product.product_code.to_ascii_uppercase());
            if let Some(path) = &product.local_package {
                claimed_paths.insert(normalized_path(path));
            }
        }
        for path in &census.registry_claimed_paths {
            claimed_paths.insert(normalized_path(path));
        }

        let mut patches: HashMap<String, Vec<&InstallerPatchRecord>> = HashMap::new();
        let mut products_with_uninstallable_patch = HashSet::new();
        for patch in &census.patches {
            patches
                .entry(patch.patch_code.to_ascii_uppercase())
                .or_default()
                .push(patch);
            if let Some(path) = &patch.local_package {
                claimed_paths.insert(normalized_path(path));
            }
            if patch.uninstallable {
                products_with_uninstallable_patch.insert(patch.product_code.to_ascii_uppercase());
            }
        }

        Self {
            installed,
            claimed_paths,
            patches,
            products_with_uninstallable_patch,
            now,
        }
    }

    fn verdict(&self, file: &InstallerCacheFile) -> FileVerdict {
        // A package written moments ago may belong to an install that is still
        // in progress even when the MSI mutex is not held yet. The size floor
        // matches the rest of the scanner: tiny files are not worth a review
        // that could break a repair path.
        if self.is_recent(file) || file.size_bytes < INSTALLER_CACHE_MIN_BYTES {
            return FileVerdict::Keep;
        }
        let Some(extension) = file.path.extension().and_then(|e| e.to_str()) else {
            return FileVerdict::Keep;
        };
        let claimed = self.claimed_paths.contains(&normalized_path(&file.path));

        if extension.eq_ignore_ascii_case("msi") {
            return self.msi_verdict(file, claimed);
        }
        if extension.eq_ignore_ascii_case("msp") {
            return self.msp_verdict(file, claimed);
        }
        FileVerdict::Keep
    }

    fn msi_verdict(&self, file: &InstallerCacheFile, claimed: bool) -> FileVerdict {
        if claimed {
            return FileVerdict::Keep;
        }
        match file.declared_product.as_deref() {
            // The package names a product Windows no longer has installed.
            Some(code) if !self.installed.contains(&code.to_ascii_uppercase()) => {
                FileVerdict::Orphaned
            }
            // Installed product, or the identity could not be read.
            _ => FileVerdict::Keep,
        }
    }

    fn msp_verdict(&self, file: &InstallerCacheFile, claimed: bool) -> FileVerdict {
        let Some(patch_code) = file.declared_patch.as_deref() else {
            // No readable patch identity: never guess, and a claimed path stays.
            return FileVerdict::Keep;
        };
        let Some(records) = self.patches.get(&patch_code.to_ascii_uppercase()) else {
            // A readable patch code that Windows has no registration for.
            return if claimed {
                FileVerdict::Keep
            } else {
                FileVerdict::Orphaned
            };
        };

        // Applied or registered patches are live. Obsoleted patches are
        // deliberately never offered (InstallerClean removed them in 3.0.0 as
        // unobserved and untestable).
        if records
            .iter()
            .any(|record| record.state != InstallerPatchState::Superseded)
        {
            return FileVerdict::Keep;
        }
        // A rollback can only land on this file when the owning product still
        // holds an uninstallable patch.
        if records.iter().any(|record| {
            self.products_with_uninstallable_patch
                .contains(&record.product_code.to_ascii_uppercase())
        }) {
            return FileVerdict::Keep;
        }
        FileVerdict::Superseded
    }

    fn is_recent(&self, file: &InstallerCacheFile) -> bool {
        file.last_modified.is_some_and(|modified| {
            self.now.signed_duration_since(modified).num_seconds() < INSTALLER_CACHE_RECENT_SECS
        })
    }
}

fn is_root_package(root: &Path, path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if !same_path(parent, root) {
        return false;
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("msi") || extension.eq_ignore_ascii_case("msp")
        })
}

fn same_path(left: &Path, right: &Path) -> bool {
    normalized_path(left) == normalized_path(right)
}

fn normalized_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;
    use std::fs;

    const BIG: u64 = 2 * 1024 * 1024;

    fn root(dir: &Path) -> PathBuf {
        dir.join("Installer")
    }

    fn package(dir: &Path, name: &str, bytes: u64) -> InstallerCacheFile {
        let path = root(dir).join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::File::create(&path).unwrap().set_len(bytes).unwrap();
        InstallerCacheFile {
            path,
            size_bytes: bytes,
            last_modified: Some(Utc::now() - ChronoDuration::days(30)),
            declared_product: None,
            declared_targets: Vec::new(),
            declared_patch: None,
        }
    }

    fn product(code: &str, local: Option<PathBuf>) -> InstallerProductRecord {
        InstallerProductRecord {
            product_code: code.to_string(),
            name: Some(format!("Product {code}")),
            local_package: local,
        }
    }

    fn patch(
        code: &str,
        product: &str,
        state: InstallerPatchState,
        uninstallable: bool,
    ) -> InstallerPatchRecord {
        InstallerPatchRecord {
            patch_code: code.to_string(),
            product_code: product.to_string(),
            state,
            uninstallable,
            local_package: None,
        }
    }

    fn census(dir: &Path, files: Vec<InstallerCacheFile>) -> InstallerCacheCensus {
        InstallerCacheCensus {
            cache_root: Some(root(dir)),
            files,
            complete: true,
            elevated: true,
            ..InstallerCacheCensus::default()
        }
    }

    fn scan(census: &InstallerCacheCensus) -> InstallerCacheReport {
        classify(census, Utc::now(), &AtomicBool::new(false))
    }

    #[test]
    fn orphaned_msi_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{11111111-1111-1111-1111-111111111111}".into());
        let value = census(temp.path(), vec![file]);

        let report = scan(&value);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].description, RuleDescription::R190);
        assert_eq!(report.items[0].risk, RiskLevel::Caution);
        assert_eq!(report.items[0].category, CleanupCategory::InstallerCache);
        assert_eq!(report.summary.orphaned_files, 1);
    }

    #[test]
    fn installed_product_keeps_msi() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "live.msi", BIG);
        file.declared_product = Some("{22222222-2222-2222-2222-222222222222}".into());
        let mut value = census(temp.path(), vec![file]);
        value.products = vec![product("{22222222-2222-2222-2222-222222222222}", None)];

        let report = scan(&value);
        assert!(report.items.is_empty());
        assert_eq!(report.summary.left_alone_files, 1);
        assert_eq!(report.summary.left_alone_bytes, BIG);
    }

    #[test]
    fn claimed_path_keeps_msi_without_declared_identity() {
        let temp = tempfile::tempdir().unwrap();
        let file = package(temp.path(), "claimed.msi", BIG);
        let mut value = census(temp.path(), vec![file.clone()]);
        value.products = vec![product(
            "{33333333-3333-3333-3333-333333333333}",
            Some(file.path.clone()),
        )];

        let report = scan(&value);
        assert!(report.items.is_empty());
    }

    #[test]
    fn unreadable_msi_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let file = package(temp.path(), "unreadable.msi", BIG);
        let report = scan(&census(temp.path(), vec![file]));
        assert!(report.items.is_empty());
        assert_eq!(report.summary.left_alone_files, 1);
    }

    #[test]
    fn superseded_patch_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "old.msp", BIG);
        file.declared_patch = Some("{44444444-4444-4444-4444-444444444444}".into());
        let mut value = census(temp.path(), vec![file]);
        value.patches = vec![patch(
            "{44444444-4444-4444-4444-444444444444}",
            "{22222222-2222-2222-2222-222222222222}",
            InstallerPatchState::Superseded,
            false,
        )];

        let report = scan(&value);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].description, RuleDescription::R191);
        assert_eq!(report.summary.superseded_files, 1);
    }

    #[test]
    fn applied_patch_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "live.msp", BIG);
        file.declared_patch = Some("{55555555-5555-5555-5555-555555555555}".into());
        let mut value = census(temp.path(), vec![file]);
        value.patches = vec![patch(
            "{55555555-5555-5555-5555-555555555555}",
            "{22222222-2222-2222-2222-222222222222}",
            InstallerPatchState::Applied,
            true,
        )];

        assert!(scan(&value).items.is_empty());
    }

    #[test]
    fn obsoleted_patch_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "obsolete.msp", BIG);
        file.declared_patch = Some("{66666666-6666-6666-6666-666666666666}".into());
        let mut value = census(temp.path(), vec![file]);
        value.patches = vec![patch(
            "{66666666-6666-6666-6666-666666666666}",
            "{22222222-2222-2222-2222-222222222222}",
            InstallerPatchState::Obsoleted,
            false,
        )];

        assert!(scan(&value).items.is_empty());
    }

    #[test]
    fn uninstallable_sibling_patch_keeps_superseded_patch() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "rollback.msp", BIG);
        file.declared_patch = Some("{77777777-7777-7777-7777-777777777777}".into());
        let mut value = census(temp.path(), vec![file]);
        value.patches = vec![
            patch(
                "{77777777-7777-7777-7777-777777777777}",
                "{22222222-2222-2222-2222-222222222222}",
                InstallerPatchState::Superseded,
                false,
            ),
            patch(
                "{88888888-8888-8888-8888-888888888888}",
                "{22222222-2222-2222-2222-222222222222}",
                InstallerPatchState::Applied,
                true,
            ),
        ];

        assert!(scan(&value).items.is_empty());
    }

    #[test]
    fn unregistered_patch_with_readable_code_is_orphaned() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "unregistered.msp", BIG);
        file.declared_patch = Some("{99999999-9999-9999-9999-999999999999}".into());
        let report = scan(&census(temp.path(), vec![file]));
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].description, RuleDescription::R190);
    }

    #[test]
    fn unreadable_patch_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let file = package(temp.path(), "unknown.msp", BIG);
        assert!(scan(&census(temp.path(), vec![file])).items.is_empty());
    }

    #[test]
    fn recent_package_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "fresh.msp", BIG);
        file.declared_patch = Some("{AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA}".into());
        file.last_modified = Some(Utc::now());
        let mut value = census(temp.path(), vec![file]);
        value.patches = vec![patch(
            "{AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA}",
            "{22222222-2222-2222-2222-222222222222}",
            InstallerPatchState::Superseded,
            false,
        )];

        assert!(scan(&value).items.is_empty());
    }

    #[test]
    fn not_elevated_reports_left_alone_but_offers_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{11111111-1111-1111-1111-111111111111}".into());
        let mut value = census(temp.path(), vec![file]);
        value.elevated = false;

        let report = scan(&value);
        assert!(report.items.is_empty());
        assert_eq!(
            report.summary.skipped,
            Some(InstallerCacheSkipReason::NotElevated)
        );
        assert_eq!(report.summary.left_alone_files, 1);
        assert_eq!(report.summary.left_alone_bytes, BIG);
    }

    #[test]
    fn incomplete_census_offers_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{11111111-1111-1111-1111-111111111111}".into());
        let mut value = census(temp.path(), vec![file]);
        value.complete = false;

        let report = scan(&value);
        assert!(report.items.is_empty());
        assert_eq!(
            report.summary.skipped,
            Some(InstallerCacheSkipReason::CensusIncomplete)
        );
    }

    #[test]
    fn busy_installer_offers_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{11111111-1111-1111-1111-111111111111}".into());
        let mut value = census(temp.path(), vec![file]);
        value.installer_busy = true;

        let report = scan(&value);
        assert!(report.items.is_empty());
        assert_eq!(
            report.summary.skipped,
            Some(InstallerCacheSkipReason::InstallerBusy)
        );
    }

    #[test]
    fn nested_and_non_package_files_are_ignored() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{11111111-1111-1111-1111-111111111111}".into());
        let mut nested = file.clone();
        nested.path = root(temp.path()).join("sub").join("nested.msi");
        let mut other = file.clone();
        other.path = root(temp.path()).join("readme.txt");

        let report = scan(&census(temp.path(), vec![file, nested, other]));
        assert_eq!(report.items.len(), 1);
    }

    #[test]
    fn still_removable_rejects_a_now_live_product() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{BBBBBBBB-BBBB-BBBB-BBBB-BBBBBBBBBBBB}".into());
        let mut value = census(temp.path(), vec![file.clone()]);
        let report = scan(&value);
        let item = report.items[0].clone();
        assert!(still_removable(&value, &item).is_ok());

        value.products = vec![product("{BBBBBBBB-BBBB-BBBB-BBBB-BBBBBBBBBBBB}", None)];
        assert!(still_removable(&value, &item).is_err());
    }

    #[test]
    fn cancelled_scan_stops_offering() {
        let temp = tempfile::tempdir().unwrap();
        let mut file = package(temp.path(), "orphan.msi", BIG);
        file.declared_product = Some("{11111111-1111-1111-1111-111111111111}".into());
        let value = census(temp.path(), vec![file]);
        let report = classify(&value, Utc::now(), &AtomicBool::new(true));
        assert!(report.items.is_empty());
    }
}

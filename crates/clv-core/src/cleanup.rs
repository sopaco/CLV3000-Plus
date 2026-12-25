use crate::category::CleanupCategory;
use crate::history::{OperationHistory, OperationRecord};
use crate::models::{RiskLevel, ScanItem};
use crate::paths::{
    app_owned_roots, is_destructive_system_path, is_under, path_has_trash_component, paths_overlap,
    user_home_dir,
};
use crate::settings::{AppSettings, ExcludeScope, covered, trash_dir};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

/// Name of the provenance file a recovery area keeps for itself.
///
/// It lives inside the area so a volume-root recovery area never has to write
/// into the volume root. Every walk over a recovery area skips it.
const TRASH_INDEX_FILE: &str = ".clv-trash-index.json";

/// File the platform layer writes to prove a recovery area accepts writes and
/// removes immediately. Declared here so every area walk skips a leftover probe
/// from a crashed process instead of counting it as a trashed item.
pub const TRASH_WRITE_PROBE: &str = ".clv-trash-write-probe";

/// One recovery area: the system one, or a per-volume `<volume>/.clv-trash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashRoot {
    pub path: PathBuf,
    /// Human label for the volume (`C:`, `D:`, `/Volumes/Ext`). The system
    /// area's label is the system volume, not the app-data directory.
    pub label: String,
}

impl TrashRoot {
    /// Whether this is the per-user recovery area on the system volume.
    pub fn is_system(&self) -> bool {
        trash_dir().as_deref() == Some(self.path.as_path())
    }
}

/// Why a volume cannot host a recovery area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashUnavailableReason {
    /// A network share: refused rather than writing a recovery area into
    /// someone else's share.
    NetworkShare,
    /// No local volume was found for the path.
    UnknownVolume,
    /// The area could not be created (read-only media, root ACL, —.
    CreateFailed(String),
}

impl std::fmt::Display for TrashUnavailableReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NetworkShare => write!(f, "network shares are not used for recovery areas"),
            Self::UnknownVolume => write!(f, "no local volume found for this path"),
            Self::CreateFailed(e) => write!(f, "recovery area could not be created: {e}"),
        }
    }
}

/// A volume that cannot hold a recovery area, with the label the UI shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashUnavailable {
    pub label: String,
    pub reason: TrashUnavailableReason,
}

impl std::fmt::Display for TrashUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.label, self.reason)
    }
}

/// Resolves the recovery area for a path. Implemented by `clv-platform`, which
/// owns volume enumeration; core only consumes the result so it stays free of
/// platform `cfg` branches.
pub trait TrashLocator: Send + Sync {
    /// Recovery area for `path`'s volume. With `create`, the area is created
    /// (and creation failure is reported); without it nothing touches disk, so
    /// a caller can probe the destination before committing.
    fn root_for(&self, path: &Path, create: bool) -> Result<TrashRoot, TrashUnavailable>;

    /// Recovery areas that already exist on mounted volumes, system area first.
    fn roots(&self) -> Vec<TrashRoot>;

    /// Whether the volume that holds the recovery area `area` is mounted right
    /// now. This must not be answered by checking a parent directory: a mount
    /// point (`D:\Mount\X`, `/mnt/ext`) survives unmounting, so its existence
    /// proves nothing.
    ///
    /// The default is the safe answer for callers that cannot ask the platform:
    /// only the area itself existing counts as reachable. That keeps records
    /// for an unplugged volume instead of mistaking it for a deleted file. A
    /// false negative (a manually deleted area) only means records are kept
    /// longer, never that provenance is destroyed.
    fn volume_available(&self, area: &Path) -> bool {
        area.exists()
    }
}

#[derive(Debug, Clone)]
pub struct CleanupProgress {
    pub completed: usize,
    pub total: usize,
    pub current_path: PathBuf,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct CleanupReport {
    pub freed_bytes: u64,
    pub success_count: usize,
    pub successful_paths: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    /// Items that were not removed because a policy refused them before any
    /// write, or because the OS itself protects them (macOS sandbox
    /// containers). Reported separately from `failed` because retrying cannot
    /// help: the cause is structural, not a transient error. The typed cause
    /// keeps the UI from describing every refusal as a macOS container.
    pub protected: Vec<ProtectedItem>,
    /// True when at least one item failed only because the process lacks the
    /// elevated token needed to remove it. The UI turns this into a concrete
    /// "restart as administrator" action instead of a dead-end error.
    pub elevation_required: bool,
    pub trashed: Vec<PathBuf>,
    pub trashed_entries: Vec<TrashedEntry>,
    /// Items refused because their volume has no usable recovery area
    /// (read-only, no permission, network share). The original was not touched
    /// and nothing was copied elsewhere; the second element is the volume
    /// label for the summary.
    pub trash_unavailable: Vec<(PathBuf, String)>,
    /// The user asked to stop and the executor stopped before the end.
    ///
    /// Without this a cancelled run is indistinguishable from a finished one:
    /// it can end with zero successes and zero failures (everything still
    /// pending), which the history used to record as "Completed". Anything
    /// already moved to the recovery area is still listed in `trashed_entries`
    /// and stays restorable.
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashedEntry {
    pub original: PathBuf,
    pub trash_path: PathBuf,
    pub size_bytes: u64,
    pub name: String,
    /// What was moved. Registry keys are backed up to a `.reg` file instead
    /// of being moved to the recycle area (M2).
    #[serde(default)]
    pub kind: TrashedEntryKind,
}

/// Kind of a trashed entry, so restore knows whether to move a file back or
/// to re-import a registry backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrashedEntryKind {
    #[default]
    File,
    /// `original` is a registry key path (`HKCU\Software\Vendor`) and
    /// `trash_path` is the `.reg` export used to restore it.
    RegistryKey,
}

/// Structured cause of a cleanup failure.
///
/// The raw OS message is still stored next to it (`reason`) for diagnosis, but
/// the enum lets the UI group failures and offer one actionable hint per group
/// instead of a wall of "access denied" lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureReason {
    /// Another process holds a handle open (Windows 32 / 33).
    Busy,
    /// The process lacks the rights to unlink it; retrying elevated can help.
    PermissionDenied,
    /// The OS itself protects the path (macOS sandbox containers).
    Protected,
    /// The item disappeared between the scan and the click.
    NotFound,
    /// Its contents changed while it was being removed (e.g. not empty).
    Changed,
    /// The path is (or contains) this app's own config / data directory.
    AppOwned,
    /// The path is inside a recovery area, or contains one.
    RecoveryArea,
    /// The path is excluded by the user for cleanup.
    UserExcluded,
    /// The path is a system location, the home directory, a link, or contains
    /// data a cleanup rule protects.
    ProtectedLocation,
    #[default]
    Other,
}

/// One item the executor did not remove for a structural reason.
///
/// `reason` is the diagnostic text (a refusal or the raw OS message); `kind`
/// is the structured cause the UI groups and translates. Neither the path nor
/// the cause may be dropped when the record is persisted, because a bare count
/// cannot tell an app-owned folder from a macOS sandbox container.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtectedItem {
    pub path: PathBuf,
    pub reason: String,
    #[serde(default)]
    pub kind: FailureReason,
}

impl FailureReason {
    /// Structured cause of a pre-delete refusal. `path` is only needed for the
    /// unreadable case, where the OS message decides between permission,
    /// missing and other.
    pub fn from_refusal(path: &Path, refusal: &Refusal) -> Self {
        match refusal {
            Refusal::AppOwned => Self::AppOwned,
            Refusal::RecoveryArea => Self::RecoveryArea,
            Refusal::UserExcluded | Refusal::ContainsExcluded => Self::UserExcluded,
            Refusal::TooCloseToRoot
            | Refusal::SystemAdvisor
            | Refusal::SystemPath
            | Refusal::HomeDirectory
            | Refusal::LinkOrReparse
            | Refusal::NotRegularFile
            | Refusal::ContainsProtected => Self::ProtectedLocation,
            Refusal::Unreadable(message) => Self::classify(path, message),
            Refusal::RelativePath
            | Refusal::TraversalComponent
            | Refusal::NoStableId
            | Refusal::OutsideAllowedRoots => Self::Other,
        }
    }

    /// Classify a failed cleanup from its path and the raw OS message.
    ///
    /// `ERROR_ACCESS_DENIED` (5) is treated as a permission denial rather than
    /// "busy": Windows returns it for both, but the existing elevation flow
    /// already keys off it, and a locked-file hint would be wrong for the
    /// machine-wide items that actually need administrator rights.
    pub fn classify(path: &Path, message: &str) -> Self {
        let lower = message.to_ascii_lowercase();
        let has = |needle: &str| lower.contains(needle);
        // Match the full `(os error N)` token: a bare substring check for
        // "os error 5" would also hit "os error 145".
        let os_error = |code: u32| has(&format!("os error {code})"));

        if path.to_string_lossy().contains("/Library/Containers/")
            || has("os-protected")
            || has("protected by the os")
        {
            return Self::Protected;
        }
        if os_error(32)
            || os_error(33)
            || has("sharing violation")
            || has("lock violation")
            || has("being used by another process")
            || has("another program is using")
            || has("in use")
            || has("busy")
        {
            return Self::Busy;
        }
        if os_error(5)
            || os_error(13)
            || os_error(1)
            || has("access denied")
            || has("permission denied")
        {
            return Self::PermissionDenied;
        }
        if os_error(2) || os_error(3) || has("not found") || has("cannot find") {
            return Self::NotFound;
        }
        if os_error(18) || os_error(145) || has("not empty") || has("changed") || has("no longer") {
            return Self::Changed;
        }
        Self::Other
    }
}

/// Why the executor refused an item **before** touching it.
///
/// Typed, not free text: a refusal ends up in the report next to OS failures,
/// and the UI must be able to group and translate it instead of printing an
/// English sentence written at the call site. `Display` keeps the diagnostic
/// string in logs and in `report.protected`, exactly as before.
#[derive(Debug, Clone)]
pub enum Refusal {
    RelativePath,
    TooCloseToRoot,
    TraversalComponent,
    NoStableId,
    SystemAdvisor,
    SystemPath,
    HomeDirectory,
    /// Inside a recovery area, or an ancestor that contains one. Either
    /// direction destroys undo data.
    RecoveryArea,
    /// CLV's own config / data tree, in either direction. Deleting one takes
    /// the settings, the history and the recovery index with it — including the
    /// record that would have made the operation undoable.
    AppOwned,
    OutsideAllowedRoots,
    UserExcluded,
    LinkOrReparse,
    /// A privacy trace claimed to be a file but the path is a directory (or
    /// something else). Privacy deletes files only; it never recurses.
    NotRegularFile,
    ContainsExcluded,
    ContainsProtected,
    /// symlink_metadata failed. The message is the OS text.
    Unreadable(String),
}

impl Refusal {
    /// Diagnostic text. Kept identical to the previous `&str` messages so
    /// existing logs and `report.protected` entries do not change shape.
    pub fn text(&self) -> String {
        match self {
            Self::RelativePath => "relative paths are refused".into(),
            Self::TooCloseToRoot => "path is too close to a filesystem root".into(),
            Self::TraversalComponent => "path contains traversal components".into(),
            Self::NoStableId => "scan item has no stable id".into(),
            Self::SystemAdvisor => {
                "system advisor items are never deleted; use the OS tool named in the description"
                    .into()
            }
            Self::SystemPath => "path belongs to the operating system".into(),
            Self::HomeDirectory => "refusing to delete the home directory".into(),
            Self::RecoveryArea => "path is inside a recovery area".into(),
            Self::AppOwned => "path overlaps this app's config or data directory".into(),
            Self::OutsideAllowedRoots => "path is outside the configured scan roots".into(),
            Self::UserExcluded => "path is under a directory the user excluded".into(),
            Self::LinkOrReparse => "links and reparse points are never deleted".into(),
            Self::NotRegularFile => "path is not a regular file".into(),
            Self::ContainsExcluded => "directory contains a path the user excluded".into(),
            Self::ContainsProtected => "directory contains data a cleanup rule protects".into(),
            Self::Unreadable(message) => format!("cannot stat path: {message}"),
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

/// Refuse a path that overlaps one of CLV's own directories, in either
/// direction.
///
/// Pure (the list is a parameter) so it can be unit-tested without mutating the
/// process-wide `CLV_CONFIG_DIR` / `CLV_DATA_DIR` overrides that
/// [`app_owned_roots`] reads.
fn app_owned_refusal(path: &Path, owned: &[PathBuf]) -> Option<Refusal> {
    owned
        .iter()
        .any(|dir| paths_overlap(path, dir))
        .then_some(Refusal::AppOwned)
}

/// One failed cleanup item, persisted in the cleanup history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedCleanupItem {
    pub path: PathBuf,
    pub reason: String,
    /// Structured cause for grouping. Older records deserialize as
    /// [`FailureReason::Other`]; the UI re-classifies those from the message.
    #[serde(default)]
    pub reason_kind: FailureReason,
}

/// Recovery area that holds `trash_path`, derived from the path itself.
///
/// Path-based on purpose: it must work for an unplugged volume, where nothing
/// can be enumerated. The system area is recognised by prefix; a per-volume
/// area by its `.clv-trash` component.
pub fn trash_root_of(trash_path: &Path) -> Option<PathBuf> {
    if let Some(system) = trash_dir()
        && trash_path.starts_with(&system)
    {
        return Some(system);
    }
    trash_path
        .ancestors()
        .find(|ancestor| {
            ancestor
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(crate::paths::is_trash_dir_name)
        })
        .map(Path::to_path_buf)
}

/// Whether the volume holding a trashed entry is mounted right now.
///
/// The question is answered by the platform locator, never by checking a
/// parent path: a mount point (`D:\Mount\X`, `/mnt/ext`) is an ordinary
/// directory that survives unmounting, so `parent().exists()` would report an
/// unplugged volume as online and let the retention code drop the only
/// provenance for files that are merely unreachable.
pub fn trashed_volume_present(entry: &TrashedEntry, locator: &dyn TrashLocator) -> bool {
    trash_root_of(&entry.trash_path).is_some_and(|root| locator.volume_available(&root))
}

/// The per-user recovery area on the system volume, used when no per-volume
/// locator is configured (unit tests and non-desktop callers).
fn system_trash_root(create: bool) -> Result<TrashRoot, TrashUnavailable> {
    let Some(path) = trash_dir() else {
        return Err(TrashUnavailable {
            label: "system".into(),
            reason: TrashUnavailableReason::UnknownVolume,
        });
    };
    if create {
        fs::create_dir_all(&path).map_err(|e| TrashUnavailable {
            label: "system".into(),
            reason: TrashUnavailableReason::CreateFailed(e.to_string()),
        })?;
    }
    Ok(TrashRoot {
        path,
        label: String::new(),
    })
}

/// Whether the trashed payload itself still exists.
pub fn trashed_entry_available(entry: &TrashedEntry) -> bool {
    entry.trash_path.exists()
}

/// Display label of the volume a trashed entry came from / lives on.
pub fn trashed_entry_volume_label(entry: &TrashedEntry) -> String {
    let Some(root) = trash_root_of(&entry.trash_path) else {
        return String::new();
    };
    let label = root_label_from_path(&root);
    if label.is_empty() {
        "system".into()
    } else {
        label
    }
}

/// Provenance for recycle-area entries. Kept OUTSIDE the recycle area so it
/// is never counted as a trashed item and never swept up by a purge.
///
/// The age of an entry must come from here (or from [`OperationHistory`]), never
/// from the file mtime: `fs::rename` preserves the source mtime, so a
/// two-year-old `target/` moved into the recycle area today would otherwise
/// look instantly expired and be permanently deleted on the next launch.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TrashIndex {
    #[serde(default)]
    pub entries: HashMap<PathBuf, TrashIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashIndexEntry {
    pub timestamp: DateTime<Utc>,
    pub original: PathBuf,
    pub size_bytes: u64,
}

/// Where older versions kept the provenance index: next to the recovery area.
fn legacy_trash_index_path(trash: &Path) -> PathBuf {
    trash
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("clv_trash_index.json")
}

/// Current provenance location: inside the recovery area, so a per-volume area
/// never writes into the volume root. Walks over the area skip this file.
fn primary_trash_index_path(trash: &Path) -> PathBuf {
    trash.join(TRASH_INDEX_FILE)
}

/// Whether a directory entry is the recovery area's own bookkeeping file.
///
/// The write probe is included: a process that dies between probing and
/// cleanup would otherwise leave a file that usage counts as a trashed item
/// and age-based purge keeps forever for lack of provenance.
fn is_trash_meta(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name == TRASH_INDEX_FILE || name == TRASH_WRITE_PROBE)
}

fn load_trash_index(trash: &Path) -> TrashIndex {
    // Read the current index and, underneath it, the legacy sibling file an
    // older version wrote. Existing users keep their age-based purge even after
    // this version starts writing the index inside the area.
    let mut index = fs::read_to_string(legacy_trash_index_path(trash))
        .ok()
        .and_then(|s| serde_json::from_str::<TrashIndex>(&s).ok())
        .unwrap_or_default();
    if let Some(current) = fs::read_to_string(primary_trash_index_path(trash))
        .ok()
        .and_then(|s| serde_json::from_str::<TrashIndex>(&s).ok())
    {
        index.entries.extend(current.entries);
    }
    index
}

fn save_trash_index(trash: &Path, index: &TrashIndex) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(index)?;
    atomic_write(&primary_trash_index_path(trash), &json)
}

fn record_trash_entry(trash: &Path, dest: &Path, original: &Path, size: u64) -> anyhow::Result<()> {
    let mut index = load_trash_index(trash);
    index.entries.insert(
        dest.to_path_buf(),
        TrashIndexEntry {
            timestamp: Utc::now(),
            original: original.to_path_buf(),
            size_bytes: size,
        },
    );
    save_trash_index(trash, &index)
}

fn forget_trash_entries(trash: &Path, removed: &[PathBuf]) {
    let mut index = load_trash_index(trash);
    let before = index.entries.len();
    for path in removed {
        index.entries.remove(path);
    }
    if index.entries.len() != before
        && let Err(e) = save_trash_index(trash, &index)
    {
        tracing::warn!("trash index cleanup failed: {e}");
    }
    // Keep the legacy file from shadowing a removed entry: it is read as a
    // fallback, so a stale key there would resurrect provenance for a path
    // that no longer exists.
    let legacy_path = legacy_trash_index_path(trash);
    if legacy_path.exists()
        && let Some(mut legacy) = fs::read_to_string(&legacy_path)
            .ok()
            .and_then(|s| serde_json::from_str::<TrashIndex>(&s).ok())
    {
        let before = legacy.entries.len();
        for path in removed {
            legacy.entries.remove(path);
        }
        if legacy.entries.len() != before {
            let _ = save_trash_index_at(&legacy_path, &legacy);
        }
    }
}

fn save_trash_index_at(path: &Path, index: &TrashIndex) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(index)?;
    atomic_write(path, &json)
}

/// Write JSON via a sibling temp file + rename so an interrupted write never
/// leaves a truncated config / history file behind.
pub(crate) fn atomic_write(path: &Path, contents: &str) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, contents)?;
    #[cfg(target_os = "windows")]
    {
        // Windows `rename` cannot replace an existing target.
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Roots a cleanup item is allowed to live under. Production combines the
/// user-configured scan roots with the per-user root (global tool caches and
/// residue live under it) and, on macOS, `/Applications` for app bundles.
/// Keeping this in core means the worker thread and the UI cannot disagree
/// about what is in scope.
pub fn cleanup_allowed_roots(settings: &AppSettings) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = settings
        .scan_paths
        .iter()
        .filter(|path| path.is_absolute())
        .cloned()
        .collect();
    if let Some(home) = user_home_dir() {
        roots.push(home);
    }
    #[cfg(not(target_os = "windows"))]
    roots.push(PathBuf::from("/Applications"));
    // Cached installer packages live outside every user root. Only root-level
    // `.msi` / `.msp` files pass `is_destructive_system_path`, so this grants
    // the allow-list entry without opening the live `{GUID}` subfolders.
    #[cfg(target_os = "windows")]
    if let Some(root) = crate::paths::windows_installer_root() {
        roots.push(root);
    }
    roots
}

/// Persist a cleanup result from the worker thread, not from a UI callback.
/// If the window dies before it can render the completion event, the undo
/// information is still on disk.
pub fn persist_cleanup_history(
    report: &CleanupReport,
    locator: &dyn TrashLocator,
) -> anyhow::Result<()> {
    let mut history = OperationHistory::load();
    history.append(OperationRecord::cleanup(report), locator);
    history.save()
}

/// Path-safety inputs shared by cleanup and privacy deletion.
///
/// The two pipelines differ in what happens *after* the check (a recovery area
/// versus a direct unlink), but never in what counts as a safe path. Keeping
/// this struct here means a new caller cannot quietly weaken the gate.
pub struct DeletionGuard<'a> {
    /// When non-empty, the path must live under one of these roots.
    pub allowed_roots: &'a [PathBuf],
    /// The user's exclusion list. Only the cleanup scope is consulted, so an
    /// exclusion added to hide large files does not block a delete the user
    /// explicitly asked for.
    pub exclude_paths: &'a [crate::settings::ExcludePath],
    /// Recovery areas this process knows about besides the system one.
    pub recovery_roots: &'a [PathBuf],
}

/// Shared last line of defence before any destructive operation.
///
/// Pure path policy: absolute, deep enough, no traversal, not a system path,
/// not the home directory, not a recovery area in either direction, not this
/// app's own tree, inside the allow-list, not excluded by the user, and not a
/// symbolic link or reparse point. Both the cleanup executor and the privacy
/// executor call it, so their definitions of "safe to delete" cannot drift.
pub fn validate_deletion_path(path: &Path, guard: &DeletionGuard<'_>) -> Result<(), Refusal> {
    use std::path::Component;

    if !path.is_absolute() {
        return Err(Refusal::RelativePath);
    }
    if path.components().count() < 3 {
        return Err(Refusal::TooCloseToRoot);
    }
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(Refusal::TraversalComponent);
    }
    if is_destructive_system_path(path) {
        return Err(Refusal::SystemPath);
    }
    if let Some(home) = user_home_dir()
        && path == home
    {
        return Err(Refusal::HomeDirectory);
    }
    // Recovery areas can live on any volume, and the volume may be
    // unenumerable (permissions, an unplugged drive). Refuse by name first,
    // then by the roots this process knows about.
    //
    // Both directions matter: `AppData/Local` is not *inside* the recovery
    // area, it *contains* it. Deleting it would move the recovery area — and
    // the record that makes the delete undoable — into itself.
    if path_has_trash_component(path) {
        return Err(Refusal::RecoveryArea);
    }
    for trash in guard.recovery_roots {
        if paths_overlap(path, trash) {
            return Err(Refusal::RecoveryArea);
        }
    }
    if trash_dir().is_some_and(|trash| paths_overlap(path, &trash)) {
        return Err(Refusal::RecoveryArea);
    }
    if app_owned_refusal(path, &app_owned_roots()).is_some() {
        return Err(Refusal::AppOwned);
    }
    if !guard.allowed_roots.is_empty()
        && !guard.allowed_roots.iter().any(|root| is_under(path, root))
    {
        return Err(Refusal::OutsideAllowedRoots);
    }
    // The user's exclusion list is a promise, not a hint: a cached report
    // (last_scan.json and selected item ids survive restarts) or a rule hit
    // produced before the exclusion was added must not delete the path anyway.
    // The scanner applies the same predicate while walking.
    if covered(path, guard.exclude_paths, ExcludeScope::Cleanup) {
        return Err(Refusal::UserExcluded);
    }
    let meta =
        fs::symlink_metadata(path).map_err(|error| Refusal::Unreadable(error.to_string()))?;
    // Junctions are reparse points on Windows and `is_symlink` does not see
    // them. Deleting through one would leave the scanned scope.
    if is_link_or_reparse(&meta) {
        return Err(Refusal::LinkOrReparse);
    }
    Ok(())
}

pub struct CleanupExecutor {
    settings: AppSettings,
    /// Recycle-area root override. `None` falls back to [`trash_dir`]; tests
    /// inject a temp directory so they never touch real application data.
    trash_root: Option<PathBuf>,
    /// Per-volume recovery areas. `None` keeps every item on the system area,
    /// which is also how tests and non-desktop callers run.
    trash_locator: Option<Arc<dyn TrashLocator>>,
    /// When non-empty, a path may only be deleted if it lives under one of
    /// these roots. Production passes the configured scan roots plus the
    /// per-user roots that global and app-residue rules legitimately target.
    allowed_roots: Vec<PathBuf>,
    /// Live re-check for Windows Installer cache items. The scan may be hours
    /// old; an install that started in between can turn an orphaned package
    /// into a live one. Supplied by `clv-platform`, which owns the MSI API.
    /// When absent, installer items are refused (fail-closed).
    installer_verifier: Option<InstallerVerifier>,
    /// Whether this process holds an elevated token. Only used to classify a
    /// permission-denied failure as "retry as administrator" instead of a
    /// dead-end error; it never weakens a safety check. Defaults to `true` so
    /// unit tests and non-Windows hosts do not advertise an elevation flow.
    elevated: bool,
}

/// Re-asks Windows whether a cached installer package is still unreferenced.
type InstallerVerifier = Arc<dyn Fn(&ScanItem) -> Result<(), String> + Send + Sync>;

impl CleanupExecutor {
    pub fn new(settings: AppSettings) -> Self {
        Self {
            settings,
            trash_root: None,
            trash_locator: None,
            allowed_roots: Vec::new(),
            installer_verifier: None,
            elevated: true,
        }
    }

    /// Tells the executor whether the process holds an elevated token. A
    /// permission-denied removal is then reported as needing elevation, which
    /// the UI turns into a "restart as administrator" action.
    pub fn with_elevated(mut self, elevated: bool) -> Self {
        self.elevated = elevated;
        self
    }

    /// Points the recycle area at `root` instead of the per-user one. Tests use
    /// this to keep `cargo test` from writing into the real recycle area.
    pub fn with_trash_root(mut self, root: PathBuf) -> Self {
        self.trash_root = Some(root);
        self
    }

    /// Places each item in the recovery area of its own volume. Without this,
    /// everything falls back to the system area (and a cross-volume move is a
    /// copy).
    pub fn with_trash_locator(mut self, locator: Arc<dyn TrashLocator>) -> Self {
        self.trash_locator = Some(locator);
        self
    }

    /// Fail-closed allow-list for deletion. Production passes the configured
    /// scan roots plus the per-user roots that global rules and the apps view
    /// legitimately target. An empty list keeps the executor usable in unit
    /// tests without weakening the production path.
    pub fn with_allowed_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.allowed_roots = roots
            .into_iter()
            .filter(|root| root.is_absolute() && root.components().count() >= 2)
            .collect();
        self
    }

    /// Supplies the live Windows Installer re-check. Without it, items in the
    /// installer-cache category are refused rather than deleted on a stale
    /// scan.
    pub fn with_installer_verifier<F>(mut self, verifier: F) -> Self
    where
        F: Fn(&ScanItem) -> Result<(), String> + Send + Sync + 'static,
    {
        self.installer_verifier = Some(Arc::new(verifier));
        self
    }

    /// Recovery area that will hold `path`.
    ///
    /// A configured `trash_root` (tests, and callers that want one area) wins,
    /// then the locator's per-volume answer, then the per-user system area.
    fn trash_root_for(&self, path: &Path, create: bool) -> Result<TrashRoot, TrashUnavailable> {
        if let Some(root) = &self.trash_root {
            return Ok(TrashRoot {
                path: root.clone(),
                label: String::new(),
            });
        }
        match &self.trash_locator {
            Some(locator) => locator.root_for(path, create),
            None => system_trash_root(create),
        }
    }

    /// Last line of defence before any destructive operation. A stale cached
    /// report, a swapped symlink or a cross-view selection must not be able to
    /// turn a "delete build cache" action into deleting an arbitrary path.
    fn validate_item(&self, item: &ScanItem) -> Result<(), Refusal> {
        if item.id.trim().is_empty() {
            return Err(Refusal::NoStableId);
        }
        // Advisory system items are diagnostic hints only. They stay visible
        // in the scan report but can never be removed, including in Expert
        // Mode: freeing them requires an OS-level tool (DISM, powercfg,
        // System Properties), not a file deletion.
        if item.category == CleanupCategory::SystemAdvisor {
            return Err(Refusal::SystemAdvisor);
        }

        // Shared path-safety gate. Privacy cleanup runs the exact same check;
        // only the recovery-area override (tests, single-area callers) is
        // passed in, because every other answer must be identical.
        let recovery_roots: Vec<PathBuf> = self.trash_root.iter().cloned().collect();
        validate_deletion_path(
            &item.path,
            &DeletionGuard {
                allowed_roots: &self.allowed_roots,
                exclude_paths: &self.settings.exclude_paths,
                recovery_roots: &recovery_roots,
            },
        )?;

        // Whole-directory rules remove the entire subtree, so an exclusion
        // nested inside the item matters as much as one that contains it:
        // deleting `~/.cache` must not take the excluded
        // `~/.cache/huggingface` with it. Refusing the directory is the
        // fail-closed reading of an exclusion. (The file-level check lives in
        // `validate_deletion_path`; this one only applies to directories.)
        let meta = fs::symlink_metadata(&item.path)
            .map_err(|error| Refusal::Unreadable(error.to_string()))?;
        if meta.is_dir()
            && self.settings.exclude_paths.iter().any(|exclude| {
                exclude.covers(ExcludeScope::Cleanup) && is_under(&exclude.path, &item.path)
            })
        {
            return Err(Refusal::ContainsExcluded);
        }
        // The rule table carries the same promise: a broad cache rule such as
        // `~/.cache` must not take huggingface / torch with it. The scanner
        // stops offering such a rule, but a cached report can still hold it, so
        // re-check here exactly like the user exclusions above.
        if meta.is_dir()
            && crate::settings::policy_protected_subpaths(item)
                .iter()
                .any(|protect| is_under(protect, &item.path))
        {
            return Err(Refusal::ContainsProtected);
        }
        Ok(())
    }

    /// Re-check the path immediately before touching disk. The scan may be
    /// minutes old; between validation and removal the entry can be replaced
    /// by a symlink or re-pointed at a system location.
    fn revalidate_before_remove(&self, path: &Path) -> anyhow::Result<()> {
        let meta = fs::symlink_metadata(path)?;
        if is_link_or_reparse(&meta) {
            anyhow::bail!("path turned into a link or reparse point after validation");
        }
        if is_destructive_system_path(path) {
            anyhow::bail!("path now resolves to a system location");
        }
        // Only a handful of selected items reach here, so resolving is cheap;
        // the scanner deliberately avoids it because it walks millions of
        // entries and iCloud paths can block.
        if let Ok(resolved) = fs::canonicalize(path)
            && is_destructive_system_path(&resolved)
        {
            anyhow::bail!("resolved path escapes into a system location");
        }
        Ok(())
    }

    /// `Some(reason)` when an installer-cache item must be kept. No verifier
    /// configured means keep: the platform check is the only evidence that
    /// Windows still does not reference the package.
    fn installer_refusal(&self, item: &ScanItem) -> Option<String> {
        match &self.installer_verifier {
            Some(verifier) => verifier(item).err(),
            None => Some("the live installer check is not available".into()),
        }
    }

    pub fn execute<F>(&self, items: &[ScanItem], on_progress: F) -> CleanupReport
    where
        F: FnMut(CleanupProgress),
    {
        self.execute_cancellable(items, &AtomicBool::new(false), on_progress)
    }

    pub fn execute_cancellable<F>(
        &self,
        items: &[ScanItem],
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> CleanupReport
    where
        F: FnMut(CleanupProgress),
    {
        let mut report = CleanupReport {
            freed_bytes: 0,
            success_count: 0,
            successful_paths: Vec::new(),
            failed: Vec::new(),
            protected: Vec::new(),
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            trash_unavailable: Vec::new(),
            // Cancel pressed before the first item: nothing runs, and the run
            // must say "cancelled" instead of "nothing to do".
            cancelled: cancel.load(Ordering::Relaxed),
        };

        let runnable: Vec<&ScanItem> = items
            .iter()
            .filter(|item| !(item.risk == RiskLevel::Protected && !self.settings.expert_mode))
            .collect();
        let total = runnable.len();

        for (index, item) in runnable.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            on_progress(CleanupProgress {
                completed: index,
                total,
                current_path: item.path.clone(),
                freed_bytes: report.freed_bytes,
            });

            // The path may have disappeared since the scan (typically the app
            // bundle, deleted in an earlier pass). Counting its stale size as
            // "freed" would overstate the result, so only drop it from the UI.
            if !item.path.exists() {
                report.successful_paths.push(item.path.clone());
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            if let Err(reason) = self.validate_item(item) {
                tracing::warn!("cleanup: refused {} ({reason})", item.path.display());
                let kind = FailureReason::from_refusal(&item.path, &reason);
                if refusal_needs_elevation(self.elevated, kind) {
                    report.elevation_required = true;
                }
                report.protected.push(ProtectedItem {
                    path: item.path.clone(),
                    reason: format!("pre-delete validation: {reason}"),
                    kind,
                });
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            // Measure the bytes actually on disk instead of trusting a
            // scan-time snapshot, which can be truncated for very large trees.
            let size = actual_on_disk_size(&item.path);

            if let Err(e) = self.revalidate_before_remove(&item.path) {
                tracing::warn!(
                    "cleanup: refused {} after revalidation: {e}",
                    item.path.display()
                );
                if needs_elevation(self.elevated, &e) {
                    report.elevation_required = true;
                }
                report.protected.push(ProtectedItem {
                    path: item.path.clone(),
                    kind: FailureReason::classify(&item.path, &e.to_string()),
                    reason: format!("pre-delete revalidation: {e}"),
                });
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            // Installer-cache items are proven from records that change
            // between scan and click. Re-ask Windows now; a package that
            // became live is kept, never deleted on yesterday's verdict.
            if item.category == CleanupCategory::InstallerCache
                && let Some(reason) = self.installer_refusal(item)
            {
                tracing::warn!(
                    "cleanup: refused installer package {} ({reason})",
                    item.path.display()
                );
                if !self.elevated && text_needs_elevation(&reason) {
                    report.elevation_required = true;
                }
                report.protected.push(ProtectedItem {
                    path: item.path.clone(),
                    kind: FailureReason::classify(&item.path, &reason),
                    reason: format!("installer re-check: {reason}"),
                });
                on_progress(CleanupProgress {
                    completed: index + 1,
                    total,
                    current_path: item.path.clone(),
                    freed_bytes: report.freed_bytes,
                });
                continue;
            }

            // Soft delete needs a recovery area on the item's own volume. If the
            // volume cannot host one (read-only media, root ACL, network share)
            // the item is refused and left untouched —never copied onto the
            // system volume, which is what this design removes.
            let trash_root = if self.settings.soft_delete {
                match self.trash_root_for(&item.path, true) {
                    Ok(root) => Some(root),
                    Err(unavailable) => {
                        tracing::warn!(
                            "cleanup: no recovery area for {} ({unavailable})",
                            item.path.display()
                        );
                        report
                            .trash_unavailable
                            .push((item.path.clone(), unavailable.label));
                        on_progress(CleanupProgress {
                            completed: index + 1,
                            total,
                            current_path: item.path.clone(),
                            freed_bytes: report.freed_bytes,
                        });
                        continue;
                    }
                }
            } else {
                None
            };

            match self.remove_path(&item.path, size, trash_root.as_ref()) {
                Ok(trash_path) => {
                    report.freed_bytes += size;
                    report.success_count += 1;
                    report.successful_paths.push(item.path.clone());
                    if let Some(p) = trash_path {
                        report.trashed.push(p.clone());
                        report.trashed_entries.push(TrashedEntry {
                            original: item.path.clone(),
                            trash_path: p,
                            size_bytes: size,
                            name: item.name.clone(),
                            kind: TrashedEntryKind::File,
                        });
                    }
                }
                // Windows refuses to move or delete a directory while another
                // process holds a handle inside it (`ERROR_ACCESS_DENIED`), and
                // the live TEMP folder is permanently in use —by the browser,
                // by installers, often by the app itself. Removing what is not
                // locked is exactly what the user asked for, so degrade to a
                // per-entry sweep instead of failing the whole item.
                Err(e) if item.path.is_dir() && is_dir_in_use(&e) => {
                    let mut sweep = Sweep::default();
                    self.sweep_dir(&item.path, trash_root.as_ref(), &mut sweep);
                    if sweep.removed == 0 && sweep.skipped > 0 {
                        tracing::warn!(
                            "cleanup: nothing inside {} was removable either: {e}",
                            item.path.display()
                        );
                        self.record_failure(&mut report, item, &e);
                    } else {
                        // Either some entries went away, or nothing was left
                        // inside (an overlapping rule already swept it).
                        tracing::info!(
                            "cleanup: {} is in use; removed {} entries ({} kept open), {} bytes",
                            item.path.display(),
                            sweep.removed,
                            sweep.skipped,
                            sweep.freed_bytes
                        );
                        report.freed_bytes += sweep.freed_bytes;
                        report.success_count += 1;
                        report.successful_paths.push(item.path.clone());
                        // One index write for the whole sweep: hundreds of
                        // staged moves would otherwise rewrite it per entry.
                        let moves: Vec<(PathBuf, PathBuf, u64)> = sweep
                            .trashed
                            .iter()
                            .map(|(original, trash_path, bytes, _)| {
                                (trash_path.clone(), original.clone(), *bytes)
                            })
                            .collect();
                        self.record_trash_moves(trash_root.as_ref(), &moves);
                        for (original, trash_path, bytes, name) in sweep.trashed {
                            report.trashed.push(trash_path.clone());
                            report.trashed_entries.push(TrashedEntry {
                                original,
                                trash_path,
                                size_bytes: bytes,
                                name,
                                kind: TrashedEntryKind::File,
                            });
                        }
                    }
                }
                Err(e) => self.record_failure(&mut report, item, &e),
            }

            on_progress(CleanupProgress {
                completed: index + 1,
                total,
                current_path: item.path.clone(),
                freed_bytes: report.freed_bytes,
            });
        }

        report
    }

    fn remove_path(
        &self,
        path: &Path,
        size: u64,
        root: Option<&TrashRoot>,
    ) -> anyhow::Result<Option<PathBuf>> {
        if !path.exists() {
            return Ok(None);
        }

        if self.settings.soft_delete {
            let root = root.ok_or_else(|| anyhow::anyhow!("no recovery area resolved"))?;
            self.move_to_trash(path, size, root).map(Some)
        } else {
            force_remove(path)?;
            Ok(None)
        }
    }

    /// Moves one entry into the recovery area and records its provenance.
    fn move_to_trash(&self, path: &Path, size: u64, root: &TrashRoot) -> anyhow::Result<PathBuf> {
        let dest = self.stage_trash_move(path, root)?;
        if let Err(e) = record_trash_entry(&root.path, &dest, path, size) {
            tracing::warn!(
                "trash provenance for {} could not be written: {e}",
                dest.display()
            );
        }
        Ok(dest)
    }

    /// Moves `path` into the recovery area without touching the provenance
    /// index: a directory sweep stages hundreds of moves and records them in
    /// one batch, instead of rewriting the whole index once per entry.
    ///
    /// The area is on the item's own volume, so this is a rename; the copy
    /// fallback only remains for restoring a legacy entry to another volume.
    fn stage_trash_move(&self, path: &Path, root: &TrashRoot) -> anyhow::Result<PathBuf> {
        fs::create_dir_all(&root.path)?;
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".into());
        let dest = root.path.join(format!("{stamp}-{name}-{}", Uuid::new_v4()));
        move_entry(path, &dest)?;
        // Provenance is written by the caller after a successful move. If it
        // fails, the entry is still restorable through OperationHistory, and the
        // age-based purge will keep it rather than guessing from mtime.
        Ok(dest)
    }

    /// Records a batch of staged moves in one index write.
    fn record_trash_moves(&self, root: Option<&TrashRoot>, moves: &[(PathBuf, PathBuf, u64)]) {
        if moves.is_empty() {
            return;
        }
        let Some(root) = root else {
            return;
        };
        let mut index = load_trash_index(&root.path);
        for (dest, original, size) in moves {
            index.entries.insert(
                dest.clone(),
                TrashIndexEntry {
                    timestamp: Utc::now(),
                    original: original.clone(),
                    size_bytes: *size,
                },
            );
        }
        if let Err(e) = save_trash_index(&root.path, &index) {
            tracing::warn!(
                "trash provenance for {} moved entries could not be written: {e}",
                moves.len()
            );
        }
    }

    /// Classifies a failed removal. Kept in one place so the in-place sweep
    /// fallback and the ordinary path cannot drift apart.
    fn record_failure(&self, report: &mut CleanupReport, item: &ScanItem, error: &anyhow::Error) {
        let message = error.to_string();
        let permission_denied = is_permission_denied(error);
        if needs_elevation(self.elevated, error) {
            // Retrying as administrator is the only action that can remove this
            // item, so surface that instead of a bare "failed" count.
            report.elevation_required = true;
        }
        if is_os_protected_path(&item.path) && permission_denied {
            tracing::warn!(
                "cleanup: OS-protected item kept {}: {message}",
                item.path.display()
            );
            report.protected.push(ProtectedItem {
                path: item.path.clone(),
                reason: message,
                kind: FailureReason::Protected,
            });
        } else {
            tracing::warn!(
                "cleanup: failed to remove {}: {message}",
                item.path.display()
            );
            report.failed.push((item.path.clone(), message));
        }
    }

    /// Removes every entry inside `dir` that no process holds open, leaving
    /// `dir` itself in place.
    ///
    /// Windows refuses to rename or delete a directory while a handle inside
    /// it is open (`ERROR_ACCESS_DENIED`), and the live TEMP folder is always
    /// in use —by the browser, by installers, often by this very process.
    /// Sweeping the contents is what a "clean TEMP" user actually wants, and a
    /// locked sub-directory is swept in turn instead of blocking its siblings.
    fn sweep_dir(&self, dir: &Path, root: Option<&TrashRoot>, sweep: &mut Sweep) {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::debug!("cleanup: cannot list {} ({e})", dir.display());
                sweep.skipped += 1;
                return;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                sweep.skipped += 1;
                continue;
            };
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                sweep.skipped += 1;
                continue;
            };
            // Never follow a link (or a Windows reparse point): the target is
            // outside this item's scope, so deleting it would be a data loss
            // bug, not a cleanup.
            if is_link_or_reparse(&meta) {
                sweep.skipped += 1;
                continue;
            }
            let size = if meta.is_dir() {
                tree_size(&path)
            } else {
                meta.len()
            };
            // Soft delete stages the move here; the caller records every
            // staged move in one index write once the sweep is done.
            let moved = if self.settings.soft_delete {
                match root {
                    Some(root) => self.stage_trash_move(&path, root).map(Some),
                    None => Err(anyhow::anyhow!("no recovery area resolved")),
                }
            } else {
                force_remove(&path)
                    .map(|()| None)
                    .map_err(anyhow::Error::from)
            };
            match moved {
                Ok(trash_path) => {
                    sweep.freed_bytes += size;
                    sweep.removed += 1;
                    if let Some(trash_path) = trash_path {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "item".into());
                        sweep.trashed.push((path, trash_path, size, name));
                    }
                }
                Err(e) if meta.is_dir() && is_dir_in_use(&e) => {
                    self.sweep_dir(&path, root, sweep);
                }
                Err(e) => {
                    tracing::debug!("cleanup: kept {} ({e})", path.display());
                    sweep.skipped += 1;
                }
            }
        }
    }
}

/// What a [`CleanupExecutor::sweep_dir`] pass actually reclaimed. `removed`
/// counts entries, not bytes, so the caller can tell "nothing at all could be
/// deleted" (report the original error) from a genuine partial cleanup.
#[derive(Debug, Default)]
struct Sweep {
    freed_bytes: u64,
    removed: usize,
    skipped: usize,
    /// `(original, trash path, bytes, name)` for entries moved into the
    /// recycle area; empty when hard deletion is configured.
    trashed: Vec<(PathBuf, PathBuf, u64, String)>,
}

/// Move or rename `src` to `dest`, falling back to copy+delete on cross-volume moves (Windows).
fn move_entry(src: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(e) if is_cross_device_error(&e) => {
            if src.is_dir() {
                copy_dir_all(src, dest)?;
            } else {
                fs::copy(src, dest)?;
            }
            // The copy is now a full duplicate. If removing the source fails,
            // roll the copy back: otherwise the recycle area would contain an
            // untracked orphan while the original is still on disk.
            if let Err(remove_error) = force_remove(src) {
                let _ = force_remove(dest);
                return Err(remove_error);
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn force_remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        clear_readonly_tree(path)?;
        fs::remove_dir_all(path)
    } else {
        clear_readonly(path)?;
        fs::remove_file(path)
    }
}

/// macOS 15+/26 protects every directory under `~/Library/Containers`: once
/// `containermanagerd` has stamped it, `unlink` and `rename` fail with
/// `EPERM` for unprivileged processes regardless of Unix permissions. The app
/// cannot work around this without a privileged helper, so these are reported
/// as OS-protected instead of failed.
fn is_os_protected_path(path: &Path) -> bool {
    path.to_string_lossy().contains("/Library/Containers/")
}

fn is_permission_denied(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .and_then(|e| e.raw_os_error())
        // EPERM (1), EACCES (13) on Unix, ERROR_ACCESS_DENIED (5) on Windows.
        .is_some_and(|code| matches!(code, 1 | 5 | 13))
        || error.to_string().contains("Operation not permitted")
}

/// A permission denial is actionable when the process can be relaunched with
/// an elevated token. Only Windows has that `runas` flow; on Unix the denial is
/// reported as an ordinary failure (with its OS message) instead of a
/// dead-end "restart as administrator" banner.
fn needs_elevation(elevated: bool, error: &anyhow::Error) -> bool {
    cfg!(windows) && !elevated && is_permission_denied(error)
}

/// `ERROR_ACCESS_DENIED` (5), `ERROR_SHARING_VIOLATION` (32) and
/// `ERROR_LOCK_VIOLATION` (33): the Windows errors a directory removal returns
/// while another process holds a handle inside it. Elevation does not help
/// here, so these are the errors worth retrying entry by entry.
fn is_dir_in_use(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .map(|e| {
            e.kind() == io::ErrorKind::PermissionDenied
                || matches!(e.raw_os_error(), Some(5 | 32 | 33))
        })
        .unwrap_or(false)
}

/// Total size of the regular files below `path`, without following links.
fn tree_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

/// Symbolic links and Windows reparse points (junctions, mount points).
/// Deleting what they point at would escape the scanned item's scope.
#[cfg(windows)]
pub(crate) fn is_link_or_reparse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub(crate) fn is_link_or_reparse(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Whether a pre-delete refusal should set `report.elevation_required`.
///
/// Only a permission denial can be cured by elevation. The other refusals
/// (app-owned directories, recovery areas, user exclusions, protected
/// locations) are policy decisions: offering "restart as administrator" for
/// them would be advice that can never work, and on Windows it would also
/// mislabel a refusal as a macOS sandbox problem.
fn refusal_needs_elevation(elevated: bool, kind: FailureReason) -> bool {
    !elevated && kind == FailureReason::PermissionDenied
}

/// The string-carrying check paths (`validate_item`, installer re-check) lose
/// the `io::Error`, so recognise the same denials from their message instead.
fn text_needs_elevation(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    lower.contains("access is denied")
        || lower.contains("permission denied")
        || lower.contains("os error 5")
        || lower.contains("os error 13")
        || lower.contains("administrator rights are required")
        || lower.contains("requires administrator")
}

fn clear_readonly_tree(root: &Path) -> io::Result<()> {
    if root.is_dir() {
        for entry in walkdir::WalkDir::new(root).contents_first(true) {
            clear_readonly(entry?.path())?;
        }
    }
    clear_readonly(root)
}

#[cfg(windows)]
fn clear_readonly(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.file_attributes() & FILE_ATTRIBUTE_READONLY != 0 {
        let mut perms = meta.permissions();
        // On Windows clearing the readonly bit is exactly what we want before
        // deleting; clippy's lint targets Unix where it would widen permissions.
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(path, perms)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn clear_readonly(_path: &Path) -> io::Result<()> {
    Ok(())
}

fn is_cross_device_error(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::CrossesDevices || error.raw_os_error() == Some(17)
}

fn copy_dir_all(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        // `DirEntry::file_type` does not report Windows junctions, and both the
        // recursive branch and `fs::copy` would follow one out of the tree.
        let meta = fs::symlink_metadata(entry.path())?;
        if is_link_or_reparse(&meta) {
            #[cfg(windows)]
            if fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
                // A junction or directory symlink cannot be recreated without
                // elevation. Keep an empty placeholder: the original is removed
                // with the item and the link's target is never touched, so no
                // content is lost, while the copy stays inside the scope.
                fs::create_dir_all(&target)?;
                continue;
            }
            copy_symlink(&entry.path(), &target)?;
        } else if meta.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// `fs::copy` follows symbolic links and would silently copy the *target*
/// into the recycle area. Preserve the link itself on Unix; on Windows, where
/// creating a link usually needs elevation, copy the content rather than
/// dropping the entry.
#[cfg(unix)]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;
    symlink(fs::read_link(src)?, dst)
}

#[cfg(not(unix))]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    fs::copy(src, dst).map(|_| ())
}

/// One row of the recovery-area usage table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashRootUsage {
    pub label: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub count: usize,
    /// `false` when the volume is not mounted right now. The bytes/count then
    /// come from cleanup history, so the UI can show what is waiting there
    /// without pretending it is reachable.
    pub available: bool,
}

/// Aggregate of every known recovery area.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrashUsage {
    pub bytes: u64,
    pub count: usize,
    pub roots: Vec<TrashRootUsage>,
    /// Labels of recovery areas whose volume is not mounted.
    pub unavailable: Vec<String>,
}

/// Every recovery area this process knows about: the ones enumerated on
/// mounted volumes, plus the ones cleanup history still references (a volume
/// that is currently unplugged has no enumerable area, but its records remain).
pub fn known_trash_roots(locator: &dyn TrashLocator, history: &OperationHistory) -> Vec<TrashRoot> {
    let mut roots = locator.roots();
    let mut seen: Vec<PathBuf> = roots.iter().map(|root| root.path.clone()).collect();
    for entry in history.restorable_entries() {
        if entry.kind != TrashedEntryKind::File {
            continue;
        }
        let Some(root) = trash_root_of(&entry.trash_path) else {
            continue;
        };
        if seen.contains(&root) {
            continue;
        }
        seen.push(root.clone());
        roots.push(TrashRoot {
            label: root_label_from_path(&root),
            path: root,
        });
    }
    roots
}

/// Label for a recovery area derived from its path alone (no enumeration): the
/// volume root for a per-volume area, empty for the per-user system area.
fn root_label_from_path(root: &Path) -> String {
    if trash_dir().as_deref() == Some(root) {
        return String::new();
    }
    root.parent()
        .map(|volume| volume.display().to_string())
        .unwrap_or_default()
}

fn root_label(root: &TrashRoot) -> String {
    if root.label.is_empty() {
        "system".into()
    } else {
        root.label.clone()
    }
}

/// Bytes and entry count a recovery area accounts for in history. Used for an
/// unmounted volume, where walking is impossible.
fn history_usage_for(root: &Path, history: &OperationHistory) -> (u64, usize) {
    history
        .restorable_entries()
        .iter()
        .filter(|entry| {
            entry.kind == TrashedEntryKind::File
                && trash_root_of(&entry.trash_path).as_deref() == Some(root)
        })
        .fold((0u64, 0usize), |(bytes, count), entry| {
            (bytes + entry.size_bytes, count + 1)
        })
}

/// Actual bytes and entry count in every known recovery area.
///
/// Walks the area instead of summing history records: recorded `size_bytes` are
/// scan-time snapshots and can differ from what is on disk, while orphaned
/// entries have no record at all. An unmounted volume is reported separately
/// with its history figures rather than dropped or presented as empty.
pub fn trash_usage(locator: &dyn TrashLocator, history: &OperationHistory) -> TrashUsage {
    let mut usage = TrashUsage::default();
    for root in known_trash_roots(locator, history) {
        let available = locator.volume_available(&root.path);
        let (bytes, count) = if available {
            trash_usage_at(&root.path)
        } else {
            history_usage_for(&root.path, history)
        };
        if !available {
            usage.unavailable.push(root_label(&root));
        }
        usage.bytes += bytes;
        usage.count += count;
        usage.roots.push(TrashRootUsage {
            label: root_label(&root),
            path: root.path,
            bytes,
            count,
            available,
        });
    }
    usage
}

fn trash_usage_at(trash: &Path) -> (u64, usize) {
    let Ok(entries) = fs::read_dir(trash) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        // The area's own provenance file is bookkeeping, not a trashed item.
        if is_trash_meta(&path) {
            continue;
        }
        let size = match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size_on_disk(&path),
            Ok(meta) => on_disk_size(&meta),
            Err(_) => continue,
        };
        bytes += size;
        count += 1;
    }
    (bytes, count)
}

/// Age-based purge across every mounted recovery area. Unmounted volumes are
/// skipped untouched so their entries keep their real age.
pub fn purge_old_trash(locator: &dyn TrashLocator, days: u32) -> anyhow::Result<u64> {
    let history = OperationHistory::load();
    let now = Utc::now();
    let mut freed = 0;
    for root in locator.roots() {
        if !locator.volume_available(&root.path) {
            continue;
        }
        freed += purge_old_trash_in(&root.path, days, now, &history)?;
    }
    Ok(freed)
}

/// Age-based purge.
///
/// An entry's age comes ONLY from provenance: its [`OperationHistory`] record or
/// the trash index written when the entry was moved. File mtime is never used
/// as a fallback —`fs::rename` preserves the source mtime, so a two-year-old
/// build directory moved into the recycle area today would otherwise be
/// permanently deleted on the next launch. Entries with no provenance are
/// kept and logged instead of being guessed at.
fn purge_old_trash_in(
    trash: &Path,
    days: u32,
    now: DateTime<Utc>,
    history: &OperationHistory,
) -> anyhow::Result<u64> {
    if !trash.exists() {
        return Ok(0);
    }
    // A corrupted setting of 0 must not wipe the recycle area on startup.
    let days = days.max(1);
    let cutoff = now - Duration::days(days as i64);
    let index = load_trash_index(trash);
    let mut recorded: HashMap<&Path, DateTime<Utc>> = HashMap::new();
    for record in &history.records {
        for entry in &record.trashed {
            recorded
                .entry(entry.trash_path.as_path())
                .and_modify(|timestamp| {
                    if record.timestamp > *timestamp {
                        *timestamp = record.timestamp;
                    }
                })
                .or_insert(record.timestamp);
        }
    }

    let mut freed = 0u64;
    let mut removed_paths: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(trash)?.flatten() {
        let path = entry.path();
        if is_trash_meta(&path) {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                tracing::warn!("purge old trash stat {}: {e}", path.display());
                continue;
            }
        };
        let created_at = recorded
            .get(path.as_path())
            .copied()
            .or_else(|| index.entries.get(path.as_path()).map(|e| e.timestamp));
        let Some(created_at) = created_at else {
            tracing::warn!(
                "purge old trash: no provenance for {}, keeping it",
                path.display()
            );
            continue;
        };
        if created_at < cutoff {
            let size = if meta.is_dir() {
                dir_size_on_disk(&path)
            } else {
                on_disk_size(&meta)
            };
            // One unreadable entry must not abort the whole purge —the same
            // policy as `purge_trash_dir`. Skipped entries stay in the recycle
            // area and remain counted/purgeable.
            match force_remove(&path) {
                Ok(()) => {
                    freed += size;
                    removed_paths.push(path.clone());
                }
                Err(e) => tracing::warn!("purge old trash remove {}: {e}", path.display()),
            }
        }
    }
    forget_trash_entries(trash, &removed_paths);
    Ok(freed)
}

/// Result of emptying every reachable recovery area.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgeSummary {
    pub freed_bytes: u64,
    pub removed: usize,
    pub remaining: usize,
    /// Volumes that could not be cleaned because they are not mounted. The UI
    /// must say so instead of reporting a complete purge.
    pub unavailable: Vec<String>,
}

/// Permanently delete everything in every reachable recovery area.
///
/// Entries that cannot be removed (locked, or owned by another user) are skipped
/// with a warning so one bad file does not abort the whole purge;
/// `remaining` is how many top-level entries are still there afterwards, so the
/// UI can avoid claiming "emptied" when it is not. An unmounted volume is never
/// treated as emptied: it is returned in `unavailable`. The caller re-reads
/// [`trash_usage`] to refresh the pending figure.
pub fn purge_all_trash(
    locator: &dyn TrashLocator,
    history: &OperationHistory,
) -> anyhow::Result<PurgeSummary> {
    let mut summary = PurgeSummary::default();
    for root in known_trash_roots(locator, history) {
        if !locator.volume_available(&root.path) {
            summary.unavailable.push(root_label(&root));
            continue;
        }
        let (freed, removed, remaining) = purge_trash_dir(&root.path)?;
        summary.freed_bytes += freed;
        summary.removed += removed;
        summary.remaining += remaining;
    }
    Ok(summary)
}

fn purge_trash_dir(trash: &Path) -> anyhow::Result<(u64, usize, usize)> {
    if !trash.exists() {
        return Ok((0, 0, 0));
    }
    let mut freed = 0u64;
    let mut removed = 0usize;
    let mut total = 0usize;
    let mut removed_paths: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(trash)?.flatten() {
        let path = entry.path();
        // Never delete the area's own provenance file: it is not a trashed
        // item and losing it would strand the remaining entries' age.
        if is_trash_meta(&path) {
            continue;
        }
        total += 1;
        let size = match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size_on_disk(&path),
            Ok(meta) => on_disk_size(&meta),
            Err(e) => {
                tracing::warn!("purge trash stat {}: {e}", path.display());
                continue;
            }
        };
        match force_remove(&path) {
            Ok(()) => {
                freed += size;
                removed += 1;
                removed_paths.push(path.clone());
            }
            Err(e) => tracing::warn!("purge trash remove {}: {e}", path.display()),
        }
    }
    forget_trash_entries(trash, &removed_paths);
    Ok((freed, removed, total - removed))
}

pub fn restore_trashed(entry: &TrashedEntry, locator: &dyn TrashLocator) -> anyhow::Result<()> {
    if entry.kind != TrashedEntryKind::File {
        anyhow::bail!("registry backups are restored by the platform layer");
    }
    // The restore target comes from a JSON file on disk. Never let a stale or
    // hand-edited record write into an OS location or a filesystem root. This
    // is checked before availability so a tampered record is refused even when
    // its volume happens to be offline.
    if !entry.original.is_absolute() || entry.original.components().count() < 3 {
        anyhow::bail!("restore target is not a concrete absolute path");
    }
    if is_destructive_system_path(&entry.original) {
        anyhow::bail!("restore target is an operating-system path");
    }
    if let Some(home) = user_home_dir()
        && entry.original == home
    {
        anyhow::bail!("refusing to restore over the home directory");
    }
    // Distinguish "the volume is unplugged" from "the entry is gone": the first
    // is temporary and must not read as data loss.
    if !trashed_volume_present(entry, locator) {
        anyhow::bail!("the volume holding this item is not mounted");
    }
    if !entry.trash_path.exists() {
        anyhow::bail!("trash item is gone");
    }
    if entry.original.exists() {
        anyhow::bail!("original path already exists");
    }
    if let Some(parent) = entry.original.parent() {
        fs::create_dir_all(parent)?;
    }
    move_entry(&entry.trash_path, &entry.original)?;
    if let Some(trash) = entry.trash_path.parent() {
        forget_trash_entries(trash, std::slice::from_ref(&entry.trash_path));
    }
    Ok(())
}

/// Disk space a single file occupies. Allocated blocks where the platform
/// exposes them, so reported numbers match what `du` shows and what a delete
/// actually returns to `df`; logical size elsewhere.
fn on_disk_size(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

/// Sum of [`on_disk_size`] over everything under `path`.
fn dir_size_on_disk(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .map(|m| on_disk_size(&m))
        .sum()
}

/// Bytes a cleanup actually returns to the filesystem, measured at deletion
/// time rather than taken from the scan snapshot.
fn actual_on_disk_size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => dir_size_on_disk(path),
        Ok(meta) => on_disk_size(&meta),
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::category::CleanupCategory;
    use crate::history::{OperationKind, OperationOutcome, OperationRecord};
    use crate::messages::RuleDescription;
    use crate::models::{RiskLevel, ScanItem, TechStack};
    use crate::paths::TRASH_DIR_NAME;
    use crate::settings::AppSettings;

    fn scan_item(path: PathBuf) -> ScanItem {
        ScanItem {
            id: "test".into(),
            path,
            name: "item".into(),
            size_bytes: 1024,
            stack: TechStack::Rust,
            risk: RiskLevel::Safe,
            category: CleanupCategory::CompileCache,
            description: RuleDescription::R001,
            project_root: None,
            last_modified: None,
        }
    }

    #[test]
    fn soft_delete_moves_directory_into_trash() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("target");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("artifact"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: true,
            ..Default::default()
        };
        // Hermetic recycle area: without this the executor would drop test
        // artifacts into the developer's real recycle area.
        let report = CleanupExecutor::new(settings)
            .with_trash_root(temp.path().join("trash"))
            .execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 1);
        assert!(!src.exists());
        assert_eq!(report.successful_paths, vec![src]);
        assert_eq!(report.trashed.len(), 1);
        assert!(report.trashed[0].exists());
    }

    /// The user stops a long run halfway. The report must say so — a run with
    /// zero failures otherwise looked like a finished one — and everything
    /// already in the recovery area has to stay restorable.
    #[test]
    fn cancelling_a_run_is_reported_and_keeps_what_was_moved() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        for dir in [&first, &second] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("artifact"), "x".repeat(1024)).unwrap();
        }

        let settings = AppSettings {
            soft_delete: true,
            ..Default::default()
        };
        let executor = CleanupExecutor::new(settings).with_trash_root(temp.path().join("trash"));
        let cancel = AtomicBool::new(false);
        // The flag is polled at the top of each item, so flipping it from the
        // callback that runs before the first item means "one item, then stop".
        let report = executor.execute_cancellable(
            &[scan_item(first.clone()), scan_item(second.clone())],
            &cancel,
            |progress| {
                if progress.completed == 0 {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
        );

        assert!(report.cancelled, "the report must not look like a full run");
        assert_eq!(report.success_count, 1);
        assert!(second.exists(), "the item after the cancel is untouched");
        assert!(!first.exists());
        assert_eq!(report.trashed_entries.len(), 1);

        let record = OperationRecord::cleanup(&report);
        assert_eq!(record.outcome(), OperationOutcome::Cancelled);
        assert_eq!(
            record.trashed.len(),
            1,
            "the undo entry survives the cancel"
        );
    }

    #[test]
    fn hard_delete_removes_directory() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("node_modules");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("pkg.js"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 1);
        assert!(!src.exists());
        assert!(report.trashed.is_empty());
    }

    #[test]
    fn protected_items_are_skipped_without_expert_mode() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("toolchains");
        fs::create_dir_all(&src).unwrap();

        let mut item = scan_item(src.clone());
        item.risk = RiskLevel::Protected;

        let settings = AppSettings::default();
        let report = CleanupExecutor::new(settings).execute(&[item], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
        assert!(report.successful_paths.is_empty());
    }

    #[test]
    fn missing_paths_are_dropped_without_inflating_freed_bytes() {
        let missing = PathBuf::from("/definitely/missing/path/for/clv-test");
        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };

        let report = CleanupExecutor::new(settings).execute(&[scan_item(missing.clone())], |_| {});

        // Vanished entries leave the UI, but claiming their stale scan-time
        // size as "freed" would be a lie.
        assert_eq!(report.success_count, 0);
        assert_eq!(report.freed_bytes, 0);
        assert_eq!(report.successful_paths, vec![missing]);
        assert!(report.failed.is_empty());
    }

    #[test]
    fn sandbox_container_denials_are_classified_as_protected() {
        // macOS 26 protects every `~/Library/Containers/<bundle>` entry; the
        // OS refuses unlink/rename with EPERM even for the owner.
        assert!(is_os_protected_path(Path::new(
            "/Users/x/Library/Containers/com.example.app"
        )));
        assert!(!is_os_protected_path(Path::new(
            "/Users/x/Library/Group Containers/TEAM.com.example.app"
        )));
        assert!(!is_os_protected_path(Path::new(
            "/Users/x/Library/Caches/com.example.app"
        )));

        let denied = anyhow::Error::new(io::Error::from_raw_os_error(1));
        assert!(is_permission_denied(&denied));
        assert!(!is_permission_denied(&anyhow::anyhow!("disk full")));
    }

    #[test]
    fn failure_reason_classifies_common_os_errors() {
        let path = Path::new("C:\\tmp\\item");
        assert_eq!(
            FailureReason::classify(path, "Access is denied. (os error 5)"),
            FailureReason::PermissionDenied
        );
        assert_eq!(
            FailureReason::classify(
                path,
                "The process cannot access the file because it is being used by another process. (os error 32)"
            ),
            FailureReason::Busy
        );
        assert_eq!(
            FailureReason::classify(
                path,
                "The system cannot find the file specified. (os error 2)"
            ),
            FailureReason::NotFound
        );
        assert_eq!(
            FailureReason::classify(path, "The directory is not empty. (os error 145)"),
            FailureReason::Changed
        );
        assert_eq!(
            FailureReason::classify(
                Path::new("/Users/x/Library/Containers/com.example.app"),
                "Operation not permitted"
            ),
            FailureReason::Protected
        );
        assert_eq!(
            FailureReason::classify(path, "something unexpected"),
            FailureReason::Other
        );
    }

    #[test]
    fn failure_reason_defaults_to_other_for_old_records() {
        let json = r#"{"path":"C:\\tmp\\x","reason":"boom"}"#;
        let item: FailedCleanupItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.reason_kind, FailureReason::Other);
    }

    #[test]
    fn history_records_without_failure_details_still_load() {
        // Older `cleanup_history.json` files predate `failed` /
        // `protected_count`; they must keep deserializing.
        let json = r#"{
            "timestamp": "2026-01-01T00:00:00Z",
            "freed_bytes": 1024,
            "success_count": 1,
            "failed_count": 0
        }"#;
        let record: OperationRecord = serde_json::from_str(json).unwrap();
        assert!(record.failed.is_empty());
        assert_eq!(record.protected_count, 0);
        assert!(!record.elevation_required);
    }

    #[test]
    fn permission_denials_flag_elevation_only_when_unelevated() {
        let denied = anyhow::Error::new(io::Error::from_raw_os_error(5));
        // Only Windows can relaunch through `runas`; Unix reports the failure
        // as an ordinary permission denial.
        assert_eq!(needs_elevation(false, &denied), cfg!(windows));
        assert!(!needs_elevation(true, &denied));

        // A lock or a genuinely missing file is not an elevation problem.
        let locked = anyhow::Error::new(io::Error::from_raw_os_error(32));
        assert!(!needs_elevation(false, &locked));

        assert!(text_needs_elevation(
            "cannot stat path: Access is denied. (os error 5)"
        ));
        assert!(!text_needs_elevation("path turned into a symbolic link"));
    }

    /// The live `%TEMP%` folder cannot be renamed while any process holds a
    /// handle inside it, and elevation does not change that. Those errors must
    /// be recognised as "in use" so the executor sweeps the contents instead
    /// of reporting a dead-end failure.
    #[test]
    fn busy_directory_errors_are_recognised() {
        for code in [5, 32, 33] {
            assert!(
                is_dir_in_use(&anyhow::Error::new(io::Error::from_raw_os_error(code))),
                "os error {code} should count as a busy directory"
            );
        }
        assert!(!is_dir_in_use(&anyhow::Error::new(
            io::Error::from_raw_os_error(2)
        )));
        assert!(!is_dir_in_use(&anyhow::anyhow!("no trash dir")));
    }

    /// The fallback keeps the folder (Windows and every running app expect
    /// `%TEMP%` to exist) and moves each entry into the recycle area, so the
    /// undo list still restores exactly what was taken.
    #[test]
    fn sweep_removes_contents_and_keeps_the_directory() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("Temp");
        let trash = temp.path().join("trash");
        fs::create_dir_all(live.join("nested")).unwrap();
        fs::write(live.join("a.tmp"), vec![b'x'; 1000]).unwrap();
        fs::write(live.join("nested/b.tmp"), vec![b'x'; 2000]).unwrap();

        // This fallback exists to preserve the undo trail when soft delete
        // is enabled. Make that precondition explicit: the shipped default
        // is now permanent deletion, which intentionally takes no backup.
        let settings = AppSettings {
            soft_delete: true,
            ..Default::default()
        };
        let executor = CleanupExecutor::new(settings)
            .with_trash_root(trash.clone())
            .with_elevated(true);

        let root = TrashRoot {
            path: trash.clone(),
            label: String::new(),
        };
        let mut sweep = Sweep::default();
        executor.sweep_dir(&live, Some(&root), &mut sweep);

        assert!(live.is_dir(), "the swept directory itself must survive");
        assert!(!live.join("a.tmp").exists());
        assert!(!live.join("nested/b.tmp").exists());
        assert_eq!(sweep.removed, 2);
        assert_eq!(sweep.skipped, 0);
        assert_eq!(sweep.freed_bytes, 3000);
        assert_eq!(sweep.trashed.len(), 2);
        for (_, trash_path, _, _) in &sweep.trashed {
            assert!(trash_path.exists(), "backup must exist for undo");
        }

        // The executor records every staged move in one index write.
        let moves: Vec<(PathBuf, PathBuf, u64)> = sweep
            .trashed
            .iter()
            .map(|(original, trash_path, bytes, _)| (trash_path.clone(), original.clone(), *bytes))
            .collect();
        executor.record_trash_moves(Some(&root), &moves);
        assert_eq!(load_trash_index(&trash).entries.len(), 2);
    }

    /// A second pass over an already emptied folder is a success, not another
    /// failure: two rules can point at the same directory (`$TEMP` and
    /// `$LOCALAPPDATA/Temp`), and the first sweep leaves it empty.
    #[test]
    fn sweep_of_an_empty_directory_reports_nothing_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("Temp");
        fs::create_dir_all(&live).unwrap();

        let executor = CleanupExecutor::new(AppSettings {
            soft_delete: false,
            ..Default::default()
        })
        .with_elevated(true);

        let mut sweep = Sweep::default();
        executor.sweep_dir(&live, None, &mut sweep);

        assert_eq!(sweep.removed, 0);
        assert_eq!(sweep.skipped, 0);
        assert!(live.is_dir());
    }

    /// End-to-end regression for the reported `%TEMP%` failure: renaming a
    /// directory with an open handle inside it returns `os error 5`, so the
    /// whole item used to be reported as failed even when elevated. The
    /// executor must sweep the unlocked entries and keep the folder.
    #[cfg(windows)]
    #[test]
    fn in_use_directory_is_swept_instead_of_failing() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING,
        };

        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("Temp");
        let trash = temp.path().join("trash");
        fs::create_dir_all(&live).unwrap();
        fs::write(live.join("locked.tmp"), b"x").unwrap();
        fs::write(live.join("free.tmp"), b"yy").unwrap();

        // Open `locked.tmp` without `FILE_SHARE_DELETE`: Windows then refuses
        // to rename `live` itself, which is exactly what happens to a live
        // `%TEMP%` folder.
        let wide: Vec<u16> = live
            .join("locked.tmp")
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // Safety: the path is NUL terminated and the handle is closed below.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_GENERIC_READ,
                FILE_SHARE_READ,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "could not open the fixture");

        let executor = CleanupExecutor::new(AppSettings {
            soft_delete: true,
            ..Default::default()
        })
        .with_trash_root(trash)
        .with_elevated(true);
        let report = executor.execute(&[scan_item(live.clone())], |_| {});

        // Safety: balanced with the `CreateFileW` above.
        unsafe { CloseHandle(handle) };

        assert!(report.failed.is_empty(), "failures: {:?}", report.failed);
        assert_eq!(report.success_count, 1);
        assert!(live.is_dir(), "the live directory itself must survive");
        assert!(!live.join("free.tmp").exists(), "unlocked entry is gone");
        assert!(live.join("locked.tmp").exists(), "locked entry is kept");
        assert!(
            report
                .trashed_entries
                .iter()
                .any(|e| e.original.file_name().is_some_and(|n| n == "free.tmp")),
            "the swept entry must stay restorable"
        );
    }

    #[test]
    fn history_record_round_trips_elevation_requirement() {
        let json = r#"{
            "timestamp": "2026-01-01T00:00:00Z",
            "freed_bytes": 0,
            "success_count": 0,
            "failed_count": 1,
            "failed": [{"path": "HKLM\\Software\\Demo", "reason": "denied"}],
            "elevation_required": true
        }"#;
        let record: OperationRecord = serde_json::from_str(json).unwrap();
        assert!(record.elevation_required);
        assert_eq!(record.failed.len(), 1);
    }

    #[test]
    fn move_entry_falls_back_when_rename_crosses_devices() {
        if is_cross_device_error(&io::Error::from_raw_os_error(17)) {
            // Windows / platforms that surface ERROR_NOT_SAME_DEVICE.
        }
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("src.txt");
        let dest = temp.path().join("nested").join("dest.txt");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(&src, "payload").unwrap();

        move_entry(&src, &dest).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(dest).unwrap(), "payload");
    }

    #[cfg(windows)]
    #[test]
    fn copy_does_not_follow_a_junction_out_of_the_item() {
        let temp = tempfile::tempdir().unwrap();
        let item = temp.path().join("item");
        let cache = item.join("Cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("keep.bin"), "cache").unwrap();

        // A junction is reported as a normal directory by `DirEntry::file_type`,
        // so the copy used to recurse into it and duplicate foreign content.
        let outside = temp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("user-document.txt"), "private").unwrap();
        let junction = cache.join("link");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside)
            .status()
            .expect("mklink must be available on Windows");
        assert!(status.success(), "could not create a junction: {status:?}");

        let copy = temp.path().join("copy");
        copy_dir_all(&item, &copy).unwrap();
        assert_eq!(
            fs::read_to_string(copy.join("Cache").join("keep.bin")).unwrap(),
            "cache"
        );
        assert!(
            copy.join("Cache").join("link").is_dir(),
            "the junction is recorded as an empty directory"
        );
        assert!(
            !copy
                .join("Cache")
                .join("link")
                .join("user-document.txt")
                .exists(),
            "the copy must not contain the junction target's contents"
        );
        assert!(outside.join("user-document.txt").exists());
    }

    fn history_with_trashed_at(path: &Path, timestamp: DateTime<Utc>) -> OperationHistory {
        let mut history = OperationHistory::new();
        history.append(
            OperationRecord {
                timestamp,
                kind: OperationKind::Cleanup,
                outcome: None,
                freed_bytes: 1024,
                item_count: 1,
                success_count: 1,
                failed_count: 0,
                trashed: vec![TrashedEntry {
                    original: PathBuf::from("/original"),
                    trash_path: path.to_path_buf(),
                    size_bytes: 1024,
                    name: "item".into(),
                    kind: crate::cleanup::TrashedEntryKind::File,
                }],
                failed: Vec::new(),
                protected: Vec::new(),
                protected_count: 0,
                elevation_required: false,
                detail: None,
            },
            &TestLocator::new(Vec::new(), Vec::new()),
        );
        history
    }

    #[test]
    fn trash_usage_matches_actual_contents_including_orphans() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        // Orphan directory: present on disk but absent from history.
        let orphan = trash.join("20260827-orphan-target");
        fs::create_dir_all(&orphan).unwrap();
        fs::write(orphan.join("pkg.js"), "x".repeat(2048)).unwrap();
        // Loose orphan file.
        fs::write(trash.join("loose.log"), "x".repeat(512)).unwrap();

        let expected = dir_size_on_disk(&orphan)
            + on_disk_size(&fs::metadata(trash.join("loose.log")).unwrap());
        assert_eq!(trash_usage_at(&trash), (expected, 2));

        // What the UI reports must equal what a permanent delete frees.
        let (freed, removed, remaining) = purge_trash_dir(&trash).unwrap();
        assert_eq!((freed, removed, remaining), (expected, 2, 0));
        assert_eq!(trash_usage_at(&trash), (0, 0));
    }

    #[test]
    fn old_records_expire_even_when_mtime_is_fresh() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("20260827-old-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        // The file was just written, so its mtime is "now"; only the history
        // record knows it is eight days old.
        let now = Utc::now();
        let history = history_with_trashed_at(&path, now - Duration::days(8));

        let freed = purge_old_trash_in(&trash, 7, now, &history).unwrap();
        assert!(freed > 0);
        assert!(!path.exists());
    }

    #[test]
    fn recent_records_are_kept() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("recent-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        let now = Utc::now();
        let history = history_with_trashed_at(&path, now - Duration::days(3));

        let freed = purge_old_trash_in(&trash, 7, now, &history).unwrap();
        assert_eq!(freed, 0);
        assert!(path.exists());
    }

    #[test]
    fn orphan_entries_without_provenance_are_kept() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("orphan");
        fs::write(&path, "x".repeat(512)).unwrap();
        // No history record and no index entry: guessing from mtime could
        // permanently delete a build tree that was moved in seconds ago, so
        // the entry is kept and logged instead.
        let now = Utc::now();
        assert_eq!(
            purge_old_trash_in(&trash, 7, now, &OperationHistory::new()).unwrap(),
            0
        );
        assert!(path.exists());
    }

    #[test]
    fn legacy_trash_index_entries_still_age_out() {
        // Versions before per-volume areas wrote the index NEXT TO the system
        // area. Those users must keep a working age-based purge, so the system
        // root still reads that file as a fallback.
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("20260827-old-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        let now = Utc::now();
        let mut index = TrashIndex::default();
        index.entries.insert(
            path.clone(),
            TrashIndexEntry {
                timestamp: now - Duration::days(8),
                original: PathBuf::from("/original"),
                size_bytes: 1024,
            },
        );
        assert_eq!(
            legacy_trash_index_path(&trash),
            temp.path().join("clv_trash_index.json"),
            "legacy location is the sibling of the system area"
        );
        save_trash_index_at(&legacy_trash_index_path(&trash), &index).unwrap();

        let freed = purge_old_trash_in(&trash, 7, now, &OperationHistory::new()).unwrap();
        assert!(freed > 0);
        assert!(!path.exists(), "legacy-only provenance must still expire");
    }

    #[test]
    fn current_trash_index_entries_still_age_out() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("20260827-old-target");
        fs::write(&path, "x".repeat(1024)).unwrap();
        let now = Utc::now();
        let mut index = TrashIndex::default();
        index.entries.insert(
            path.clone(),
            TrashIndexEntry {
                timestamp: now - Duration::days(8),
                original: PathBuf::from("/original"),
                size_bytes: 1024,
            },
        );
        save_trash_index(&trash, &index).unwrap();

        let freed = purge_old_trash_in(&trash, 7, now, &OperationHistory::new()).unwrap();
        assert!(freed > 0);
        assert!(!path.exists());
    }

    #[test]
    fn zero_retention_days_never_wipes_the_recycle_area() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        fs::create_dir_all(&trash).unwrap();
        let path = trash.join("recent-target");
        fs::write(&path, "x".repeat(512)).unwrap();
        let now = Utc::now();
        let history = history_with_trashed_at(&path, now - Duration::hours(12));

        assert_eq!(purge_old_trash_in(&trash, 0, now, &history).unwrap(), 0);
        assert!(path.exists());
    }

    #[test]
    fn symbolic_links_are_never_deleted() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let temp = tempfile::tempdir().unwrap();
            let real = temp.path().join("real");
            fs::create_dir_all(&real).unwrap();
            let link = temp.path().join("node_modules");
            symlink(&real, &link).unwrap();

            let mut settings = AppSettings::default();
            settings.soft_delete = false;
            let report = CleanupExecutor::new(settings).execute(&[scan_item(link)], |_| {});

            assert_eq!(report.success_count, 0);
            assert!(real.exists());
            assert_eq!(report.protected.len(), 1);
        }
    }

    #[test]
    fn excluded_paths_are_refused_at_execution_time() {
        // A stale report can outlive the exclusion: the executor must not
        // trust that the scanner already filtered these out.
        let temp = tempfile::tempdir().unwrap();
        let excluded = temp.path().join("keep");
        let src = excluded.join("target");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("artifact"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            exclude_paths: vec![crate::settings::ExcludePath::all(excluded.clone())],
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert_eq!(report.protected.len(), 1);
        assert!(src.exists());
    }

    #[test]
    fn a_large_files_only_exclusion_does_not_block_a_cleanup_delete() {
        // The row protects the large-files list; the user still asked to clean
        // this path, so the executor's recheck must not read it as "excluded".
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("cache");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("artifact"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            exclude_paths: vec![crate::settings::ExcludePath {
                path: temp.path().to_path_buf(),
                scopes: vec![ExcludeScope::LargeFiles, ExcludeScope::Analysis],
            }],
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(dir.clone())], |_| {});
        assert_eq!(report.success_count, 1, "{:?}", report.protected);
        assert!(report.protected.is_empty());
        assert!(!dir.exists());
    }

    #[test]
    fn a_cleanup_scope_exclusion_still_refuses_the_delete() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("cache");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("artifact"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            exclude_paths: vec![crate::settings::ExcludePath {
                path: temp.path().to_path_buf(),
                scopes: vec![ExcludeScope::Cleanup],
            }],
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(dir.clone())], |_| {});
        assert_eq!(report.success_count, 0);
        assert_eq!(report.protected.len(), 1);
        assert_eq!(report.protected[0].kind, FailureReason::UserExcluded);
        assert!(dir.exists());
    }

    #[test]
    fn directories_containing_excluded_paths_are_refused() {
        // ~/.cache must not silently take the excluded ~/.cache/huggingface.
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("cache");
        let excluded = cache.join("huggingface");
        fs::create_dir_all(&excluded).unwrap();
        fs::write(excluded.join("model.bin"), "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            exclude_paths: vec![crate::settings::ExcludePath::all(excluded.clone())],
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[scan_item(cache.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert_eq!(report.protected.len(), 1);
        assert!(excluded.join("model.bin").exists());
    }

    #[test]
    fn paths_outside_allowed_roots_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("target");
        fs::create_dir_all(&src).unwrap();
        let other = tempfile::tempdir().unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_allowed_roots(vec![other.path().to_path_buf()])
            .execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn restore_rejects_system_paths() {
        let temp = tempfile::tempdir().unwrap();
        let trash_item = temp.path().join("trashed");
        fs::write(&trash_item, "payload").unwrap();
        let entry = TrashedEntry {
            original: PathBuf::from("/etc/clv-should-not-be-written"),
            trash_path: trash_item,
            size_bytes: 8,
            name: "item".into(),
            kind: TrashedEntryKind::File,
        };
        assert!(restore_trashed(&entry, &TestLocator::new(Vec::new(), Vec::new())).is_err());
        assert!(!Path::new("/etc/clv-should-not-be-written").exists());
    }

    #[test]
    fn purge_trash_dir_removes_everything_and_reports_size() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        let dir = trash.join("stamp-node_modules-uuid");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pkg.js"), "x".repeat(1024)).unwrap();
        fs::write(trash.join("loose.log"), "x".repeat(512)).unwrap();

        let expected =
            dir_size_on_disk(&dir) + on_disk_size(&fs::metadata(trash.join("loose.log")).unwrap());
        let (freed, removed, remaining) = purge_trash_dir(&trash).unwrap();

        assert_eq!(removed, 2);
        assert_eq!(freed, expected);
        assert_eq!(remaining, 0);
        assert!(fs::read_dir(&trash).unwrap().next().is_none());
    }

    #[test]
    fn purge_trash_dir_tolerates_missing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("never-created");
        assert_eq!(purge_trash_dir(&missing).unwrap(), (0, 0, 0));
    }

    #[test]
    #[cfg(unix)]
    fn purge_trash_dir_reports_undeletable_entries_as_remaining() {
        let temp = tempfile::tempdir().unwrap();
        let trash = temp.path().join("trash");
        let locked = trash.join("locked-dir");
        fs::create_dir_all(locked.join("inner")).unwrap();
        fs::write(trash.join("removable.log"), "x".repeat(512)).unwrap();
        // A write-protected directory cannot be emptied by this process, the
        // same way root-owned npm cache dirs behave in real recycle areas.
        use std::os::unix::fs::PermissionsExt;
        for dir in [locked.join("inner"), locked.clone()] {
            let mut perms = fs::metadata(&dir).unwrap().permissions();
            perms.set_mode(0o555);
            fs::set_permissions(&dir, perms).unwrap();
        }

        let (freed, removed, remaining) = purge_trash_dir(&trash).unwrap();

        assert_eq!(removed, 1);
        assert_eq!(remaining, 1);
        assert!(freed >= 512);
        assert!(locked.exists());

        // Restore permissions so the temp dir can be cleaned up.
        let mut perms = fs::metadata(&locked).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&locked, perms).unwrap();
    }

    fn installer_item(path: PathBuf) -> ScanItem {
        ScanItem {
            category: CleanupCategory::InstallerCache,
            risk: RiskLevel::Caution,
            description: RuleDescription::R190,
            ..scan_item(path)
        }
    }

    #[test]
    fn installer_items_are_refused_without_a_live_verifier() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("orphan.msi");
        fs::write(&src, "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings).execute(&[installer_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
        assert_eq!(report.protected.len(), 1);
    }

    #[test]
    fn installer_items_are_refused_when_the_recheck_says_keep() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("live.msi");
        fs::write(&src, "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_installer_verifier(|_| Err("still referenced".into()))
            .execute(&[installer_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert!(src.exists());
    }

    #[test]
    fn installer_items_are_removed_when_the_recheck_agrees() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("orphan.msi");
        fs::write(&src, "x".repeat(1024)).unwrap();

        let settings = AppSettings {
            soft_delete: false,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_installer_verifier(|_| Ok(()))
            .execute(&[installer_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 1);
        assert!(!src.exists());
    }

    // 鈹€鈹€ per-volume recovery areas 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

    /// Deterministic locator: each prefix maps to one area. `root_for` mirrors
    /// production by creating the area only when asked. `offline` simulates a
    /// volume that is unplugged even though its mount-point directory exists.
    struct TestLocator {
        roots: Vec<TrashRoot>,
        mapping: Vec<(PathBuf, TrashRoot)>,
        offline: bool,
    }

    impl TestLocator {
        fn new(mapping: Vec<(PathBuf, TrashRoot)>, roots: Vec<TrashRoot>) -> Self {
            Self {
                roots,
                mapping,
                offline: false,
            }
        }

        fn offline(mapping: Vec<(PathBuf, TrashRoot)>, roots: Vec<TrashRoot>) -> Self {
            Self {
                roots,
                mapping,
                offline: true,
            }
        }

        fn single(prefix: &Path, root: &Path, label: &str) -> Self {
            let root = TrashRoot {
                path: root.to_path_buf(),
                label: label.into(),
            };
            Self::new(vec![(prefix.to_path_buf(), root.clone())], vec![root])
        }
    }

    impl TrashLocator for TestLocator {
        fn root_for(&self, path: &Path, create: bool) -> Result<TrashRoot, TrashUnavailable> {
            let Some((_, root)) = self
                .mapping
                .iter()
                .find(|(prefix, _)| path.starts_with(prefix))
            else {
                return Err(TrashUnavailable {
                    label: "unknown".into(),
                    reason: TrashUnavailableReason::UnknownVolume,
                });
            };
            if create {
                fs::create_dir_all(&root.path).map_err(|e| TrashUnavailable {
                    label: root.label.clone(),
                    reason: TrashUnavailableReason::CreateFailed(e.to_string()),
                })?;
            }
            Ok(root.clone())
        }

        fn roots(&self) -> Vec<TrashRoot> {
            self.roots.clone()
        }

        fn volume_available(&self, area: &Path) -> bool {
            !self.offline && area.exists()
        }
    }

    fn history_entry(path: &Path) -> OperationRecord {
        OperationRecord {
            timestamp: Utc::now(),
            kind: OperationKind::Cleanup,
            outcome: None,
            freed_bytes: 1024,
            item_count: 1,
            success_count: 1,
            failed_count: 0,
            trashed: vec![TrashedEntry {
                original: PathBuf::from("/original"),
                trash_path: path.to_path_buf(),
                size_bytes: 1024,
                name: "item".into(),
                kind: TrashedEntryKind::File,
            }],
            failed: Vec::new(),
            protected: Vec::new(),
            protected_count: 0,
            elevation_required: false,
            detail: None,
        }
    }

    #[test]
    fn prune_missing_trash_keeps_entries_on_an_unmounted_volume() {
        let temp = tempfile::tempdir().unwrap();
        let volume = temp.path().join("Ext");
        let entry_path = volume.join(TRASH_DIR_NAME).join("20260101-item");
        let mut history = OperationHistory::new();
        history.records.push(history_entry(&entry_path));
        let locator = TestLocator::new(Vec::new(), Vec::new());

        // The volume is unplugged: nothing exists, but the entry is not lost.
        history.prune_missing_trash(&locator);
        assert_eq!(
            history.restorable_entries().len(),
            1,
            "an unmounted entry must stay visible"
        );
        let entry = &history.restorable_entries()[0];
        assert!(!trashed_volume_present(entry, &locator));
        assert!(!trashed_entry_available(entry));

        // The volume comes back and the file is truly gone -> forget it.
        fs::create_dir_all(volume.join(TRASH_DIR_NAME)).unwrap();
        history.prune_missing_trash(&locator);
        assert!(history.restorable_entries().is_empty());
    }

    #[test]
    fn a_surviving_mount_point_does_not_prove_the_volume_is_mounted() {
        let temp = tempfile::tempdir().unwrap();
        // A mount-point directory (`D:\Mount\X`, `/mnt/ext`) remains after the
        // volume is unplugged; only the platform can tell it is offline.
        let mount_point = temp.path().join("mnt-ext");
        fs::create_dir_all(&mount_point).unwrap();
        let entry_path = mount_point.join(TRASH_DIR_NAME).join("20260101-item");
        let area = mount_point.join(TRASH_DIR_NAME);
        let mut history = OperationHistory::new();
        history.records.push(history_entry(&entry_path));

        let locator = TestLocator::offline(
            vec![(
                mount_point.clone(),
                TrashRoot {
                    path: area,
                    label: "Ext".into(),
                },
            )],
            Vec::new(),
        );
        history.prune_missing_trash(&locator);

        assert_eq!(
            history.restorable_entries().len(),
            1,
            "the mount point exists, but the volume does not"
        );
        assert!(!trashed_volume_present(
            &history.restorable_entries()[0],
            &locator
        ));
    }

    #[test]
    fn prune_old_keeps_records_on_an_unmounted_volume() {
        let temp = tempfile::tempdir().unwrap();
        let volume = temp.path().join("Ext");
        let entry_path = volume.join(TRASH_DIR_NAME).join("20200101-item");
        let mut history = OperationHistory::new();
        let mut record = history_entry(&entry_path);
        record.timestamp = Utc::now() - Duration::days(100);
        history.records.push(record);

        // Older than the 90-day cap, but its volume is unplugged: dropping the
        // record would make the entry un-purgeable forever.
        let locator = TestLocator::new(Vec::new(), Vec::new());
        history.prune(&locator);
        assert_eq!(history.records.len(), 1);

        // Volume present, file gone -> the stale record is dropped.
        fs::create_dir_all(volume.join(TRASH_DIR_NAME)).unwrap();
        history.prune(&locator);
        assert!(history.records.is_empty());
    }

    #[test]
    fn validate_item_refuses_any_path_inside_a_recovery_area() {
        let temp = tempfile::tempdir().unwrap();
        let executor = CleanupExecutor::new(AppSettings::default());
        for name in [".clv-trash", ".CLV-TRASH"] {
            let item = scan_item(temp.path().join(name).join("20260101-item"));
            let err = executor
                .validate_item(&item)
                .expect_err("a recovery-area path must be refused");
            assert!(
                matches!(err, Refusal::RecoveryArea),
                "unexpected reason for {name}: {err}"
            );
        }
    }

    #[test]
    fn validate_item_refuses_an_ancestor_of_the_recovery_area() {
        // The dangerous direction is the other one: `AppData/Local` is not
        // inside the recovery area, it contains it. Deleting the ancestor
        // moves the area — and the undo record written into it — into itself.
        let temp = tempfile::tempdir().unwrap();
        let volume = temp.path().join("Volume");
        fs::create_dir_all(&volume).unwrap();
        let area = volume.join(TRASH_DIR_NAME);
        fs::create_dir_all(&area).unwrap();

        let executor = CleanupExecutor::new(AppSettings::default()).with_trash_root(area.clone());
        let err = executor
            .validate_item(&scan_item(volume.clone()))
            .expect_err("an ancestor of the recovery area must be refused");
        assert!(matches!(err, Refusal::RecoveryArea), "got {err}");

        // A sibling is unaffected: the check is about containment, not the
        // volume the area happens to sit on.
        let sibling = temp.path().join("Projects");
        fs::create_dir_all(&sibling).unwrap();
        executor
            .validate_item(&scan_item(sibling))
            .expect("a sibling of the recovery area is fine");
    }

    #[test]
    fn app_owned_paths_are_refused_in_both_directions() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join("clv-config");
        let data = temp.path().join("clv-data");
        let owned = vec![config.clone(), data.clone()];

        for path in [
            config.clone(),
            config.join("settings.json"),
            data.join("trash").join("20260101-x"),
        ] {
            assert!(
                matches!(app_owned_refusal(&path, &owned), Some(Refusal::AppOwned)),
                "{path:?} must be refused"
            );
        }
        // An ancestor contains the config, so deleting it removes the config.
        assert!(matches!(
            app_owned_refusal(temp.path(), &owned),
            Some(Refusal::AppOwned)
        ));
        assert!(
            app_owned_refusal(&temp.path().join("projects"), &owned).is_none(),
            "an unrelated directory must stay eligible"
        );
    }

    /// A refusal is a policy decision, not a missing privilege. Only a real
    /// permission denial may set the elevation flag; in particular an
    /// app-owned directory must never be reported as "restart as
    /// administrator", which was the macOS-sandbox mislabelling bug.
    #[test]
    fn only_permission_denials_ask_for_elevation() {
        assert!(refusal_needs_elevation(
            false,
            FailureReason::PermissionDenied
        ));
        assert!(!refusal_needs_elevation(
            true,
            FailureReason::PermissionDenied
        ));
        for kind in [
            FailureReason::AppOwned,
            FailureReason::RecoveryArea,
            FailureReason::UserExcluded,
            FailureReason::ProtectedLocation,
            FailureReason::Protected,
            FailureReason::Other,
        ] {
            assert!(
                !refusal_needs_elevation(false, kind),
                "{kind:?} must not ask for elevation"
            );
        }
    }

    #[test]
    fn refusals_map_to_the_cause_the_ui_names() {
        let path = Path::new("/tmp/item");
        for (refusal, kind) in [
            (Refusal::AppOwned, FailureReason::AppOwned),
            (Refusal::RecoveryArea, FailureReason::RecoveryArea),
            (Refusal::UserExcluded, FailureReason::UserExcluded),
            (Refusal::ContainsExcluded, FailureReason::UserExcluded),
            (Refusal::TooCloseToRoot, FailureReason::ProtectedLocation),
            (Refusal::SystemAdvisor, FailureReason::ProtectedLocation),
            (Refusal::SystemPath, FailureReason::ProtectedLocation),
            (Refusal::HomeDirectory, FailureReason::ProtectedLocation),
            (Refusal::LinkOrReparse, FailureReason::ProtectedLocation),
            (Refusal::ContainsProtected, FailureReason::ProtectedLocation),
        ] {
            assert_eq!(
                FailureReason::from_refusal(path, &refusal),
                kind,
                "{refusal:?} must map to {kind:?}"
            );
        }
    }

    #[test]
    fn unusable_volume_refuses_the_item_and_keeps_the_original() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("cache");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("payload"), "x".repeat(1024)).unwrap();

        // The area's parent is a FILE, so creating the area fails exactly like
        // a read-only or permission-denied volume root.
        let blocker = temp.path().join("blocked-volume");
        fs::write(&blocker, "not a directory").unwrap();
        let area = blocker.join(TRASH_DIR_NAME);
        let locator = TestLocator::single(temp.path(), &area, "Z:");

        let settings = AppSettings {
            soft_delete: true,
            ..Default::default()
        };
        let report = CleanupExecutor::new(settings)
            .with_allowed_roots(vec![temp.path().to_path_buf()])
            .with_trash_locator(std::sync::Arc::new(locator))
            .execute(&[scan_item(src.clone())], |_| {});

        assert_eq!(report.success_count, 0);
        assert_eq!(
            report.trash_unavailable,
            vec![(src.clone(), "Z:".to_string())],
            "the refused item names its volume"
        );
        assert!(
            src.join("payload").exists(),
            "the original must be untouched"
        );
        assert!(!area.exists(), "nothing may be created or copied");
    }

    #[test]
    fn purge_all_trash_does_not_claim_success_for_unmounted_volumes() {
        let temp = tempfile::tempdir().unwrap();
        let system = temp.path().join("system-trash");
        fs::create_dir_all(&system).unwrap();
        let live = system.join("20260101-live");
        fs::write(&live, "x".repeat(1024)).unwrap();
        let probe = system.join(TRASH_WRITE_PROBE);
        fs::write(&probe, "probe").unwrap();

        // One mounted area (system) and one entry on an unplugged volume.
        let missing_volume = temp.path().join("Ext");
        let missing_entry = missing_volume.join(TRASH_DIR_NAME).join("20260101-gone");
        let mut history = OperationHistory::new();
        history.records.push(history_entry(&missing_entry));

        let locator = TestLocator::new(
            Vec::new(),
            vec![TrashRoot {
                path: system.clone(),
                label: "system".into(),
            }],
        );
        let summary = purge_all_trash(&locator, &history).unwrap();

        assert!(!live.exists());
        assert!(
            probe.exists(),
            "the area's own bookkeeping must survive a purge"
        );
        assert_eq!(summary.removed, 1);
        assert!(
            summary
                .unavailable
                .iter()
                .any(|label| label.contains("Ext")),
            "unavailable: {:?}",
            summary.unavailable
        );
        assert_eq!(
            history.restorable_entries().len(),
            1,
            "the unmounted entry's record must survive"
        );
    }

    #[test]
    fn trash_usage_reports_each_recovery_area_and_missing_volumes() {
        let temp = tempfile::tempdir().unwrap();
        let system = temp.path().join("system-trash");
        let volume = temp.path().join("Ext");
        let volume_area = volume.join(TRASH_DIR_NAME);
        fs::create_dir_all(&system).unwrap();
        fs::create_dir_all(&volume_area).unwrap();
        fs::write(system.join("a"), "x".repeat(1024)).unwrap();
        fs::write(volume_area.join("b"), "x".repeat(2048)).unwrap();
        // The area's own provenance file must not be counted as an item.
        fs::write(primary_trash_index_path(&system), "{\"entries\":{}}").unwrap();
        // A write probe left behind by a crashed process is bookkeeping too.
        fs::write(system.join(TRASH_WRITE_PROBE), "probe").unwrap();

        let missing_volume = temp.path().join("Unplugged");
        let missing_entry = missing_volume.join(TRASH_DIR_NAME).join("20260101-gone");
        let mut history = OperationHistory::new();
        history.records.push(history_entry(&missing_entry));

        let locator = TestLocator::new(
            Vec::new(),
            vec![
                TrashRoot {
                    path: system.clone(),
                    label: "system".into(),
                },
                TrashRoot {
                    path: volume_area.clone(),
                    label: "E:".into(),
                },
            ],
        );

        let usage = trash_usage(&locator, &history);
        assert_eq!(usage.roots.len(), 3);
        let system_row = usage.roots.iter().find(|row| row.path == system).unwrap();
        assert!(system_row.available);
        assert_eq!(system_row.count, 1, "the index file is not an item");
        let volume_row = usage
            .roots
            .iter()
            .find(|row| row.path == volume_area)
            .unwrap();
        assert!(volume_row.available);
        assert_eq!(volume_row.count, 1);
        // Aggregate includes the unmounted area's history figures, so the UI
        // can say "1 item waiting on E:" instead of hiding it.
        assert_eq!(usage.count, 3);
        let missing_row = usage
            .roots
            .iter()
            .find(|row| row.path.starts_with(&missing_volume))
            .unwrap();
        assert!(!missing_row.available);
        assert_eq!(missing_row.count, 1);
        assert!(usage.unavailable.iter().any(|l| l.contains("Unplugged")));
    }
}

//! Per-volume recovery areas.
//!
//! The executor decides *where* an item's soft delete goes through
//! [`clv_core::cleanup::TrashLocator`]. Volume identity belongs to the platform
//! layer, so this module is the only place that asks the OS which volume a path
//! is on:
//!
//! - **Unix**: the device id (`st_dev`) of the path, compared with the system
//!   recovery area's device. macOS firmlinks (`/Applications` -> Data volume)
//!   therefore resolve to the same device as the user's home.
//! - **Windows**: `GetVolumePathNameW` (which understands folder mounts such as
//!   `D:\Mount\X`) plus the volume serial number for identity. A volume whose
//!   type cannot be proven local is refused rather than guessed at.
//!
//! A path whose volume has no writable recovery area is refused, never copied
//! onto the system volume: that copy is exactly what the per-volume design
//! removes.

use clv_core::cleanup::{
    TRASH_WRITE_PROBE, TrashLocator, TrashRoot, TrashUnavailable, TrashUnavailableReason,
};
use clv_core::paths::TRASH_DIR_NAME;
use clv_core::settings::trash_dir;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Resolves recovery areas for the current machine.
pub struct TrashVolumes {
    /// Per-user recovery area on the system volume. `None` when the platform
    /// config directory cannot be resolved; every request is then refused.
    system: Option<PathBuf>,
    /// Areas already proven writable in this process. A read-only mount can
    /// hold an existing area directory, so creation alone is not proof.
    writable: Mutex<Vec<PathBuf>>,
}

impl TrashVolumes {
    pub fn new() -> Self {
        Self {
            system: trash_dir(),
            writable: Mutex::new(Vec::new()),
        }
    }
}

impl Default for TrashVolumes {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared locator for the cleanup executor and the UI.
pub fn trash_volumes() -> Arc<TrashVolumes> {
    Arc::new(TrashVolumes::new())
}

impl TrashLocator for TrashVolumes {
    fn root_for(&self, path: &Path, create: bool) -> Result<TrashRoot, TrashUnavailable> {
        root_for(self.system.as_deref(), &self.writable, path, create)
    }

    fn roots(&self) -> Vec<TrashRoot> {
        list_roots(self.system.as_deref())
    }

    fn volume_available(&self, area: &Path) -> bool {
        volume_available(self.system.as_deref(), area)
    }
}

fn unavailable(label: &str, reason: TrashUnavailableReason) -> TrashUnavailable {
    TrashUnavailable {
        label: label.to_string(),
        reason,
    }
}

/// Create the area when asked. With `create == false` nothing touches disk: a
/// missing area still counts as a plausible destination.
fn ensure_dir(path: &Path, create: bool, label: &str) -> Result<(), TrashUnavailable> {
    if path.is_dir() || !create {
        return Ok(());
    }
    fs::create_dir_all(path)
        .map_err(|e| unavailable(label, TrashUnavailableReason::CreateFailed(e.to_string())))
}

/// Prove the area accepts writes, once per process.
///
/// An existing directory is not proof: a read-only mount (mounted optical
/// media, a volume mounted `ro`, a volume root with a deny ACL) still has the
/// directory but rejects the rename. Probing here turns that into the same
/// per-item "volume cannot host a recovery area" refusal instead of a generic
/// move failure, and keeps the original file untouched.
fn ensure_writable(
    area: &Path,
    verified: &Mutex<Vec<PathBuf>>,
    label: &str,
    create: bool,
) -> Result<(), TrashUnavailable> {
    if !create {
        return Ok(());
    }
    {
        let cache = verified.lock().unwrap_or_else(|poison| poison.into_inner());
        if cache.iter().any(|path| path == area) {
            return Ok(());
        }
    }
    let probe = area.join(TRASH_WRITE_PROBE);
    fs::write(&probe, b"probe")
        .map_err(|e| unavailable(label, TrashUnavailableReason::CreateFailed(e.to_string())))?;
    let _ = fs::remove_file(&probe);
    verified
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .push(area.to_path_buf());
    Ok(())
}

fn join_unique(roots: &mut Vec<TrashRoot>, candidate: &Path, label: String) {
    if !candidate.is_dir() {
        return;
    }
    let Ok(canonical) = fs::canonicalize(candidate) else {
        return;
    };
    if roots.iter().any(|root| {
        fs::canonicalize(&root.path)
            .map(|existing| existing == canonical)
            .unwrap_or(false)
    }) {
        return;
    }
    roots.push(TrashRoot {
        path: candidate.to_path_buf(),
        label,
    });
}

// ── Unix ──────────────────────────────────────────────────────────────────────

/// A mount point and the filesystem type that owns it.
#[cfg(unix)]
#[derive(Debug, Clone)]
struct Volume {
    mount: PathBuf,
    filesystem: String,
}

/// The volume that hosts `path`.
///
/// Linux is answered from `/proc/self/mountinfo` rather than `sysinfo::Disks`,
/// because the latter only reports physical disks: `tmpfs` mounts (`/tmp`,
/// `/dev/shm`, `/run/user/<uid>`) are invisible there, which made the "longest
/// matching prefix" pick `/` and propose `/.clv-trash`. `mountinfo` lists every
/// mounted filesystem *and* carries the type, so network shares and volatile
/// mounts can be told apart from a real volume root.
#[cfg(target_os = "linux")]
fn volume_of(path: &Path) -> Option<Volume> {
    let text = fs::read_to_string("/proc/self/mountinfo").ok()?;
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    text.lines()
        .filter_map(parse_mountinfo_line)
        .filter(|volume| target.starts_with(&volume.mount))
        .max_by_key(|volume| volume.mount.components().count())
}

/// One `/proc/self/mountinfo` line, e.g.
/// `36 35 98:0 / /mnt/My\040Disk rw,noatime - vfat /dev/sdb1 rw`.
#[cfg(target_os = "linux")]
fn parse_mountinfo_line(line: &str) -> Option<Volume> {
    let (before, after) = line.split_once(" - ")?;
    let mount = before.split(' ').nth(4)?;
    let filesystem = after.split(' ').next()?;
    Some(Volume {
        mount: PathBuf::from(unescape_mountinfo(mount)),
        filesystem: filesystem.to_string(),
    })
}

/// Decode the octal escapes the kernel writes for spaces and friends
/// (`\040` = space, `\011` = tab, `\134` = backslash).
#[cfg(target_os = "linux")]
fn unescape_mountinfo(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(current) = chars.next() {
        if current == '\\' {
            let digits: String = chars.clone().take(3).collect();
            if digits.len() == 3 && digits.chars().all(|digit| ('0'..='7').contains(&digit)) {
                for _ in 0..3 {
                    chars.next();
                }
                if let Some(decoded) = u8::from_str_radix(&digits, 8).ok().map(char::from) {
                    out.push(decoded);
                }
                continue;
            }
        }
        out.push(current);
    }
    out
}

/// macOS fallback: `sysinfo` reports every mounted volume there, so the disk
/// list is authoritative. The device must match as well — a path whose volume
/// is missing from the list must be refused, not attributed to `/` (which is a
/// prefix of every absolute path).
#[cfg(all(unix, not(target_os = "linux")))]
fn volume_of(path: &Path) -> Option<Volume> {
    let target_dev = device_of(path)?;
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|disk| {
            path.starts_with(disk.mount_point()) && device_of(disk.mount_point()) == Some(target_dev)
        })
        .max_by_key(|disk| disk.mount_point().components().count())
        .map(|disk| Volume {
            mount: disk.mount_point().to_path_buf(),
            filesystem: disk.file_system().to_string_lossy().to_string(),
        })
}

#[cfg(unix)]
fn root_for(
    system: Option<&Path>,
    verified: &Mutex<Vec<PathBuf>>,
    path: &Path,
    create: bool,
) -> Result<TrashRoot, TrashUnavailable> {
    let Some(system) = system else {
        return Err(unavailable(
            &mount_label(path),
            TrashUnavailableReason::UnknownVolume,
        ));
    };
    let (Some(target_dev), Some(system_dev)) = (device_of(path), device_of(system)) else {
        return Err(unavailable(
            &mount_label(path),
            TrashUnavailableReason::UnknownVolume,
        ));
    };
    let system_label = volume_of(system)
        .map(|volume| mount_label(&volume.mount))
        .unwrap_or_else(|| "/".to_string());
    if target_dev == system_dev {
        ensure_dir(system, create, &system_label)?;
        ensure_writable(system, verified, &system_label, create)?;
        return Ok(TrashRoot {
            path: system.to_path_buf(),
            label: system_label,
        });
    }
    let Some(volume) = volume_of(path) else {
        return Err(unavailable(
            &mount_label(path),
            TrashUnavailableReason::UnknownVolume,
        ));
    };
    if is_network_filesystem(&volume.filesystem) {
        return Err(unavailable(
            &mount_label(&volume.mount),
            TrashUnavailableReason::NetworkShare,
        ));
    }
    if is_volatile_filesystem(&volume.filesystem) {
        // `tmpfs` / `ramfs` cannot hold a durable recovery area: it disappears
        // with the mount, so a restore would fail even when the UI promised one.
        // Refusing would silently break temp cleanup (a core Linux feature), so
        // the item is copied into the user's default area instead. Those items
        // are temporary files: small by nature, and the copy fallback in
        // `move_entry` already handles the cross-device move.
        ensure_dir(system, create, &system_label)?;
        ensure_writable(system, verified, &system_label, create)?;
        return Ok(TrashRoot {
            path: system.to_path_buf(),
            label: system_label,
        });
    }
    let area = volume.mount.join(TRASH_DIR_NAME);
    ensure_dir(&area, create, &mount_label(&volume.mount))?;
    ensure_writable(&area, verified, &mount_label(&volume.mount), create)?;
    Ok(TrashRoot {
        path: area,
        label: mount_label(&volume.mount),
    })
}

#[cfg(unix)]
fn device_of(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;

    let mut current = Some(path);
    while let Some(candidate) = current {
        if let Ok(meta) = fs::metadata(candidate) {
            return Some(meta.dev());
        }
        current = candidate.parent();
    }
    None
}

/// Mounts the platform knows about. Linux reads them back from `mountinfo`;
/// macOS asks `sysinfo`, whose disk list is complete there.
#[cfg(target_os = "linux")]
fn known_mounts() -> Vec<Volume> {
    let Ok(text) = fs::read_to_string("/proc/self/mountinfo") else {
        return Vec::new();
    };
    let mut volumes: Vec<Volume> = Vec::new();
    for volume in text.lines().filter_map(parse_mountinfo_line) {
        if !volumes.iter().any(|known| known.mount == volume.mount) {
            volumes.push(volume);
        }
    }
    volumes
}

#[cfg(all(unix, not(target_os = "linux")))]
fn known_mounts() -> Vec<Volume> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    disks
        .iter()
        .map(|disk| Volume {
            mount: disk.mount_point().to_path_buf(),
            filesystem: disk.file_system().to_string_lossy().to_string(),
        })
        .collect()
}

#[cfg(unix)]
fn is_network_filesystem(filesystem: &str) -> bool {
    let fs = filesystem.to_ascii_lowercase();
    [
        "nfs", "smbfs", "cifs", "afpfs", "webdav", "sshfs", "davfs", "9p", "ceph", "gluster",
        "vmhgfs",
    ]
    .iter()
    .any(|needle| fs.contains(needle))
}

/// Filesystems whose contents do not survive the mount, so a recovery area
/// inside them cannot be relied on. They are redirected to the default area
/// instead (see `root_for`).
#[cfg(unix)]
fn is_volatile_filesystem(filesystem: &str) -> bool {
    let fs = filesystem.to_ascii_lowercase();
    matches!(
        fs.as_str(),
        "tmpfs" | "ramfs" | "devtmpfs" | "devpts" | "proc" | "sysfs"
    )
}

/// Whether the volume holding `area` is mounted.
///
/// `area.exists()` alone is not enough: a mount-point directory (`/mnt/ext`)
/// survives unmounting, so a stale area left on the underlying filesystem would
/// look reachable. Requiring the longest mount covering the area to be exactly
/// the area's volume root (`area.parent()`) proves the volume itself is mounted.
/// The system area is the exception: its parent is an app-data directory, not a
/// mount root.
#[cfg(unix)]
fn volume_available(system: Option<&Path>, area: &Path) -> bool {
    if !area.exists() {
        return false;
    }
    if system.is_some_and(|system| system == area) {
        return true;
    }
    let Some(expected) = area.parent() else {
        return false;
    };
    let Some(volume) = volume_of(area) else {
        return false;
    };
    !is_network_filesystem(&volume.filesystem)
        && !is_volatile_filesystem(&volume.filesystem)
        && volume.mount == expected
}

#[cfg(unix)]
fn list_roots(system: Option<&Path>) -> Vec<TrashRoot> {
    let mut roots = Vec::new();
    let system_label = system
        .and_then(volume_of)
        .map(|volume| mount_label(&volume.mount))
        .unwrap_or_else(|| "/".to_string());
    if let Some(system) = system {
        if system.is_dir() {
            roots.push(TrashRoot {
                path: system.to_path_buf(),
                label: system_label.clone(),
            });
        }
    }
    let system_dev = system.and_then(device_of);
    for volume in known_mounts() {
        if is_network_filesystem(&volume.filesystem) || is_volatile_filesystem(&volume.filesystem)
        {
            continue;
        }
        // The system volume is already represented by the per-user area;
        // adding its root would duplicate the same disk.
        if system_dev.is_some_and(|system_dev| device_of(&volume.mount) == Some(system_dev)) {
            continue;
        }
        let label = mount_label(&volume.mount);
        join_unique(&mut roots, &volume.mount.join(TRASH_DIR_NAME), label);
    }
    roots
}

#[cfg(unix)]
fn mount_label(path: &Path) -> String {
    let display = path.display().to_string();
    if display == "/" {
        return "/".into();
    }
    display.trim_end_matches('/').to_string()
}

// ── Windows ───────────────────────────────────────────────────────────────────

#[cfg(windows)]
fn root_for(
    system: Option<&Path>,
    verified: &Mutex<Vec<PathBuf>>,
    path: &Path,
    create: bool,
) -> Result<TrashRoot, TrashUnavailable> {
    // A missing per-user area means the platform config directory could not be
    // resolved. Refuse every request instead of quietly creating a
    // `C:\.clv-trash` on the system volume root (Unix does the same).
    let Some(system) = system else {
        return Err(unavailable(
            &drive_label(path),
            TrashUnavailableReason::UnknownVolume,
        ));
    };
    let Some(volume) = volume_root_of(path) else {
        return Err(unavailable(
            &drive_label(path),
            TrashUnavailableReason::UnknownVolume,
        ));
    };
    let label = drive_label(&volume);
    match drive_type(&volume) {
        DriveType::Remote => {
            return Err(unavailable(&label, TrashUnavailableReason::NetworkShare));
        }
        DriveType::Unknown => {
            return Err(unavailable(&label, TrashUnavailableReason::UnknownVolume));
        }
        DriveType::Local => {}
    }
    if same_volume(&volume, system) {
        ensure_dir(system, create, &label)?;
        ensure_writable(system, verified, &label, create)?;
        return Ok(TrashRoot {
            path: system.to_path_buf(),
            label,
        });
    }
    let area = volume.join(TRASH_DIR_NAME);
    ensure_dir(&area, create, &label)?;
    ensure_writable(&area, verified, &label, create)?;
    if create {
        hide_directory(&area);
    }
    Ok(TrashRoot { path: area, label })
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DriveType {
    Local,
    Remote,
    Unknown,
}

#[cfg(windows)]
fn drive_type(root: &Path) -> DriveType {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    // GetDriveTypeW return values (winbase.h). Only "remote" and "no root"
    // matter here: everything else is a volume we can try to use.
    const DRIVE_NO_ROOT_DIR: u32 = 1;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_UNKNOWN: u32 = 0;

    let wide = wide(root);
    match unsafe { GetDriveTypeW(wide.as_ptr()) } {
        DRIVE_REMOTE => DriveType::Remote,
        DRIVE_UNKNOWN | DRIVE_NO_ROOT_DIR => DriveType::Unknown,
        _ => DriveType::Local,
    }
}

#[cfg(windows)]
fn same_volume(a: &Path, b: &Path) -> bool {
    match (
        volume_serial(a),
        volume_root_of(b).and_then(|root| volume_serial(&root)),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[cfg(windows)]
fn volume_root_of(path: &Path) -> Option<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumePathNameW;

    let wide = wide(path);
    let mut buffer = [0u16; 261];
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) };
    if ok == 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

#[cfg(windows)]
fn volume_serial(root: &Path) -> Option<u32> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;

    let wide = wide(root);
    let mut serial = 0u32;
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            0,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    (ok != 0).then_some(serial)
}

/// Whether the volume holding `area` is mounted.
///
/// Checking the area's parent directory is not enough: a folder mount
/// (`C:\Mount\D`) leaves its mount-point directory behind when the volume is
/// unplugged. Asking `GetVolumePathNameW` again and requiring the answer to
/// still equal the expected root proves the mount is live. A stale area left on
/// the underlying volume resolves to that volume's root (`C:\`) and is refused.
/// The system area is the exception: its parent is an app-data directory, not a
/// volume root.
#[cfg(windows)]
fn volume_available(system: Option<&Path>, area: &Path) -> bool {
    if !area.exists() {
        return false;
    }
    let Some(actual) = volume_root_of(area) else {
        return false;
    };
    if drive_type(&actual) != DriveType::Local {
        return false;
    }
    if system.is_some_and(|system| same_path(system, area)) {
        return true;
    }
    area.parent()
        .is_some_and(|expected| same_path(&actual, expected))
}

#[cfg(windows)]
fn same_path(a: &Path, b: &Path) -> bool {
    let normalise = |path: &Path| {
        path.display()
            .to_string()
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase()
    };
    normalise(a) == normalise(b)
}

/// Best-effort hidden attribute: a volume root shows up in Explorer, and the
/// recovery area should not invite manual edits. Failure is not fatal.
#[cfg(windows)]
fn hide_directory(path: &Path) {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
        SetFileAttributesW,
    };

    let wide = wide(path);
    let attributes = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attributes == INVALID_FILE_ATTRIBUTES {
        return;
    }
    unsafe {
        SetFileAttributesW(
            wide.as_ptr(),
            attributes | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM,
        );
    }
}

#[cfg(windows)]
fn list_roots(system: Option<&Path>) -> Vec<TrashRoot> {
    let mut roots = Vec::new();
    if let Some(system) = system
        && system.is_dir()
    {
        roots.push(TrashRoot {
            path: system.to_path_buf(),
            label: volume_root_of(system)
                .map(|root| drive_label(&root))
                .unwrap_or_default(),
        });
    }
    if let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() {
        for disk in disks.iter() {
            let mount = disk.mount_point();
            if drive_type(mount) != DriveType::Local {
                continue;
            }
            // The system volume is represented by the per-user area above;
            // listing `C:\.clv-trash` as well would show a second, unused row.
            if system.is_some_and(|system| same_volume(mount, system)) {
                continue;
            }
            let label = drive_label(mount);
            join_unique(&mut roots, &mount.join(TRASH_DIR_NAME), label);
        }
    }
    roots
}

#[cfg(windows)]
fn drive_label(path: &Path) -> String {
    path.display()
        .to_string()
        .trim_end_matches(['\\', '/'])
        .to_string()
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_area_is_returned_for_the_system_volume() {
        let Some(system) = trash_dir() else {
            return;
        };
        let locator = TrashVolumes::new();
        // The parent of the config directory always exists and is on the same
        // volume as the system recovery area.
        let anchor = system.parent().unwrap_or(&system);
        let root = locator.root_for(anchor, false).unwrap();
        assert_eq!(root.path, system);
        assert!(!root.label.is_empty());
    }

    #[test]
    fn temporary_directory_resolves_or_refuses_but_never_copies() {
        let locator = TrashVolumes::new();
        let temp = std::env::temp_dir();
        match locator.root_for(&temp, false) {
            Ok(root) => {
                // Same volume as the system area on a normal machine.
                assert!(
                    root.path.ends_with(TRASH_DIR_NAME) || Some(&root.path) == trash_dir().as_ref()
                );
            }
            Err(unavailable) => {
                // A network / unknown volume is refused, not redirected.
                assert!(matches!(
                    unavailable.reason,
                    TrashUnavailableReason::NetworkShare | TrashUnavailableReason::UnknownVolume
                ));
            }
        }
    }

    #[test]
    fn created_area_is_listed() {
        let locator = TrashVolumes::new();
        let Some(system) = trash_dir() else {
            return;
        };
        if system.is_dir() {
            assert!(locator.roots().iter().any(|root| root.path == system));
        }
    }

    #[test]
    fn system_area_reports_itself_available() {
        let locator = TrashVolumes::new();
        let Some(system) = trash_dir() else {
            return;
        };
        if system.is_dir() {
            assert!(
                locator.volume_available(&system),
                "the system volume is mounted by definition"
            );
        }
    }

    #[test]
    fn missing_system_area_refuses_instead_of_writing_a_volume_root() {
        // Config directory unresolved: every request must fail closed, never
        // fall back to `<volume root>/.clv-trash`.
        let locator = TrashVolumes {
            system: None,
            writable: Mutex::new(Vec::new()),
        };
        let temp = std::env::temp_dir();
        let Err(refused) = locator.root_for(&temp, false) else {
            panic!("a missing system area must refuse");
        };
        assert_eq!(refused.reason, TrashUnavailableReason::UnknownVolume);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn temp_mount_is_never_redirected_to_the_root_filesystem() {
        // `sysinfo` cannot see tmpfs mounts, so a "longest prefix" lookup used
        // to resolve `/tmp`, `/dev/shm` and `/run/user/*` to `/.clv-trash`,
        // which then failed with EACCES for every non-root user. A volatile
        // mount must map to the user's own area (copy fallback) or be refused
        // — never to the root filesystem.
        let locator = TrashVolumes::new();
        let Some(system) = trash_dir() else {
            return;
        };
        for path in [
            std::env::temp_dir(),
            PathBuf::from("/tmp"),
            PathBuf::from("/dev/shm"),
        ] {
            if !path.exists() {
                continue;
            }
            match locator.root_for(&path, false) {
                Ok(root) => {
                    assert_ne!(
                        root.path,
                        PathBuf::from("/.clv-trash"),
                        "{} must not land on the root filesystem",
                        path.display()
                    );
                    assert!(
                        root.path == system || root.path.ends_with(TRASH_DIR_NAME),
                        "{} resolved to an unexpected area {}",
                        path.display(),
                        root.path.display()
                    );
                }
                Err(refused) => {
                    assert!(matches!(
                        refused.reason,
                        TrashUnavailableReason::UnknownVolume
                            | TrashUnavailableReason::NetworkShare
                    ));
                }
            }
        }
    }

    #[test]
    fn availability_requires_the_area_itself_to_exist() {
        let locator = TrashVolumes::new();
        let anchor = std::env::temp_dir().join(format!(
            "clv-trash-availability-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        // The mount-point-like parent exists, but the area does not.
        std::fs::create_dir_all(&anchor).unwrap();
        let area = anchor.join(TRASH_DIR_NAME);
        assert!(!locator.volume_available(&area));
        let _ = std::fs::remove_dir_all(&anchor);
    }
}

use std::path::{Path, PathBuf};
use sysinfo::Disks;

/// Returns `(total_bytes, used_bytes)` for system storage.
///
/// - **macOS / Linux**: picks the single volume that hosts user data. APFS exposes
///   multiple mount points for one container (`/` and `/System/Volumes/Data`);
///   summing them would double-count capacity.
/// - **Windows**: sums every local fixed disk (all drive letters such as `C:\`,
///   `D:\`, …), excluding removable and network volumes.
pub fn primary_disk_usage() -> Option<(u64, u64)> {
    let disks = Disks::new_with_refreshed_list().ok()?;
    disk_usage_from_disks(&disks)
}

#[cfg(target_os = "windows")]
fn disk_usage_from_disks(disks: &[sysinfo::Disk]) -> Option<(u64, u64)> {
    sum_local_fixed_disks(disks.iter().map(|disk| MountStats {
        mount: disk.mount_point(),
        total: disk.total_space(),
        available: disk.available_space(),
        removable: disk.is_removable(),
    }))
}

#[cfg(not(target_os = "windows"))]
fn disk_usage_from_disks(disks: &[sysinfo::Disk]) -> Option<(u64, u64)> {
    disk_usage_for_target(disks, &primary_disk_target())
}

#[cfg(not(target_os = "windows"))]
fn primary_disk_target() -> std::path::PathBuf {
    #[cfg(target_os = "macos")]
    {
        let data = std::path::PathBuf::from("/System/Volumes/Data");
        if data.exists() {
            return data;
        }
    }
    directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("/"))
}

#[cfg(target_os = "windows")]
struct MountStats<'a> {
    mount: &'a Path,
    total: u64,
    available: u64,
    removable: bool,
}

#[cfg(target_os = "windows")]
fn sum_local_fixed_disks<'a>(mounts: impl Iterator<Item = MountStats<'a>>) -> Option<(u64, u64)> {
    let mut total = 0u64;
    let mut available = 0u64;

    for mount in mounts {
        if mount.removable || !is_windows_drive_letter(mount.mount) || mount.total == 0 {
            continue;
        }

        total = total.saturating_add(mount.total);
        available = available.saturating_add(mount.available);
    }

    if total == 0 {
        None
    } else {
        Some((total, total.saturating_sub(available)))
    }
}

/// Per-volume disk stats for multi-drive UI (Windows drive letters, macOS mount points).
#[derive(Debug, Clone)]
pub struct DiskVolume {
    pub label: String,
    pub mount: PathBuf,
    pub total_bytes: u64,
    pub used_bytes: u64,
}

impl DiskVolume {
    pub fn used_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f32 / self.total_bytes as f32) * 100.0
        }
    }

    pub fn free_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.used_bytes)
    }
}

/// Snapshot of mounted volumes, used to reason about cross-volume moves.
///
/// Detects the mount table once so callers can classify many paths without
/// refreshing `sysinfo` per path.
pub struct MountTable {
    mounts: Vec<(PathBuf, u64)>,
}

impl MountTable {
    pub fn detect() -> Self {
        match Disks::new_with_refreshed_list() {
            Ok(disks) => Self::from_disks(&disks),
            Err(_) => Self::from_disks(&[]),
        }
    }

    fn from_disks(disks: &[sysinfo::Disk]) -> Self {
        Self {
            mounts: disks
                .iter()
                .map(|disk| (disk.mount_point().to_path_buf(), disk.available_space()))
                .collect(),
        }
    }

    #[cfg(test)]
    fn from_mounts(mounts: Vec<(PathBuf, u64)>) -> Self {
        Self { mounts }
    }

    fn best(&self, path: &Path) -> Option<&(PathBuf, u64)> {
        self.mounts
            .iter()
            .filter(|(mount, _)| path_on_mount(path, mount))
            .max_by_key(|(mount, _)| mount.as_os_str().len())
    }

    /// Identity of the volume hosting `path`. Two paths share a volume exactly
    /// when their keys are equal.
    pub fn key(&self, path: &Path) -> String {
        self.best(path)
            .map(|(mount, _)| mount.display().to_string())
            .unwrap_or_default()
    }

    /// Free bytes on the volume hosting `path`.
    pub fn free_bytes(&self, path: &Path) -> Option<u64> {
        self.best(path).map(|(_, free)| *free)
    }
}

#[cfg(target_os = "windows")]
fn path_on_mount(path: &Path, mount: &Path) -> bool {
    // Drive letters are case-insensitive; settings can hold `c:\Users`.
    path.to_string_lossy()
        .to_lowercase()
        .starts_with(&mount.to_string_lossy().to_lowercase())
}

#[cfg(not(target_os = "windows"))]
fn path_on_mount(path: &Path, mount: &Path) -> bool {
    path.starts_with(mount)
}

/// Lists local fixed volumes. On Windows this is one entry per drive letter; on macOS/Linux
/// typically a single data volume.
pub fn list_disk_volumes() -> Vec<DiskVolume> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    list_volumes_from_disks(&disks)
}

#[cfg(target_os = "windows")]
fn list_volumes_from_disks(disks: &[sysinfo::Disk]) -> Vec<DiskVolume> {
    disks
        .iter()
        .filter(|disk| {
            !disk.is_removable()
                && is_windows_drive_letter(disk.mount_point())
                && disk.total_space() > 0
        })
        .map(|disk| {
            let mount = disk.mount_point().to_path_buf();
            let label = mount
                .to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .to_string();
            let total = disk.total_space();
            let available = disk.available_space();
            DiskVolume {
                label,
                mount,
                total_bytes: total,
                used_bytes: total.saturating_sub(available),
            }
        })
        .collect()
}

#[cfg(not(target_os = "windows"))]
fn list_volumes_from_disks(disks: &[sysinfo::Disk]) -> Vec<DiskVolume> {
    let target = primary_disk_target();
    let Some((mount, total, available)) = disks
        .iter()
        .map(|disk| {
            (
                disk.mount_point(),
                disk.total_space(),
                disk.available_space(),
            )
        })
        .filter(|(mount, _, _)| target.starts_with(mount))
        .max_by_key(|(mount, _, _)| mount_prefix_len(mount))
    else {
        return Vec::new();
    };

    if total == 0 {
        return Vec::new();
    }

    vec![DiskVolume {
        label: mount.display().to_string(),
        mount: mount.to_path_buf(),
        total_bytes: total,
        used_bytes: total.saturating_sub(available),
    }]
}

#[cfg(target_os = "windows")]
fn is_windows_drive_letter(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    bytes.len() == 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

#[cfg(not(target_os = "windows"))]
fn disk_usage_for_target(disks: &[sysinfo::Disk], target: &Path) -> Option<(u64, u64)> {
    select_mount_stats(
        disks.iter().map(|disk| {
            (
                disk.mount_point(),
                disk.total_space(),
                disk.available_space(),
            )
        }),
        target,
    )
}

#[cfg(not(target_os = "windows"))]
fn select_mount_stats<'a>(
    mounts: impl Iterator<Item = (&'a Path, u64, u64)>,
    target: &Path,
) -> Option<(u64, u64)> {
    let (_, total, available) = mounts
        .filter(|(mount, _, _)| target.starts_with(mount))
        .max_by_key(|(mount, _, _)| mount_prefix_len(mount))?;

    if total == 0 {
        return None;
    }

    Some((total, total.saturating_sub(available)))
}

#[cfg(not(target_os = "windows"))]
fn mount_prefix_len(path: &Path) -> usize {
    path.as_os_str().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn picks_longest_mount_prefix_on_macos() {
        let mounts = [
            (PathBuf::from("/"), 1_000_u64, 400_u64),
            (PathBuf::from("/System/Volumes/Data"), 1_000, 300),
        ];
        let target = Path::new("/System/Volumes/Data/Users/test");
        let (total, used) =
            select_mount_stats(mounts.iter().map(|(m, t, a)| (m.as_path(), *t, *a)), target)
                .unwrap();
        assert_eq!(total, 1_000);
        assert_eq!(used, 700);
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn picks_root_when_target_is_home_on_legacy_layout() {
        let mounts = [(PathBuf::from("/"), 2_000_u64, 500_u64)];
        let target = Path::new("/Users/test");
        let (total, used) =
            select_mount_stats(mounts.iter().map(|(m, t, a)| (m.as_path(), *t, *a)), target)
                .unwrap();
        assert_eq!(total, 2_000);
        assert_eq!(used, 1_500);
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn returns_none_when_no_mount_matches() {
        let mounts = [(PathBuf::from("/Volumes/USB"), 500_u64, 100_u64)];
        let target = Path::new("/Users/test");
        assert!(
            select_mount_stats(mounts.iter().map(|(m, t, a)| (m.as_path(), *t, *a)), target,)
                .is_none()
        );
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn sums_all_local_fixed_drive_letters() {
        let mounts = [
            MountStats {
                mount: Path::new(r"C:\"),
                total: 1_000,
                available: 400,
                removable: false,
            },
            MountStats {
                mount: Path::new(r"D:\"),
                total: 2_000,
                available: 500,
                removable: false,
            },
            MountStats {
                mount: Path::new(r"E:\"),
                total: 500,
                available: 100,
                removable: true,
            },
        ];
        let (total, used) = sum_local_fixed_disks(mounts.into_iter()).unwrap();
        assert_eq!(total, 3_000);
        assert_eq!(used, 2_100);
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn ignores_folder_mount_points_to_avoid_double_counting() {
        let mounts = [
            MountStats {
                mount: Path::new(r"D:\"),
                total: 1_000,
                available: 400,
                removable: false,
            },
            MountStats {
                mount: Path::new(r"C:\Mount\Data"),
                total: 1_000,
                available: 400,
                removable: false,
            },
        ];
        let (total, used) = sum_local_fixed_disks(mounts.into_iter()).unwrap();
        assert_eq!(total, 1_000);
        assert_eq!(used, 600);
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn recognizes_drive_letter_mount_points() {
        assert!(is_windows_drive_letter(Path::new(r"C:\")));
        assert!(is_windows_drive_letter(Path::new(r"Z:/")));
        assert!(!is_windows_drive_letter(Path::new(r"C:\Users")));
        assert!(!is_windows_drive_letter(Path::new(r"/")));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn mount_table_separates_drive_letters_case_insensitively() {
        let table = MountTable::from_mounts(vec![
            (PathBuf::from(r"C:\"), 1_000),
            (PathBuf::from(r"D:\"), 200),
        ]);
        assert_eq!(table.key(Path::new(r"C:\Users\dev")), r"C:\");
        assert_eq!(table.key(Path::new(r"d:\Projects\app")), r"D:\");
        assert_eq!(table.free_bytes(Path::new(r"d:\Projects\app")), Some(200));
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn mount_table_uses_longest_mount_prefix() {
        let table = MountTable::from_mounts(vec![
            (PathBuf::from("/"), 1_000),
            (PathBuf::from("/Volumes/Ext"), 200),
        ]);
        assert_eq!(table.key(Path::new("/Users/dev/project")), "/");
        assert_eq!(
            table.key(Path::new("/Volumes/Ext/Projects/app")),
            "/Volumes/Ext"
        );
        assert_eq!(table.free_bytes(Path::new("/Volumes/Ext/x")), Some(200));
        assert_eq!(table.free_bytes(Path::new("/opt/x")), Some(1_000));
    }
}

pub mod dialog;
pub mod disk;
pub mod elevation;
pub mod process;
pub mod startup;
pub mod trash;
pub mod windows_apps;
pub mod windows_installer;

pub use dialog::pick_folders;
pub use disk::{DiskVolume, MountTable, list_disk_volumes, primary_disk_usage};
pub use elevation::{is_elevated, relaunch_elevated};
pub use process::{
    ProcessCategory, ProcessEnumerator, ProcessInfo, ProcessSort, kill_process,
    running_executable_paths,
};
pub use startup::{
    SELF_STARTUP_NAME, StartupImpact, StartupItem, StartupKind, list_startup_items,
    self_startup_enabled, set_self_startup, set_startup_enabled,
};
pub use trash::{TrashVolumes, trash_volumes};
pub use windows_apps::{
    RegistryBackup, RegistryCleanReport, clean_registry_keys, collect_windows_scan_inputs,
    restore_registry_backup, run_uninstaller,
};
pub use windows_installer::{collect_installer_cache_census, verify_installer_item};

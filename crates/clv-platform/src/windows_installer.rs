//! Windows Installer cache census (`%SystemRoot%\Installer`).
//!
//! The decision about *which* cached package may be offered lives in
//! [`clv_core::installer_cache`]. This module only asks Windows questions and
//! hands the answers over:
//!
//! * installed products (`MsiEnumProductsExW` + `MsiGetProductInfoExW`);
//! * registered patches and their per-product state (`MsiEnumPatchesExW` +
//!   `MsiGetPatchInfoExW`);
//! * the cached package path each of those records names;
//! * the registry's own copy of those paths, as an independent keep-only net;
//! * what each root-level `.msi` / `.msp` declares itself to be, read from the
//!   package's `Property` table or its Summary Information stream;
//! * the gates: elevation, installer mutex / pending reboot, and whether every
//!   query actually answered.
//!
//! Anything that could not be read is reported as exactly that. The core
//! treats an unreadable answer as "keep": a census that is short by one record
//! is how a live package would end up offered.

use clv_core::{
    InstallerCacheCensus, InstallerCacheFile, InstallerPatchRecord, InstallerPatchState,
    InstallerProductRecord, ScanItem, still_removable,
};
use std::path::{Path, PathBuf};

/// `MsiEnumProductsEx` / `MsiEnumPatchesEx` installation contexts.
/// `CONTEXT_ALL` (7) covers per-user managed, per-user unmanaged and
/// per-machine installs.
const CONTEXT_ALL: i32 = 7;
const CONTEXT_MACHINE: i32 = 4;

/// `MsiEnumPatchesEx` filter: every patch state.
const MSI_PATCH_FILTER_ALL: u32 = 1 | 2 | 4 | 8;

/// `PID_REVNUMBER` / `PID_TEMPLATE` in a patch's Summary Information stream.
const PATCH_PID_TEMPLATE: u32 = 7;
const PATCH_PID_REVNUMBER: u32 = 9;

/// `VT_LPSTR`, the only summary type this module reads.
const VT_LPSTR: u32 = 30;

/// A canonical braced GUID (`{8-4-4-4-12}`) is exactly 38 characters.
const BRACED_GUID_LEN: usize = 38;

/// Collects the census consumed by [`clv_core::installer_cache::classify`].
pub fn collect_installer_cache_census() -> InstallerCacheCensus {
    #[cfg(windows)]
    {
        windows_impl::collect()
    }
    #[cfg(not(windows))]
    {
        InstallerCacheCensus::default()
    }
}

/// Re-asks Windows whether a single selected package is still unreferenced.
/// Called immediately before deletion, on the cleanup worker thread.
pub fn verify_installer_item(item: &ScanItem) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_impl::verify(item)
    }
    #[cfg(not(windows))]
    {
        let _ = item;
        Err("the Windows Installer cache does not exist on this platform".into())
    }
}

/// Relaunches this executable through the shell's `runas` verb so the user can
/// approve an elevation prompt. The current process is left running: the user
/// chooses whether to close it.
///
/// **Blocking, modal call — never run it on the GPUI main thread.** The shell
/// keeps pumping the caller's message queue while the elevation prompt is
/// pending, so calling this from inside an event handler re-enters gpui's
/// window procedure while the application's `RefCell` is already borrowed by
/// the dispatch. That re-entrancy aborts the process (`AsyncApp::update_entity`
/// panics on an already-borrowed `App`). Callers must use
/// `cx.background_spawn(..)`, the same rule as [`crate::pick_folders`].
pub fn relaunch_elevated() -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_impl::relaunch_elevated()
    }
    #[cfg(not(windows))]
    {
        Err("elevation is a Windows-only action".into())
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::fs;
    use std::ptr;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, ERROR_UNKNOWN_PATCH,
        ERROR_UNKNOWN_PRODUCT, ERROR_UNKNOWN_PROPERTY, FILETIME,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::System::ApplicationInstallationAndServicing::*;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenMutexW, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

    /// `FILE_ATTRIBUTE_REPARSE_POINT`: never follow or offer a reparse point.
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const SW_SHOW_NORMAL: i32 = SW_SHOWNORMAL;

    pub(super) fn collect() -> InstallerCacheCensus {
        let Some(root) = clv_core::paths::windows_installer_root() else {
            return InstallerCacheCensus::default();
        };
        let elevated = is_elevated();
        let installer_busy = installer_busy();
        let mut complete = true;

        // A non-elevated enumeration can omit machine products, so the whole
        // inventory step is skipped and the census is reported as untrusted.
        let mut products = Vec::new();
        let mut patches = Vec::new();
        let mut registry_claimed_paths = Vec::new();
        if elevated {
            match enumerate_products() {
                Some(found) => products = found,
                None => complete = false,
            }
            match enumerate_patches() {
                Some(found) => patches = found,
                None => complete = false,
            }
            match registry_claimed_packages() {
                Ok(found) => registry_claimed_paths = found,
                Err(()) => complete = false,
            }
        }

        let files = match read_cache_files(&root, elevated) {
            Some(files) => files,
            None => {
                complete = false;
                Vec::new()
            }
        };

        InstallerCacheCensus {
            cache_root: Some(root),
            products,
            patches,
            files,
            registry_claimed_paths,
            complete: complete && elevated,
            elevated,
            installer_busy,
        }
    }

    pub(super) fn verify(item: &ScanItem) -> Result<(), String> {
        if !is_elevated() {
            return Err("administrator rights are required to verify this item".into());
        }
        if installer_busy() {
            return Err("an installer operation is in progress".into());
        }
        let Some(root) = clv_core::paths::windows_installer_root() else {
            return Err("the Windows Installer cache could not be located".into());
        };
        if !clv_core::paths::is_package_in_installer_root(&item.path, &root) {
            return Err("the file is no longer a root-level installer package".into());
        }
        let file = read_cache_file(&item.path, true)
            .ok_or_else(|| "the package could not be read".to_string())?;
        let products = enumerate_products()
            .ok_or_else(|| "the installed product list could not be read".to_string())?;
        let patches =
            enumerate_patches().ok_or_else(|| "the patch list could not be read".to_string())?;
        let registry_claimed_paths = registry_claimed_packages()
            .map_err(|()| "the registry package list could not be read".to_string())?;

        let census = InstallerCacheCensus {
            cache_root: Some(root),
            products,
            patches,
            files: vec![file],
            registry_claimed_paths,
            complete: true,
            elevated: true,
            installer_busy: false,
        };
        still_removable(&census, item)
    }

    pub(super) fn relaunch_elevated() -> Result<(), String> {
        let exe =
            std::env::current_exe().map_err(|e| format!("cannot locate the executable: {e}"))?;
        let exe = wide(&exe.to_string_lossy());
        let verb = wide("runas");
        // The elevated instance starts from scratch, so ask it to rescan right
        // away: the administrator-only installer-cache items only appear once
        // the census runs with an elevated token.
        let params = wide("--scan");
        // Shell verbs are documented to require COM. The usual caller is a
        // `background_spawn` worker, whose thread has no apartment yet; joining
        // one here (and leaving it on return) keeps the call self-contained.
        // A negative HRESULT means COM was already initialized with another
        // threading model, which is fine for the shell.
        // Safety: plain COM initialization for the current thread.
        let com = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        // Safety: all pointers outlive the call and the strings are NUL
        // terminated.
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                exe.as_ptr(),
                params.as_ptr(),
                ptr::null(),
                SW_SHOW_NORMAL,
            )
        } as isize;
        if com >= 0 {
            // Safety: balanced with the successful `CoInitializeEx` above.
            unsafe { CoUninitialize() };
        }
        // ShellExecuteW returns a value > 32 on success; anything else is one of
        // the `SE_ERR_*` codes, which makes "cancelled" distinguishable from a
        // real failure (e.g. SE_ERR_ACCESSDENIED = 5).
        if result > 32 {
            Ok(())
        } else {
            Err(format!(
                "the elevation prompt was cancelled or refused (shell error {result})"
            ))
        }
    }

    // ── Gates ───────────────────────────────────────────────────────────────

    fn is_elevated() -> bool {
        let mut token: windows_sys::Win32::Foundation::HANDLE = ptr::null_mut();
        // Safety: the token handle is closed below, and all out-params are
        // valid for the duration of the calls.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
            let mut returned = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }

    /// A running install holds `Global\_MSIExecute`; a pending reboot means the
    /// cache is about to be rewritten. Either way no deletion is offered.
    fn installer_busy() -> bool {
        mutex_exists("Global\\_MSIExecute")
            || mutex_exists("Global\\_MSIExecuteRename")
            || pending_reboot()
    }

    fn mutex_exists(name: &str) -> bool {
        let name = wide(name);
        // Safety: `name` is NUL terminated and the returned handle is closed.
        unsafe {
            let handle = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
            if handle.is_null() {
                false
            } else {
                CloseHandle(handle);
                true
            }
        }
    }

    fn pending_reboot() -> bool {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if hklm
            .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending")
            .is_ok()
        {
            return true;
        }
        if hklm
            .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired")
            .is_ok()
        {
            return true;
        }
        hklm.open_subkey_with_flags(
            r"SYSTEM\CurrentControlSet\Control\Session Manager",
            KEY_READ,
        )
        .ok()
        .and_then(|key| {
            key.get_value::<Vec<String>, _>("PendingFileRenameOperations")
                .ok()
        })
        .is_some_and(|value| !value.is_empty())
    }

    // ── Products ────────────────────────────────────────────────────────────

    fn enumerate_products() -> Option<Vec<InstallerProductRecord>> {
        let mut products: Vec<InstallerProductRecord> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut index = 0u32;
        loop {
            let mut product_buf = [0u16; BRACED_GUID_LEN + 1];
            let mut context: i32 = 0;
            let mut sid_buf = vec![0u16; 256];
            let mut sid_len = sid_buf.len() as u32;
            // Safety: buffers are sized and their lengths passed by pointer.
            let rc = unsafe {
                MsiEnumProductsExW(
                    ptr::null(),
                    ptr::null(),
                    CONTEXT_ALL as u32,
                    index,
                    product_buf.as_mut_ptr(),
                    &mut context,
                    sid_buf.as_mut_ptr(),
                    &mut sid_len,
                )
            };
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            if rc == ERROR_MORE_DATA {
                sid_buf.resize(sid_len as usize + 1, 0);
                sid_len = sid_buf.len() as u32;
                let rc = unsafe {
                    MsiEnumProductsExW(
                        ptr::null(),
                        ptr::null(),
                        CONTEXT_ALL as u32,
                        index,
                        product_buf.as_mut_ptr(),
                        &mut context,
                        sid_buf.as_mut_ptr(),
                        &mut sid_len,
                    )
                };
                if rc != ERROR_SUCCESS {
                    return None;
                }
            } else if rc != ERROR_SUCCESS {
                return None;
            }

            let product_code = wide_string(&product_buf);
            if product_code.is_empty() {
                index += 1;
                continue;
            }
            let sid = if context == CONTEXT_MACHINE {
                None
            } else {
                Some(sid_buf[..sid_len.min(sid_buf.len() as u32) as usize].to_vec())
            };
            // The same product can be installed in several contexts (per-machine
            // and once per user) with different cached package paths, so the
            // key keeps the context and the user SID.
            let key = (product_code.to_ascii_uppercase(), context, sid.clone());
            if seen.insert(key) {
                // `.ok()?` propagates a hard read failure as "inventory
                // untrusted"; only "this record has no such value" becomes
                // `None` inside `product_property`.
                let local_package =
                    product_property(&product_buf, sid.as_deref(), context, "LocalPackage")
                        .ok()?
                        .map(PathBuf::from);
                let name =
                    product_property(&product_buf, sid.as_deref(), context, "ProductName").ok()?;
                products.push(InstallerProductRecord {
                    product_code,
                    name,
                    local_package,
                });
            }
            index += 1;
        }
        Some(products)
    }

    /// Reads one `MsiGetProductInfoEx` property. `Err(())` means the API
    /// answered with something other than "this record has no such value", and
    /// the census must not be trusted.
    fn product_property(
        product: &[u16],
        sid: Option<&[u16]>,
        context: i32,
        property: &str,
    ) -> Result<Option<String>, ()> {
        let property = wide(property);
        let sid_ptr = sid.map(|sid| sid.as_ptr()).unwrap_or(ptr::null());
        msi_string_checked(|buffer, length| {
            // Safety: `product` and `property` are NUL terminated; the caller
            // provides a buffer whose capacity is given by `length`.
            unsafe {
                MsiGetProductInfoExW(
                    product.as_ptr(),
                    sid_ptr,
                    context,
                    property.as_ptr(),
                    buffer,
                    length,
                )
            }
        })
        .map(|value| if value.is_empty() { None } else { Some(value) })
        .or_else(|code| {
            if matches!(
                code,
                ERROR_UNKNOWN_PRODUCT | ERROR_UNKNOWN_PATCH | ERROR_UNKNOWN_PROPERTY
            ) {
                // The record exists and simply does not carry this value.
                Ok(None)
            } else {
                Err(())
            }
        })
    }

    // ── Patches ─────────────────────────────────────────────────────────────

    fn enumerate_patches() -> Option<Vec<InstallerPatchRecord>> {
        let mut patches = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut index = 0u32;
        loop {
            let mut patch_buf = [0u16; BRACED_GUID_LEN + 1];
            let mut product_buf = [0u16; BRACED_GUID_LEN + 1];
            let mut context: i32 = 0;
            let mut sid_buf = vec![0u16; 256];
            let mut sid_len = sid_buf.len() as u32;
            // Safety: buffers are sized and their lengths passed by pointer.
            let rc = unsafe {
                MsiEnumPatchesExW(
                    ptr::null(),
                    ptr::null(),
                    CONTEXT_ALL as u32,
                    MSI_PATCH_FILTER_ALL,
                    index,
                    patch_buf.as_mut_ptr(),
                    product_buf.as_mut_ptr(),
                    &mut context,
                    sid_buf.as_mut_ptr(),
                    &mut sid_len,
                )
            };
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            if rc == ERROR_MORE_DATA {
                sid_buf.resize(sid_len as usize + 1, 0);
                sid_len = sid_buf.len() as u32;
                let rc = unsafe {
                    MsiEnumPatchesExW(
                        ptr::null(),
                        ptr::null(),
                        CONTEXT_ALL as u32,
                        MSI_PATCH_FILTER_ALL,
                        index,
                        patch_buf.as_mut_ptr(),
                        product_buf.as_mut_ptr(),
                        &mut context,
                        sid_buf.as_mut_ptr(),
                        &mut sid_len,
                    )
                };
                if rc != ERROR_SUCCESS {
                    return None;
                }
            } else if rc != ERROR_SUCCESS {
                return None;
            }

            let patch_code = wide_string(&patch_buf);
            let product_code = wide_string(&product_buf);
            if patch_code.is_empty() || product_code.is_empty() {
                index += 1;
                continue;
            }
            let sid = if context == CONTEXT_MACHINE {
                None
            } else {
                Some(sid_buf[..sid_len.min(sid_buf.len() as u32) as usize].to_vec())
            };
            // One patch can be registered once per product *and* once per user
            // context with a different state (applied for one user, superseded
            // for another). Collapsing those would let a still-applied patch
            // look superseded, so the key keeps the context and the user SID.
            let key = (
                patch_code.to_ascii_uppercase(),
                product_code.to_ascii_uppercase(),
                context,
                sid.clone(),
            );
            if seen.insert(key) {
                let state =
                    patch_property(&patch_buf, &product_buf, sid.as_deref(), context, "State")
                        .ok()
                        .flatten()
                        .map(|value| match value.trim() {
                            "1" => InstallerPatchState::Applied,
                            "2" => InstallerPatchState::Superseded,
                            "4" => InstallerPatchState::Obsoleted,
                            _ => InstallerPatchState::Registered,
                        })
                        .unwrap_or(InstallerPatchState::Unknown);
                // An unreadable `Uninstallable` must never enable a deletion.
                let uninstallable = patch_property(
                    &patch_buf,
                    &product_buf,
                    sid.as_deref(),
                    context,
                    "Uninstallable",
                )
                .ok()
                .flatten()
                .map(|value| value.trim() == "1")
                .unwrap_or(true);
                let local_package = patch_property(
                    &patch_buf,
                    &product_buf,
                    sid.as_deref(),
                    context,
                    "LocalPackage",
                )
                .ok()
                .flatten()
                .map(PathBuf::from);
                patches.push(InstallerPatchRecord {
                    patch_code,
                    product_code,
                    state,
                    uninstallable,
                    local_package,
                });
            }
            index += 1;
        }
        Some(patches)
    }

    fn patch_property(
        patch: &[u16],
        product: &[u16],
        sid: Option<&[u16]>,
        context: i32,
        property: &str,
    ) -> Result<Option<String>, ()> {
        let property = wide(property);
        let sid_ptr = sid.map(|sid| sid.as_ptr()).unwrap_or(ptr::null());
        msi_string_checked(|buffer, length| {
            // Safety: see `product_property`.
            unsafe {
                MsiGetPatchInfoExW(
                    patch.as_ptr(),
                    product.as_ptr(),
                    sid_ptr,
                    context,
                    property.as_ptr(),
                    buffer,
                    length,
                )
            }
        })
        .map(|value| if value.is_empty() { None } else { Some(value) })
        .or_else(|code| {
            if matches!(
                code,
                ERROR_UNKNOWN_PRODUCT | ERROR_UNKNOWN_PATCH | ERROR_UNKNOWN_PROPERTY
            ) {
                Ok(None)
            } else {
                Err(())
            }
        })
    }

    // ── Registry keep-only net ──────────────────────────────────────────────

    /// Every `LocalPackage` value the registry stores for an installation. A
    /// path found here is kept even when the MSI enumeration missed it.
    fn registry_claimed_packages() -> Result<Vec<PathBuf>, ()> {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let base = match hklm.open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData",
            KEY_READ,
        ) {
            Ok(key) => key,
            Err(error) if is_missing(&error) => return Ok(Vec::new()),
            Err(_) => return Err(()),
        };

        let mut paths = Vec::new();
        for sid in base.enum_keys() {
            let Ok(sid) = sid else { continue };
            let Ok(products) = base.open_subkey_with_flags(format!(r"{sid}\Products"), KEY_READ)
            else {
                continue;
            };
            for product in products.enum_keys() {
                let Ok(product) = product else { continue };
                let Ok(properties) = products
                    .open_subkey_with_flags(format!(r"{product}\InstallProperties"), KEY_READ)
                else {
                    continue;
                };
                if let Ok(value) = properties.get_value::<String, _>("LocalPackage") {
                    let value = value.trim();
                    if !value.is_empty() {
                        paths.push(PathBuf::from(value));
                    }
                }
            }
        }
        Ok(paths)
    }

    fn is_missing(error: &std::io::Error) -> bool {
        matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
        )
    }

    // ── Cache files ─────────────────────────────────────────────────────────

    fn read_cache_files(root: &Path, read_identities: bool) -> Option<Vec<InstallerCacheFile>> {
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
            Err(_) => return None,
        };
        let mut files = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else { continue };
            let path = entry.path();
            if !is_package_path(&path) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            let file_type = metadata.file_type();
            if !file_type.is_file() || file_type.is_symlink() || is_reparse_point(&metadata) {
                continue;
            }
            if let Some(file) = read_cache_file_from(&path, &metadata, read_identities) {
                files.push(file);
            }
        }
        Some(files)
    }

    fn read_cache_file(path: &Path, read_identity: bool) -> Option<InstallerCacheFile> {
        let metadata = fs::symlink_metadata(path).ok()?;
        let file_type = metadata.file_type();
        if !file_type.is_file() || file_type.is_symlink() || is_reparse_point(&metadata) {
            return None;
        }
        read_cache_file_from(path, &metadata, read_identity)
    }

    fn read_cache_file_from(
        path: &Path,
        metadata: &fs::Metadata,
        read_identity: bool,
    ) -> Option<InstallerCacheFile> {
        let mut file = InstallerCacheFile {
            path: path.to_path_buf(),
            size_bytes: metadata.len(),
            last_modified: metadata.modified().ok().map(chrono::DateTime::from),
            declared_product: None,
            declared_targets: Vec::new(),
            declared_patch: None,
        };
        if !read_identity {
            return Some(file);
        }
        if is_patch(path) {
            if let Some((patch, targets)) = read_patch_identity(path) {
                file.declared_patch = Some(patch);
                file.declared_targets = targets;
            }
        } else {
            file.declared_product = read_declared_product(path);
        }
        Some(file)
    }

    fn is_package_path(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("msi") || extension.eq_ignore_ascii_case("msp")
            })
    }

    fn is_patch(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("msp"))
    }

    fn is_reparse_point(metadata: &fs::Metadata) -> bool {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    /// Reads the `ProductCode` row of the package's own `Property` table. The
    /// database is opened read-only: this must not write to a file Windows
    /// Installer owns.
    fn read_declared_product(path: &Path) -> Option<String> {
        let path = wide(&path.to_string_lossy());
        let query = wide("SELECT `Value` FROM `Property` WHERE `Property` = 'ProductCode'");
        let mut database = 0u32;
        // Safety: all handles are closed in reverse order in the block below.
        unsafe {
            if MsiOpenDatabaseW(path.as_ptr(), ptr::null(), &mut database) != ERROR_SUCCESS {
                return None;
            }
            let mut view = 0u32;
            if MsiDatabaseOpenViewW(database, query.as_ptr(), &mut view) != ERROR_SUCCESS {
                MsiCloseHandle(database);
                return None;
            }
            if MsiViewExecute(view, 0) != ERROR_SUCCESS {
                MsiCloseHandle(view);
                MsiCloseHandle(database);
                return None;
            }
            let mut record = 0u32;
            let fetched = MsiViewFetch(view, &mut record);
            let value = if fetched == ERROR_SUCCESS {
                msi_string(|buffer, length| MsiRecordGetStringW(record, 1, buffer, length))
                    .and_then(|raw| canonical_guid(&raw))
            } else {
                None
            };
            if fetched == ERROR_SUCCESS {
                MsiCloseHandle(record);
            }
            MsiCloseHandle(view);
            MsiCloseHandle(database);
            value
        }
    }

    /// A patch has no `Property` table. Both halves of its identity live in the
    /// Summary Information stream: `PID_REVNUMBER` starts with the patch code,
    /// and `PID_TEMPLATE` lists the products it may be applied to.
    fn read_patch_identity(path: &Path) -> Option<(String, Vec<String>)> {
        let path = wide(&path.to_string_lossy());
        let mut summary = 0u32;
        // Safety: the summary handle is closed below.
        unsafe {
            if MsiGetSummaryInformationW(0, path.as_ptr(), 0, &mut summary) != ERROR_SUCCESS {
                return None;
            }
            let revision = summary_string(summary, PATCH_PID_REVNUMBER);
            let template = summary_string(summary, PATCH_PID_TEMPLATE);
            MsiCloseHandle(summary);

            let revision = revision?;
            if revision.len() < BRACED_GUID_LEN || revision.len() % BRACED_GUID_LEN != 0 {
                return None;
            }
            let patch = canonical_guid(&revision[..BRACED_GUID_LEN])?;
            let targets = parse_targets(&template?)?;
            if targets.is_empty() {
                return None;
            }
            Some((patch, targets))
        }
    }

    fn summary_string(summary: u32, property: u32) -> Option<String> {
        let mut data_type = 0u32;
        let mut integer = 0i32;
        let mut file_time = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut length = 0u32;
        // Safety: `file_time` is a real out-parameter; the API writes through
        // it whenever the stored type is VT_FILETIME.
        let first = unsafe {
            MsiSummaryInfoGetPropertyW(
                summary,
                property,
                &mut data_type,
                &mut integer,
                &mut file_time,
                ptr::null_mut(),
                &mut length,
            )
        };
        if first != ERROR_SUCCESS && first != ERROR_MORE_DATA {
            return None;
        }
        if data_type != VT_LPSTR {
            return None;
        }
        if length == 0 {
            return Some(String::new());
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let mut capacity = buffer.len() as u32;
        let second = unsafe {
            MsiSummaryInfoGetPropertyW(
                summary,
                property,
                &mut data_type,
                &mut integer,
                &mut file_time,
                buffer.as_mut_ptr(),
                &mut capacity,
            )
        };
        if second != ERROR_SUCCESS {
            return None;
        }
        Some(wide_string(
            &buffer[..capacity.min(buffer.len() as u32) as usize],
        ))
    }

    fn parse_targets(template: &str) -> Option<Vec<String>> {
        let mut targets = Vec::new();
        for part in template.split(';') {
            if part.is_empty() {
                continue;
            }
            targets.push(canonical_guid(part)?);
        }
        Some(targets)
    }

    // ── Shared helpers ──────────────────────────────────────────────────────

    /// Runs the MSI double-call buffer pattern. The closure receives the buffer
    /// pointer and the capacity. `Err(code)` carries the API's own error so a
    /// caller can separate "no such value" from "could not read".
    fn msi_string_checked(mut call: impl FnMut(*mut u16, &mut u32) -> u32) -> Result<String, u32> {
        let mut length = 0u32;
        let first = call(ptr::null_mut(), &mut length);
        if first != ERROR_SUCCESS && first != ERROR_MORE_DATA {
            return Err(first);
        }
        if length == 0 {
            return Ok(String::new());
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let mut capacity = buffer.len() as u32;
        let second = call(buffer.as_mut_ptr(), &mut capacity);
        if second != ERROR_SUCCESS {
            return Err(second);
        }
        Ok(wide_string(
            &buffer[..capacity.min(buffer.len() as u32) as usize],
        ))
    }

    fn msi_string(call: impl FnMut(*mut u16, &mut u32) -> u32) -> Option<String> {
        msi_string_checked(call).ok()
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn wide_string(buffer: &[u16]) -> String {
        let end = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    /// Accepts only the canonical braced GUID form Windows Installer itself
    /// hands back. A padded or otherwise odd value is refused rather than
    /// trimmed: guessing would ask Windows about a code it does not know.
    fn canonical_guid(value: &str) -> Option<String> {
        let bytes = value.as_bytes();
        if bytes.len() != BRACED_GUID_LEN || bytes[0] != b'{' || bytes[BRACED_GUID_LEN - 1] != b'}'
        {
            return None;
        }
        const HYPHENS: [usize; 4] = [9, 14, 19, 24];
        for (index, &byte) in bytes.iter().enumerate().skip(1).take(BRACED_GUID_LEN - 2) {
            if HYPHENS.contains(&index) {
                if byte != b'-' {
                    return None;
                }
            } else if !byte.is_ascii_hexdigit() {
                return None;
            }
        }
        Some(value.to_ascii_uppercase())
    }

    /// Kept for parity with the C# reader's error classification; the MSI
    /// errors are also valid `WIN32_ERROR` values.
    #[allow(dead_code)]
    fn is_absent_msi_error(code: u32) -> bool {
        matches!(
            code,
            ERROR_UNKNOWN_PRODUCT | ERROR_UNKNOWN_PATCH | ERROR_UNKNOWN_PROPERTY
        )
    }
}

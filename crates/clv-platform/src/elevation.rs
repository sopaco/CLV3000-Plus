//! Windows UAC elevation helpers.
//!
//! Cleanup touches two kinds of machine-wide state that a normal token cannot
//! modify: the Windows Installer cache and `HKLM` registry keys. Both need the
//! same two primitives:
//!
//! * ask whether the current process already holds an elevated token;
//! * relaunch the executable through the shell's `runas` verb so the user can
//!   approve a UAC prompt.
//!
//! Keeping them in one module means the installer cache and registry cleanup
//! agree on what "elevated" means. macOS has no UAC gate and reports `true`,
//! so callers never offer a meaningless elevation flow there. Linux reports
//! the real effective UID because cleanup can only be retried as root.

/// True when the current process runs with an elevated (administrator) token.
///
/// Windows only; other platforms report `true` because cleanup has no UAC
/// gate to satisfy.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        windows_impl::is_elevated()
    }
    // Linux has no `runas` equivalent in this app, but the effective UID is
    // still meaningful: running as root is the only way a permission-denied
    // removal can succeed. macOS reports `true` because cleanup has no
    // elevation gate there.
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Safety: `geteuid` has no preconditions and cannot fail.
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(target_os = "macos")]
    {
        true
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
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const SW_SHOW_NORMAL: i32 = SW_SHOWNORMAL;

    pub(super) fn is_elevated() -> bool {
        let mut token: HANDLE = ptr::null_mut();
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

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

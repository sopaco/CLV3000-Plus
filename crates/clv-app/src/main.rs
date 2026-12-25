// Windows 下以 GUI 子系统链接：双击启动不再弹出黑色终端窗口。
// 从终端（cargo run）启动时 stdout 句柄仍会被继承，debug 日志输出不受影响。
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod actions;
mod app;
mod assets;
mod i18n;
mod platform;
mod prelude;
mod services;
pub mod theme;
pub mod tray;
pub mod ui;
mod views;

use actions::{
    CloseWindow, ExportReport, NavAgent, NavApps, NavCleanup, NavDashboard, NavLargeFiles,
    NavProcess, NavSettings, NavStartup, OpenDiagnostics, PrivacyEnterCancel, ScanNow, UndoCleanup,
};
use app::state::{AppPage, AppStore};
use app::{ClvApp, shell::AppShell};
use clv_core::{load_settings, resolve_language};
use gpui_kit::component::*;
use gpui_kit::*;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use theme::apply_theme;
use tray::{TrayAction, TrayController, TrayPending, new_pending_slot, take_pending};

static TRAY_PENDING: OnceLock<TrayPending> = OnceLock::new();
static MAIN_WINDOW: Mutex<Option<WindowHandle<Root>>> = Mutex::new(None);
/// Global handle to the app store so keyboard shortcuts (which dispatch
/// outside any view) can reach it. `Entity` is Arc-backed and `Send + Sync`,
/// the same static-`Mutex` pattern as `MAIN_WINDOW`.
static APP_STORE: Mutex<Option<Entity<AppStore>>> = Mutex::new(None);

fn register_app_store(store: Entity<AppStore>) {
    if let Ok(mut slot) = APP_STORE.lock() {
        *slot = Some(store);
    }
}

/// Run `f` against the registered store, if any. The store is kept alive by
/// this registry even after the main window closes, so `update` cannot hit a
/// released entity.
fn with_app_store(cx: &mut App, f: impl FnOnce(&mut AppStore, &mut Context<AppStore>)) {
    let Some(store) = APP_STORE.lock().ok().and_then(|slot| slot.clone()) else {
        return;
    };
    store.update(cx, f);
}

fn tray_pending() -> TrayPending {
    TRAY_PENDING
        .get_or_init(|| {
            let pending = new_pending_slot();
            let lang = resolve_language(load_settings().language);
            // On Linux `TrayController::install` is a no-op stub: `tray-icon`/
            // `muda` build GTK menus which need `gtk::init` and a GTK main
            // loop, while GPUI owns its own event loop. A StatusNotifier
            // backend is still to be added, so the expected "failure" there
            // must not be logged as a warning on every launch.
            if !TrayController::install("CLV3000 Plus", pending.clone(), lang)
                && !cfg!(target_os = "linux")
            {
                tracing::warn!("system tray unavailable on this platform");
            }
            pending
        })
        .clone()
}

fn remember_window(handle: WindowHandle<Root>) {
    if let Ok(mut slot) = MAIN_WINDOW.lock() {
        *slot = Some(handle);
    }
}

/// The window we opened last, as a type-erased handle.
fn tracked_window() -> Option<AnyWindowHandle> {
    MAIN_WINDOW
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .map(AnyWindowHandle::from)
}

fn ensure_main_window(cx: &mut App) {
    cx.activate(true);
    if let Some(handle) = tracked_window()
        && handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok()
    {
        return;
    }
    match open_main_window(cx) {
        Ok(handle) => remember_window(handle),
        Err(e) => tracing::error!("open window: {e}"),
    }
}

fn main() {
    init_tracing();
    install_panic_hook();

    let settings = load_settings();
    let theme = settings.theme;
    // 开机自启（LaunchAgent / HKCU Run）以该参数启动：常驻托盘、不开主窗口。
    // Linux 暂无托盘后端，隐藏窗口会让进程没有任何入口，因此始终开窗。
    let minimized = !cfg!(target_os = "linux") && std::env::args().any(|arg| arg == "--minimized");
    // 提权重启（"以管理员身份重启"）以该参数启动：开窗后立即扫描，让只有
    // 管理员令牌才能列出的安装包缓存项直接出现。
    let scan_on_start = std::env::args().any(|arg| arg == "--scan");
    let application = gpui_kit::application().with_assets(assets::Assets);
    application.on_reopen(|app| {
        // Fired when the app is re-activated — typically by clicking the dock
        // icon after the last window was closed. Reuse a window that is already
        // around instead of stacking a second one.
        ensure_main_window(app);
    });
    application.run(move |cx| {
        gpui_kit::init(cx);
        apply_theme(theme, cx);
        platform::apply_app_icon();
        init_window_close_shortcuts(cx);
        init_shortcuts(cx);
        let _ = tray_pending();
        let pending = tray_pending();
        // Must be set before `build_root_view` runs; `ClvApp::new` consumes it
        // when it decides whether to scan on startup.
        if scan_on_start {
            tray::request_scan();
        }
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let action = take_pending(&pending);
                if action.is_none() {
                    continue;
                }
                cx.update(|cx| match action {
                    Some(TrayAction::Open) => ensure_main_window(cx),
                    Some(TrayAction::Scan) => ensure_main_window(cx),
                    Some(TrayAction::Quit) => cx.quit(),
                    None => {}
                });
            }
        })
        .detach();
        #[cfg(target_os = "macos")]
        init_macos_menus(cx);
        let options = window_options(cx);
        cx.spawn(async move |cx| {
            if !minimized {
                let handle = cx.open_window(options, build_root_view)?;
                remember_window(handle);
            }
            Ok::<_, anyhow::Error>(())
        })
        .detach();
    });
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        // The sidebar needs ~852px unshrunk (title bar 34 + logo 88 + seven
        // 86px nav items + gaps + settings 98); 920 keeps a comfortable
        // margin and clamps gracefully to shorter displays (Bounds::centered
        // caps the request at the visible bounds).
        window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(800.)), cx)),
        // Keep the three-column shell usable: below this the sidebar and the
        // detail pane start overlapping. 1366×768 laptops are the floor target
        // (only ~720px of usable height after the Windows taskbar), so the
        // minimum height must fit inside it; the nav column scrolls when the
        // eight items no longer fit at that height. The default 1280×920 is
        // unchanged — Bounds::centered caps it at the visible bounds.
        window_min_size: Some(size(px(1024.), px(680.))),
        // Linux desktop environments associate a running window with its
        // launcher through the window's app id: WM_CLASS on X11,
        // xdg_toplevel.app_id on Wayland. It must match the desktop file name
        // (`io.github.sopaco.CLV3000-Plus.desktop`, which is also the Flatpak
        // app id), otherwise clicking the launcher is treated as a new
        // application and the dock shows a duplicate entry.
        #[cfg(target_os = "linux")]
        app_id: Some("io.github.sopaco.CLV3000-Plus".to_string()),
        #[cfg(not(target_os = "linux"))]
        app_id: Some("clv3000-plus".to_string()),
        titlebar: Some(TitleBar::title_bar_options()),
        ..WindowOptions::default()
    }
}

fn build_root_view(window: &mut Window, cx: &mut App) -> Entity<Root> {
    let app = cx.new(|cx| ClvApp::new(window, cx));
    register_app_store(app.read(cx).store_entity());
    let shell = cx.new(|cx| AppShell::new(app, window, cx));
    cx.new(|cx| Root::new(shell, window, cx))
}

fn open_main_window(app: &mut App) -> anyhow::Result<WindowHandle<Root>> {
    let handle = app.open_window(window_options(app), build_root_view)?;
    remember_window(handle);
    Ok(handle)
}

/// Close the focused window — the target of ⌘W and the "Close Window" menu item.
///
/// The removal must be **deferred** rather than performed inline. gpui invokes
/// action listeners while the target window is off `App::windows`: the window is
/// `take()`n for the duration of the update that dispatches the action, and a
/// nested `WindowHandle::update` therefore fails with "window not found" —
/// silently, if the error is discarded. The window then never closes even though
/// the handler ran. Deferring to the next effect cycle performs the removal once
/// the window is back on the stack, which is also the point where the native
/// window is torn down (dropping the platform window closes it).
///
/// Prefer the platform's active window; fall back to the window we track, since
/// `active_window()` reports `None` whenever the app is not frontmost.
fn close_active_window(_: &CloseWindow, cx: &mut App) {
    let Some(handle) = cx.active_window().or_else(tracked_window) else {
        return;
    };
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    });
}

/// Bind ⌘W to [`CloseWindow`] and register the global handler.
///
/// The key binding is also what gives the macOS "Close Window" menu item its ⌘W
/// key equivalent, so keep it even though AppKit routes the shortcut through the
/// menu item rather than delivering a key event. The interceptor covers platforms
/// where a bare ⌘W reaches us without a menu taking it first. Note that gpui
/// always hands interceptors `action: None`, so the guard below only skips the
/// work when a future version starts populating it.
fn init_window_close_shortcuts(cx: &mut App) {
    // gpui-pre 0.3.15 (gpui-kit 0.12) resolves `secondary-` only through
    // `Keystroke::parse_with_os`; `KeyBinding::new` uses the static parser and
    // panics at startup on it. Spell out the equivalent explicitly instead:
    // ⌘W on macOS, Ctrl+W on Windows/Linux. The `cmd-w` binding stays
    // unconditional because macOS menus read their key equivalent from it.
    // `cfg!` (rather than `#[cfg]`) keeps the Windows binding type-checked in
    // macOS builds too — cross-compiling this target needs `llvm-rc`.
    let mut bindings = vec![KeyBinding::new("cmd-w", CloseWindow, None)];
    if !cfg!(target_os = "macos") {
        bindings.push(KeyBinding::new("ctrl-w", CloseWindow, None));
    }
    cx.bind_keys(bindings);
    // Inside the privacy confirmation dialog Enter must cancel, not confirm:
    // an accidental keypress must not delete traces the user did not click to
    // delete. The context only matches while that dialog's footer has focus.
    cx.bind_keys([KeyBinding::new(
        "enter",
        PrivacyEnterCancel,
        Some("PrivacyDialog"),
    )]);
    cx.on_action(close_active_window);
    let _ = cx.intercept_keystrokes(|event, _window, cx| {
        if event.action.is_some() {
            return;
        }
        if is_cmd_close_window(&event.keystroke) {
            close_active_window(&CloseWindow, cx);
            cx.stop_propagation();
        }
    });
}

fn is_cmd_close_window(keystroke: &Keystroke) -> bool {
    keystroke.modifiers.platform
        && !keystroke.modifiers.control
        && !keystroke.modifiers.alt
        && !keystroke.modifiers.function
        && keystroke.key.eq_ignore_ascii_case("w")
}

/// Bind the global keyboard shortcuts and register their handlers:
/// F5 rescans, Ctrl-1..8 jump between the sidebar pages.
///
/// The handlers are app-level (`cx.on_action`, the same pattern as
/// [`close_active_window`]) so they work regardless of which view holds
/// focus. They run at the end of the bubble phase: views keep priority for
/// the same action names, which none currently define. On macOS the Ctrl-N
/// bindings also fire (as literal ⌃N), which is harmless. The store may not
/// exist yet (window not opened — e.g. tray-only startup via `--minimized`);
/// `with_app_store` then turns the shortcut into a no-op.
fn init_shortcuts(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("f5", ScanNow, None),
        KeyBinding::new("ctrl-1", NavDashboard, None),
        KeyBinding::new("ctrl-2", NavCleanup, None),
        KeyBinding::new("ctrl-3", NavAgent, None),
        KeyBinding::new("ctrl-4", NavStartup, None),
        KeyBinding::new("ctrl-5", NavProcess, None),
        KeyBinding::new("ctrl-6", NavLargeFiles, None),
        KeyBinding::new("ctrl-7", NavApps, None),
        KeyBinding::new("ctrl-8", NavSettings, None),
    ]);
    cx.on_action(scan_now_action);
    cx.on_action(nav_dashboard_action);
    cx.on_action(nav_cleanup_action);
    cx.on_action(nav_agent_action);
    cx.on_action(nav_startup_action);
    cx.on_action(nav_process_action);
    cx.on_action(nav_large_files_action);
    cx.on_action(nav_apps_action);
    cx.on_action(nav_settings_action);
    cx.on_action(undo_cleanup_action);
    cx.on_action(export_report_action);
    cx.on_action(open_diagnostics_action);
}

fn undo_cleanup_action(_: &UndoCleanup, cx: &mut App) {
    with_app_store(cx, |store, cx| store.undo_last_cleanup(cx));
}

fn export_report_action(_: &ExportReport, cx: &mut App) {
    with_app_store(cx, |store, cx| store.export_scan_report(cx));
}

fn open_diagnostics_action(_: &OpenDiagnostics, _: &mut App) {
    if let Some(dir) = clv_core::diagnostics_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = open::that(dir);
    }
}

fn scan_now_action(_: &ScanNow, cx: &mut App) {
    // `start_scan` restarts in-flight scans itself, so a second F5 is safe.
    with_app_store(cx, |store, cx| store.start_scan(cx));
}

fn nav_to(page: AppPage, cx: &mut App) {
    // `set_page` is a no-op for the current page.
    with_app_store(cx, |store, cx| store.set_page(page, cx));
}

fn nav_dashboard_action(_: &NavDashboard, cx: &mut App) {
    nav_to(AppPage::Dashboard, cx);
}

fn nav_cleanup_action(_: &NavCleanup, cx: &mut App) {
    nav_to(AppPage::Cleanup, cx);
}

fn nav_agent_action(_: &NavAgent, cx: &mut App) {
    nav_to(AppPage::Agent, cx);
}

fn nav_startup_action(_: &NavStartup, cx: &mut App) {
    // Login-item enumeration has no Linux backend and the page is hidden from
    // the sidebar there, so the shortcut must not jump to an empty view.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    nav_to(AppPage::Startup, cx);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = cx;
}

fn nav_process_action(_: &NavProcess, cx: &mut App) {
    nav_to(AppPage::Process, cx);
}

fn nav_large_files_action(_: &NavLargeFiles, cx: &mut App) {
    nav_to(AppPage::LargeFiles, cx);
}

fn nav_apps_action(_: &NavApps, cx: &mut App) {
    // App-bundle enumeration is macOS/Windows only; the page is hidden on
    // Linux, so the shortcut stays a no-op there.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    nav_to(AppPage::Apps, cx);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = cx;
}

fn nav_settings_action(_: &NavSettings, cx: &mut App) {
    nav_to(AppPage::Settings, cx);
}

#[cfg(target_os = "macos")]
fn init_macos_menus(cx: &mut App) {
    cx.set_menus(vec![
        Menu::new("File").items(vec![
            MenuItem::action("Export Scan Report…", ExportReport),
            MenuItem::action("Restore Last Cleanup", UndoCleanup),
            MenuItem::action("Open Diagnostics Folder", OpenDiagnostics),
        ]),
        Menu::new("Window").items(vec![MenuItem::action("Close Window", CloseWindow)]),
    ]);
}

fn init_tracing() {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::from_default_env()
        .add_directive("clv_app=info".parse().unwrap())
        .add_directive("clv_core=info".parse().unwrap())
        .add_directive("clv_platform=info".parse().unwrap());

    #[cfg(debug_assertions)]
    {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }

    #[cfg(not(debug_assertions))]
    {
        use std::fs::OpenOptions;

        // Release builds used to have an empty `init_tracing`, so every
        // warn/error from cleanup, startup and the platform layer was silently
        // discarded. Write them to a bounded rotating file instead.
        if let Some(dir) = clv_core::diagnostics_dir() {
            if std::fs::create_dir_all(&dir).is_ok() {
                let path = dir.join("clv3000-plus.log");
                rotate_log_if_needed(&path);
                if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
                    tracing_subscriber::fmt()
                        .with_env_filter(filter)
                        .with_ansi(false)
                        .with_writer(std::sync::Mutex::new(file))
                        .init();
                    tracing::info!(
                        "CLV3000 Plus {} started ({} {})",
                        env!("CARGO_PKG_VERSION"),
                        std::env::consts::OS,
                        std::env::consts::ARCH
                    );
                    return;
                }
            }
        }
        // Last resort: keep warnings on stderr rather than dropping them.
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }
}

#[cfg(not(debug_assertions))]
fn rotate_log_if_needed(path: &std::path::Path) {
    const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        let backup = path.with_extension("log.1");
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::rename(path, &backup);
    }
}

/// `panic = "abort"` means there is no unwinding and no stack to recover, so
/// at least leave a machine-readable crash summary next to the release log.
/// Panic hooks still run before abort.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let message = if let Some(text) = payload.downcast_ref::<&str>() {
            *text
        } else if let Some(text) = payload.downcast_ref::<String>() {
            text.as_str()
        } else {
            "unknown panic"
        };
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown".to_string());
        // A crash report without a stack is a location, not a diagnosis. This
        // capture ignores `RUST_BACKTRACE` on purpose, so the file is
        // self-sufficient on a user's machine where no env var is set.
        let backtrace = std::backtrace::Backtrace::force_capture();
        let summary = format!(
            "CLV3000 Plus {} crashed\nOS: {} {}\nLocation: {}\nMessage: {}\nBacktrace:\n{backtrace}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            location,
            message
        );
        eprintln!("{summary}");
        if let Some(dir) = clv_core::diagnostics_dir()
            && std::fs::create_dir_all(&dir).is_ok()
        {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or(0);
            let _ = std::fs::write(dir.join(format!("crash-{stamp}.txt")), &summary);
        }
        default_hook(info);
    }));
}

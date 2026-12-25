//! Windows app-discovery and cleanup plumbing (M2).
//!
//! The domain matching lives in `clv-core::apps`; this module only touches
//! OS-specific APIs:
//!
//! * registry enumeration of the uninstall keys (`HKLM`, `WOW6432Node`, `HKCU`);
//! * registry-residue candidates under `Software\`;
//! * Start Menu / Desktop `.lnk` collection (filename-only: `.lnk` targets are
//!   not resolved — see `collect_shortcuts`);
//! * AppData / ProgramData residue roots;
//! * registry deletion with a mandatory `reg export` backup, restore via
//!   `reg import`, and official-uninstaller execution (parsed command line,
//!   never handed to `cmd /C`, with a timeout and stderr capture).
//!
//! Every public function has a non-Windows stub so the rest of the workspace
//! compiles and the macOS build is unaffected.

use clv_core::{ScanItem, TrashedEntry, TrashedEntryKind, WindowsScanInputs};
use std::path::PathBuf;

/// Result of removing registry keys. Each success carries the `.reg` backup
/// that can be re-imported from cleanup history.
#[derive(Debug, Clone, Default)]
pub struct RegistryCleanReport {
    pub succeeded: Vec<RegistryBackup>,
    pub failed: Vec<(String, String)>,
    /// True when at least one key was skipped solely because the process does
    /// not hold an elevated token. The UI uses this to offer "restart as
    /// administrator" instead of leaving the user with a dead-end error.
    pub elevation_required: bool,
}

#[derive(Debug, Clone)]
pub struct RegistryBackup {
    /// Full key path that was exported and deleted.
    pub key_path: String,
    /// Display name of the residue entry.
    pub name: String,
    /// `.reg` file created by `reg export`.
    pub backup_path: PathBuf,
}

/// Collects every Windows-specific input for [`clv_core::scan_apps`].
pub fn collect_windows_scan_inputs() -> WindowsScanInputs {
    #[cfg(windows)]
    {
        windows_impl::collect()
    }
    #[cfg(not(windows))]
    {
        WindowsScanInputs::default()
    }
}

/// Exports and deletes `RegistryLeftover` items. Every key is backed up with
/// `reg export` first. Machine-wide `HKLM` keys additionally require an
/// elevated token: when the process lacks one they are skipped and reported in
/// [`RegistryCleanReport::failed`] with `elevation_required` set, so the UI can
/// offer the restart-as-administrator flow instead of silently failing.
pub fn clean_registry_keys(items: &[ScanItem]) -> RegistryCleanReport {
    #[cfg(windows)]
    {
        windows_impl::clean_registry_keys(items)
    }
    #[cfg(not(windows))]
    {
        RegistryCleanReport {
            succeeded: Vec::new(),
            failed: items
                .iter()
                .map(|i| {
                    (
                        i.path.display().to_string(),
                        "registry cleanup is only available on Windows".to_string(),
                    )
                })
                .collect(),
            elevation_required: false,
        }
    }
}

/// Re-imports a registry backup created by [`clean_registry_keys`].
pub fn restore_registry_backup(entry: &TrashedEntry) -> anyhow::Result<()> {
    if entry.kind != TrashedEntryKind::RegistryKey {
        anyhow::bail!("not a registry backup entry");
    }
    #[cfg(windows)]
    {
        windows_impl::restore(entry)
    }
    #[cfg(not(windows))]
    {
        let _ = entry;
        anyhow::bail!("registry restore is only available on Windows")
    }
}

/// Runs an app's official uninstaller (`UninstallString`), blocking until it
/// exits (or a timeout kills it). The command line is parsed into program +
/// arguments and launched directly — never through `cmd /C` — so registry
/// content cannot inject shell metacharacters. The caller rescans residue
/// afterwards. On failure the returned error carries the exit code and the
/// uninstaller's stderr.
pub fn run_uninstaller(uninstall_string: &str) -> anyhow::Result<i32> {
    #[cfg(windows)]
    {
        windows_impl::run_uninstaller(uninstall_string)
    }
    #[cfg(not(windows))]
    {
        let _ = uninstall_string;
        anyhow::bail!("running uninstallers is only available on Windows")
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use crate::elevation::is_elevated;
    use clv_core::{
        RegistryAppRecord, RegistryHive, RegistryResidueCandidate, ResidueRoot, ShortcutCandidate,
    };
    use std::path::Path;
    use std::process::{Child, ExitStatus, Stdio};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use winreg::enums::*;
    use winreg::{HKEY, RegKey};

    /// Uninstall-key roots in scan order. Machine-wide first (registry apps
    /// are user-visible either way); `HKCU` follows.
    const UNINSTALL_SOURCES: &[(RegistryHive, &str)] = &[
        (
            RegistryHive::Machine,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            RegistryHive::Machine,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            RegistryHive::User,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];

    /// First-level `Software\` roots that may hold per-app residue.
    const RESIDUE_ROOTS: &[(RegistryHive, &str)] = &[
        (RegistryHive::User, "Software"),
        (RegistryHive::Machine, "SOFTWARE"),
    ];

    /// Well-known containers that never represent a single app.
    const RESIDUE_SKIP: &[&str] = &[
        "Classes",
        "Clients",
        "Microsoft",
        "Policies",
        "RegisteredApplications",
        "WOW6432Node",
        "Wow6432Node",
    ];

    fn hkey(hive: RegistryHive) -> HKEY {
        match hive {
            RegistryHive::Machine => HKEY_LOCAL_MACHINE,
            RegistryHive::User => HKEY_CURRENT_USER,
        }
    }

    fn hive_prefix(hive: RegistryHive) -> &'static str {
        hive.token()
    }

    fn read_string(key: &RegKey, name: &str) -> Option<String> {
        key.get_value::<String, _>(name)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    fn read_u32(key: &RegKey, name: &str) -> Option<u32> {
        if let Ok(value) = key.get_value::<u32, _>(name) {
            return Some(value);
        }
        read_string(key, name)?.parse().ok()
    }

    pub fn collect() -> WindowsScanInputs {
        WindowsScanInputs {
            registry_apps: collect_registry_apps(),
            registry_residue: collect_registry_residue(),
            shortcuts: collect_shortcuts(),
            residue_roots: collect_residue_roots(),
            // Collected by the Clean-page scan only; the apps view does not
            // need it, so `collect_windows_scan_inputs` leaves it empty.
            installer_cache: clv_core::InstallerCacheCensus::default(),
        }
    }

    fn collect_registry_apps() -> Vec<RegistryAppRecord> {
        let mut apps = Vec::new();
        for (hive, path) in UNINSTALL_SOURCES {
            let Ok(root) = RegKey::predef(hkey(*hive)).open_subkey_with_flags(path, KEY_READ)
            else {
                continue;
            };
            for subkey_name in root.enum_keys().flatten() {
                let Ok(key) = root.open_subkey_with_flags(&subkey_name, KEY_READ) else {
                    continue;
                };
                // System components and updates are not user-facing apps.
                if read_u32(&key, "SystemComponent") == Some(1) {
                    continue;
                }
                if read_string(&key, "ParentKeyName").is_some() {
                    continue;
                }
                let Some(display_name) = read_string(&key, "DisplayName") else {
                    continue;
                };
                let install_location = read_string(&key, "InstallLocation")
                    .map(|s| PathBuf::from(s.trim_matches('"')))
                    .filter(|p| !p.as_os_str().is_empty());
                let estimated_size_bytes = read_u32(&key, "EstimatedSize")
                    .map(|kb| u64::from(kb) * 1024)
                    .unwrap_or(0);
                apps.push(RegistryAppRecord {
                    display_name,
                    display_version: read_string(&key, "DisplayVersion"),
                    publisher: read_string(&key, "Publisher"),
                    install_location,
                    uninstall_string: read_string(&key, "UninstallString"),
                    estimated_size_bytes,
                    hive: *hive,
                    key_path: format!(r"{}\{}\{}", hive_prefix(*hive), path, subkey_name),
                });
            }
        }
        apps
    }

    fn collect_registry_residue() -> Vec<RegistryResidueCandidate> {
        let mut candidates = Vec::new();
        for (hive, path) in RESIDUE_ROOTS {
            let Ok(root) = RegKey::predef(hkey(*hive)).open_subkey_with_flags(path, KEY_READ)
            else {
                continue;
            };
            for name in root.enum_keys().flatten() {
                if RESIDUE_SKIP
                    .iter()
                    .any(|skip| skip.eq_ignore_ascii_case(&name))
                {
                    continue;
                }
                candidates.push(RegistryResidueCandidate {
                    key_path: format!(r"{}\{}\{}", hive_prefix(*hive), path, name),
                    name,
                    hive: *hive,
                });
            }
        }
        candidates
    }

    /// Generic shortcut names that are not app identities. Windows `.lnk`
    /// targets are deliberately left unresolved (no COM `IShellLink` in our
    /// dependency set), so the domain layer can only match on the filename
    /// (`best_shortcut_app` -> `best_windows_app`, which also allows fuzzy
    /// containment). Skipping these names here is a conservative first line
    /// of defence against attributing an uninstaller / help / website link
    /// to an installed app.
    const GENERIC_SHORTCUT_PREFIXES: &[&str] = &[
        "uninstall",
        "remove",
        "readme",
        "help",
        "documentation",
        "website",
        "homepage",
        "support",
        "manual",
        "license",
        "about",
        "setup",
        "install",
        "update",
        "卸载",
        "帮助",
        "说明",
        "官网",
        "更新",
        "安装",
    ];

    fn is_generic_shortcut(stem: &str) -> bool {
        let lower = stem.trim().to_lowercase();
        lower.chars().count() < 3
            || GENERIC_SHORTCUT_PREFIXES
                .iter()
                .any(|prefix| lower.starts_with(*prefix))
    }

    fn collect_shortcuts() -> Vec<ShortcutCandidate> {
        let mut folders = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            folders.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(programdata) = std::env::var("PROGRAMDATA") {
            folders.push(PathBuf::from(programdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            folders.push(PathBuf::from(profile).join("Desktop"));
        }
        if let Ok(public) = std::env::var("PUBLIC") {
            folders.push(PathBuf::from(public).join("Desktop"));
        }

        let mut shortcuts = Vec::new();
        for folder in folders {
            for entry in walkdir::WalkDir::new(&folder)
                .max_depth(4)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                let path = entry.path();
                if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
                {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Shortcut".to_string());
                // `target: None` is intentional and part of the data contract:
                // no COM `IShellLink` in our dependency set means **filename
                // only** matching (PRD §7.2). Never fabricate a target here —
                // a wrong path would be trusted as a high-confidence match
                // downstream. Generic/uninstaller shortcuts are skipped above
                // so filename fallback cannot mis-attribute them.
                if is_generic_shortcut(&stem) {
                    continue;
                }
                shortcuts.push(ShortcutCandidate {
                    name: stem,
                    path: path.to_path_buf(),
                    target: None,
                    size_bytes: entry.metadata().map(|m| m.len()).unwrap_or(0),
                });
            }
        }
        shortcuts
    }

    fn collect_residue_roots() -> Vec<ResidueRoot> {
        use clv_core::CleanupCategory;
        let mut roots = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            roots.push(ResidueRoot {
                path: PathBuf::from(appdata),
                category: CleanupCategory::AppSupport,
            });
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            roots.push(ResidueRoot {
                path: PathBuf::from(local),
                category: CleanupCategory::AppSupport,
            });
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            roots.push(ResidueRoot {
                path: PathBuf::from(profile).join(r"AppData\LocalLow"),
                category: CleanupCategory::AppSupport,
            });
        }
        if let Ok(programdata) = std::env::var("PROGRAMDATA") {
            roots.push(ResidueRoot {
                path: PathBuf::from(programdata),
                category: CleanupCategory::AppSupport,
            });
        }
        roots
    }

    /// Splits `HKCU\Software\Vendor` into hive + remaining key path.
    fn parse_key_path(raw: &str) -> Option<(RegistryHive, String)> {
        let (hive, rest) = raw.split_once('\\')?;
        let hive = match hive {
            "HKCU" => RegistryHive::User,
            "HKLM" => RegistryHive::Machine,
            _ => return None,
        };
        Some((hive, rest.to_string()))
    }

    fn backup_dir() -> anyhow::Result<PathBuf> {
        let dir = directories::ProjectDirs::from("com", "clv3000", "plus")
            .map(|d| d.data_dir().join("registry_backups"))
            .ok_or_else(|| anyhow::anyhow!("no data directory"))?;
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn backup_file(key_path: &str, dir: &Path) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let sanitized: String = key_path
            .chars()
            .map(|c| if c == '\\' || c == '/' { '_' } else { c })
            .collect();
        dir.join(format!("{stamp}-{sanitized}.reg"))
    }

    pub fn clean_registry_keys(items: &[ScanItem]) -> RegistryCleanReport {
        let mut report = RegistryCleanReport::default();
        let Ok(dir) = backup_dir() else {
            report.failed.extend(
                items
                    .iter()
                    .map(|i| (i.path.display().to_string(), "no backup directory".into())),
            );
            return report;
        };
        let elevated = is_elevated();
        for item in items {
            let raw = item.path.display().to_string();
            let Some((hive, _)) = parse_key_path(&raw) else {
                report
                    .failed
                    .push((raw, "unrecognized registry path".into()));
                continue;
            };
            if hive == RegistryHive::Machine && !elevated {
                // HKLM is machine-wide: `reg delete` under a non-elevated
                // process fails with access denied. Flag it so the caller can
                // offer the restart-as-administrator flow instead of a
                // dead-end failure message.
                report.elevation_required = true;
                report.failed.push((
                    raw,
                    "HKLM (machine-wide) key requires administrator privileges; restart the app as administrator and retry".into(),
                ));
                continue;
            }
            let backup = backup_file(&raw, &dir);
            let exported = std::process::Command::new("reg")
                .args(["export", &raw, &backup.to_string_lossy(), "/y"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !exported {
                report
                    .failed
                    .push((raw.clone(), "reg export failed".into()));
                continue;
            }
            let deleted = std::process::Command::new("reg")
                .args(["delete", &raw, "/f"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !deleted {
                // Keep the backup — it is harmless and may help recovery.
                report
                    .failed
                    .push((raw.clone(), "reg delete failed (backup kept)".into()));
                continue;
            }
            report.succeeded.push(RegistryBackup {
                key_path: raw,
                name: item.name.clone(),
                backup_path: backup,
            });
        }
        report
    }

    pub fn restore(entry: &TrashedEntry) -> anyhow::Result<()> {
        if !entry.trash_path.exists() {
            anyhow::bail!("registry backup is gone");
        }
        let status = std::process::Command::new("reg")
            .args(["import", &entry.trash_path.to_string_lossy()])
            .status()?;
        if !status.success() {
            anyhow::bail!("reg import failed");
        }
        Ok(())
    }

    /// Maximum time an uninstaller may run before it is killed. GUI
    /// uninstallers wait for user input, so this is intentionally generous.
    const UNINSTALL_TIMEOUT: Duration = Duration::from_secs(600);

    /// Shell interpreters / script hosts. An `UninstallString` starting with
    /// one of these carries inline commands: even with argument-by-argument
    /// `Command` construction, `cmd /C` and friends re-parse `&`, `|`, `^`
    /// from their arguments, re-opening the injection surface. Refuse them.
    const UNSAFE_PROGRAM_STEMS: &[&str] =
        &["cmd", "powershell", "pwsh", "mshta", "wscript", "cscript"];
    const SCRIPT_EXTENSIONS: &[&str] = &["bat", "cmd", "vbs", "js", "jse", "wsf", "ps1"];

    /// Splits a Windows command line into `(program, args)` following the
    /// `CommandLineToArgvW` quoting rules (quotes group a token; backslashes
    /// only escape a following quote). Tokens are never re-joined into a
    /// shell string — the caller passes them to `Command` separately.
    fn split_uninstall_command(raw: &str) -> Option<(String, Vec<String>)> {
        let mut tokens = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        let mut started = false;
        let mut chars = raw.chars().peekable();

        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    in_quotes = !in_quotes;
                    started = true;
                }
                '\\' => {
                    let mut slashes = 1;
                    while chars.peek() == Some(&'\\') {
                        chars.next();
                        slashes += 1;
                    }
                    if chars.peek() == Some(&'"') {
                        cur.push_str(&"\\".repeat(slashes / 2));
                        if slashes % 2 == 1 {
                            cur.push('"'); // escaped literal quote
                        } else {
                            in_quotes = !in_quotes; // quote toggles grouping
                        }
                        chars.next(); // consume the quote either way
                    } else {
                        cur.push_str(&"\\".repeat(slashes));
                    }
                    started = true;
                }
                ' ' | '\t' if !in_quotes => {
                    if started {
                        tokens.push(std::mem::take(&mut cur));
                        started = false;
                    }
                }
                other => {
                    cur.push(other);
                    started = true;
                }
            }
        }
        if started {
            tokens.push(cur);
        }
        let mut iter = tokens.into_iter();
        let program = iter.next()?;
        if program.is_empty() {
            return None;
        }
        Some((program, iter.collect()))
    }

    fn unsafe_program_reason(program: &str) -> Option<String> {
        let path = Path::new(program);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if UNSAFE_PROGRAM_STEMS.iter().any(|s| stem == *s) {
            return Some(format!("program is a shell/script host ({program})"));
        }
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .is_some_and(|ext| SCRIPT_EXTENSIONS.iter().any(|s| ext == *s))
        {
            return Some(format!("program is a script file ({program})"));
        }
        None
    }

    /// Resolves `program` to an existing executable. Explicit paths are taken
    /// as-is (with an `.exe` fallback); bare names are looked up in
    /// `%WINDIR%\System32` and `PATH` (e.g. `MsiExec`, `RunDll32`).
    fn resolve_program(program: &str) -> Option<PathBuf> {
        let raw = PathBuf::from(program);
        let has_path = raw.is_absolute() || program.contains('\\') || program.contains('/');
        let lower = program.to_ascii_lowercase();
        let exe_name = if lower.ends_with(".exe") || lower.ends_with(".com") {
            program.to_string()
        } else {
            format!("{program}.exe")
        };

        if has_path {
            if raw.is_file() {
                return Some(raw);
            }
            let with_ext = PathBuf::from(&exe_name);
            return with_ext.is_file().then_some(with_ext);
        }

        let mut dirs = Vec::new();
        if let Some(windir) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(windir).join("System32"));
        }
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }
        dirs.into_iter()
            .map(|dir| dir.join(&exe_name))
            .find(|candidate| candidate.is_file())
    }

    fn wait_with_timeout(child: &mut Child, timeout: Duration) -> anyhow::Result<ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!(
                    "uninstaller timed out after {}s and was terminated",
                    timeout.as_secs()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn run_uninstaller(uninstall_string: &str) -> anyhow::Result<i32> {
        let raw = uninstall_string.trim();
        let (program, args) = split_uninstall_command(raw)
            .ok_or_else(|| anyhow::anyhow!("cannot parse UninstallString: {raw}"))?;
        if let Some(reason) = unsafe_program_reason(&program) {
            anyhow::bail!(
                "refusing to run UninstallString ({reason}); uninstall this app manually from Windows Settings"
            );
        }
        let exe = resolve_program(&program)
            .ok_or_else(|| anyhow::anyhow!("uninstaller executable not found: {program}"))?;

        // Capture stderr via a temp file instead of a pipe: a pipe left
        // unread while we poll `try_wait` can fill up and deadlock a chatty
        // uninstaller. `Stdio::from(File)` never blocks the child.
        let stderr_path = std::env::temp_dir().join(format!(
            "clv3000-uninstall-{}-{}.log",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let stderr_file = std::fs::File::create(&stderr_path)
            .map_err(|e| anyhow::anyhow!("cannot create uninstaller log: {e}"))?;

        let mut child = std::process::Command::new(&exe)
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr_file))
            .spawn()
            .map_err(|e| anyhow::anyhow!("cannot start uninstaller {}: {e}", exe.display()))?;

        let waited = wait_with_timeout(&mut child, UNINSTALL_TIMEOUT);
        let stderr = std::fs::read_to_string(&stderr_path).unwrap_or_default();
        let _ = std::fs::remove_file(&stderr_path);
        let status = waited?;
        let code = status.code().unwrap_or(-1);

        if !status.success() {
            let detail = stderr.trim();
            if detail.is_empty() {
                anyhow::bail!("uninstaller {} exited with code {code}", exe.display());
            }
            anyhow::bail!(
                "uninstaller {} exited with code {code}: {detail}",
                exe.display()
            );
        }
        Ok(code)
    }
}

use std::env;
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::sync::OnceLock;

pub fn user_home_dir() -> Option<PathBuf> {
    directories::UserDirs::new().map(|d| d.home_dir().to_path_buf())
}

pub fn default_scan_paths() -> Vec<PathBuf> {
    let home = user_home_dir().unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "windows")]
    {
        vec![
            home.join("Projects"),
            home.join("projects"),
            home.join("source").join("repos"),
            home.join("Documents").join("GitHub"),
            home.join("Documents").join("Source"),
            home.join("Documents"),
            home.join("Desktop"),
            home.join("dev"),
            home.join("Dev"),
            home.join("code"),
            home.join("Code"),
            home.join("workspace"),
            home.join("Workspace"),
            home.join("repos"),
            home.join("Repos"),
            home.join("work"),
            home.join("Work"),
            home.join("Downloads"),
        ]
    }

    #[cfg(target_os = "macos")]
    {
        vec![
            home.join("Projects"),
            home.join("projects"),
            home.join("Documents"),
            home.join("Desktop"),
            home.join("Developer"),
            home.join("dev"),
            home.join("code"),
            home.join("Code"),
        ]
    }

    // Linux users keep repositories in more varied top-level folders, and the
    // XDG source layout (`~/src`) is common. Listing candidates is cheap: the
    // scanner drops any that do not exist.
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        vec![
            home.join("Projects"),
            home.join("projects"),
            home.join("Workspace"),
            home.join("workspace"),
            home.join("Documents"),
            home.join("Desktop"),
            home.join("Developer"),
            home.join("dev"),
            home.join("code"),
            home.join("Code"),
            home.join("src"),
            home.join("repos"),
            home.join("Repos"),
            home.join("git"),
            home.join("Downloads"),
        ]
    }
}

/// Resolve a global cleanup rule path. Supports `$LOCALAPPDATA/`, `$APPDATA/`,
/// `$TEMP/`, `$USERPROFILE/` prefixes; otherwise treated as relative to home.
pub fn resolve_global_path(relative: &str) -> Option<PathBuf> {
    if let Some(rest) = strip_env_prefix(relative, "$LOCALAPPDATA") {
        let base = env::var("LOCALAPPDATA").ok().map(PathBuf::from)?;
        return Some(base.join(rest));
    }
    if let Some(rest) = strip_env_prefix(relative, "$APPDATA") {
        let base = env::var("APPDATA").ok().map(PathBuf::from)?;
        return Some(base.join(rest));
    }
    if let Some(rest) = strip_env_prefix(relative, "$TEMP") {
        let base = env_temp_dir()?;
        return Some(base.join(rest));
    }
    if let Some(rest) = strip_env_prefix(relative, "$USERPROFILE") {
        let base = user_home_dir()?;
        return Some(base.join(rest));
    }

    let home = user_home_dir()?;
    Some(home.join(relative))
}

fn strip_env_prefix<'a>(relative: &'a str, prefix: &str) -> Option<&'a str> {
    if relative == prefix {
        return Some("");
    }
    let expected = format!("{prefix}/");
    relative
        .strip_prefix(&expected)
        .or_else(|| relative.strip_prefix(prefix))
        .map(|rest| rest.trim_start_matches(['/', '\\']))
}

fn dir_name_in(path: &Path, names: &[&str]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| names.contains(&name))
}

/// VCS / index directories skipped while walking project trees during scan.
pub fn is_scan_skip_dir(path: &Path) -> bool {
    dir_name_in(path, &[".git", ".svn", ".hg", ".terrain"])
}

/// Broader skip list for large-file discovery (also ignore dependency/build trees).
pub fn is_large_file_skip_dir(path: &Path) -> bool {
    dir_name_in(
        path,
        &[".git", ".svn", ".hg", ".terrain", "node_modules", "target"],
    )
}

/// True when running inside a Flatpak sandbox.
///
/// Flatpak gives every app a private `/tmp` and redirects the XDG base
/// directories into `~/.var/app/$FLATPAK_ID`, so host-wide locations are not
/// the ones the user expects to clean. Callers use this to prefer the paths
/// Flatpak exposes for the host instead.
pub fn in_flatpak_sandbox() -> bool {
    env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists()
}

pub fn env_temp_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::var("TEMP")
            .or_else(|_| env::var("TMP"))
            .ok()
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|home| home.join("AppData").join("Local").join("Temp")))
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Inside Flatpak `/tmp` is the sandbox's private tmpfs: listing it
        // would offer to "clean" a throwaway directory instead of the host's.
        if in_flatpak_sandbox() {
            return None;
        }
        // XDG / POSIX order: TMPDIR is the user override, then the legacy
        // TEMP/TMP variables, then the always-present `/tmp`.
        env::var("TMPDIR")
            .or_else(|_| env::var("TEMP"))
            .or_else(|_| env::var("TMP"))
            .ok()
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from("/tmp")))
    }
}

pub fn expand_scan_path(line: &str) -> PathBuf {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return PathBuf::new();
    }

    #[cfg(target_os = "windows")]
    {
        if trimmed.contains('%')
            && let Some(expanded) = expand_windows_percent_vars(trimmed)
        {
            return PathBuf::from(expanded);
        }
    }

    if let Some(rest) = trimmed.strip_prefix("~/") {
        return user_home_dir()
            .map(|home| home.join(rest))
            .unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if trimmed == "~" {
        return user_home_dir().unwrap_or_else(|| PathBuf::from("."));
    }

    PathBuf::from(trimmed)
}

#[cfg(target_os = "windows")]
fn expand_windows_percent_vars(input: &str) -> Option<String> {
    let mut result = input.to_string();
    let mut guard = 0;
    while result.contains('%') {
        guard += 1;
        if guard > 32 {
            return None;
        }
        let start = result.find('%')?;
        let rest = &result[start + 1..];
        let end = rest.find('%')?;
        let var = &rest[..end];
        if var.is_empty() {
            return None;
        }
        let value = env::var(var).ok()?;
        let token = format!("%{var}%");
        result = result.replacen(&token, &value, 1);
    }
    Some(result)
}

/// Root of the Windows Installer cache (`%SystemRoot%\Installer`), resolved
/// from the environment instead of guessed. `None` on non-Windows hosts.
#[cfg(target_os = "windows")]
pub fn windows_installer_root() -> Option<PathBuf> {
    // Both variables are set for any normal session. If neither is, the cache
    // location is unknown and the caller must not guess: a wrong root would
    // either protect the wrong tree or hand an unvetted path to the executor.
    //
    // Cached: the path-protection gate runs once per directory entry while
    // walking, and `%SystemRoot%` does not change during a process's lifetime.
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        env::var_os("SystemRoot")
            .or_else(|| env::var_os("windir"))
            .map(PathBuf::from)
            .filter(|root| !root.as_os_str().is_empty())
            .map(|root| root.join("Installer"))
    })
    .clone()
}

/// True for a root-level `.msi` / `.msp` directly inside `installer_root`.
///
/// The `{GUID}` subfolders under `Installer` hold live cached component files
/// and are deliberately **not** matched: only the package files the cache
/// index references are eligible.
pub fn is_package_in_installer_root(path: &Path, installer_root: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let extension_ok = name
        .rsplit_once('.')
        .map(|(_, extension)| {
            extension.eq_ignore_ascii_case("msi") || extension.eq_ignore_ascii_case("msp")
        })
        .unwrap_or(false);
    if !extension_ok {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    // `fs::canonicalize` hands back a `\\?\` verbatim path on Windows, so a
    // plain string comparison against `%SystemRoot%\Installer` would fail and
    // the package would fall back to "belongs to the OS". Normalise both sides.
    normalized_installer_path(parent) == normalized_installer_path(installer_root)
}

fn normalized_installer_path(path: &Path) -> String {
    let lowered = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let stripped = lowered.strip_prefix("\\\\?\\").unwrap_or(&lowered);
    let stripped = stripped.strip_prefix("\\??\\").unwrap_or(stripped);
    stripped.trim_end_matches('\\').to_string()
}

#[cfg(target_os = "windows")]
fn is_windows_installer_cache_package(path: &Path) -> bool {
    windows_installer_root().is_some_and(|root| is_package_in_installer_root(path, &root))
}

/// System paths that must never be scanned or deleted.
pub fn is_protected_system_path(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        is_protected_windows_path(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        is_protected_unix_path(path)
    }
}

/// First real component of a path, lower-cased. Used instead of string
/// prefixes so `/Library` is protected but `/LibraryFoo` is not.
#[cfg(not(target_os = "windows"))]
fn unix_top_component(path: &Path) -> Option<String> {
    use std::path::Component;
    path.components()
        .filter_map(|component| match component {
            Component::RootDir | Component::CurDir | Component::ParentDir => None,
            other => Some(other.as_os_str().to_string_lossy().to_lowercase()),
        })
        .next()
}

#[cfg(target_os = "macos")]
fn is_protected_unix_path(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    // macOS temp lives under /var/folders — do not treat as system
    if s.contains("/var/folders/") {
        return false;
    }
    const BLOCKED: &[&str] = &[
        "system",
        "library",
        "usr",
        "bin",
        "sbin",
        "etc",
        "private",
        "dev",
        "proc",
        "sys",
        "boot",
        "cores",
        "applications",
        "home",
        "root",
        "network",
    ];
    unix_top_component(path).is_some_and(|top| BLOCKED.contains(&top.as_str()))
}

/// Linux system paths. Unlike macOS, user homes live under `/home`, so the
/// `home` component must stay scannable. `/opt`, `/media` and `/mnt` are
/// deliberately left out: they commonly hold user-installed software and
/// external volumes, not the OS install itself.
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn is_protected_unix_path(path: &Path) -> bool {
    const BLOCKED: &[&str] = &[
        "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "proc", "root", "run", "sbin",
        "snap", "sys", "usr", "var",
    ];
    unix_top_component(path).is_some_and(|top| BLOCKED.contains(&top.as_str()))
}

/// Execution-time gate for destructive operations.
///
/// Deliberately narrower than [`is_protected_system_path`], which also drives
/// walk pruning: user-removable application bundles under `/Applications` are
/// handled by the apps view and must stay deletable, while everything that is
/// part of the OS install itself is refused even if a stale scan item points
/// at it. The cleanup executor calls this immediately before touching disk.
pub fn is_destructive_system_path(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        is_protected_windows_path(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        is_destructive_unix_path(path)
    }
}

#[cfg(target_os = "macos")]
fn is_destructive_unix_path(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    if s.contains("/var/folders/") {
        return false;
    }
    const BLOCKED: &[&str] = &[
        "system", "usr", "bin", "sbin", "etc", "private", "dev", "proc", "sys", "boot", "cores",
        "home", "root", "network",
    ];
    unix_top_component(path).is_some_and(|top| BLOCKED.contains(&top.as_str()))
}

/// Linux counterpart of [`is_destructive_unix_path`]. `/home` must remain
/// deletable or every user project/cache would be refused at execution time.
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn is_destructive_unix_path(path: &Path) -> bool {
    // The shared temp root holds sockets, locks and system state; a stale rule
    // must never rename it. Its children stay deletable: the scanner lists
    // `/tmp` subdirectories individually (`temp_hotspots`), and tests build
    // fixtures under `/tmp`.
    if path == Path::new("/tmp") {
        return true;
    }
    const BLOCKED: &[&str] = &[
        "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "proc", "root", "run", "sbin",
        "snap", "sys", "usr", "var",
    ];
    unix_top_component(path).is_some_and(|top| BLOCKED.contains(&top.as_str()))
}

#[cfg(target_os = "windows")]
fn is_protected_windows_path(path: &Path) -> bool {
    if is_windows_user_temp(path) {
        return false;
    }

    // The Windows Installer cache is a normal, user-reviewable cache for its
    // root-level package files. `{GUID}` subfolders are live component files
    // and stay protected.
    if is_windows_installer_cache_package(path) {
        return false;
    }

    // Only `Normal` components carry a path name. Keeping `Prefix` (`C:`) and
    // `RootDir` (`\`) in the list made `components()[1]` the root separator,
    // so `C:\Windows\System32` never matched and nothing was protected.
    let parts = windows_path_parts(path);

    if parts
        .iter()
        .any(|part| part == "$recycle.bin" || part == "system volume information")
    {
        return true;
    }

    // Block OS install roots on any drive: X:\Windows, X:\Program Files.
    // `ProgramData` is deliberately absent: `windows_apps` and
    // `orphans_windows` enumerate `%PROGRAMDATA%\<vendor>` as app residue, so
    // protecting it would filter those items out of the Clean page.
    parts.first().is_some_and(|first| {
        matches!(
            first.as_str(),
            "windows" | "program files" | "program files (x86)"
        )
    })
}

/// Lower-cased `Normal` components of a Windows path. Drive prefixes (`C:`,
/// `\\?\C:`) and root separators are not path names and are dropped.
#[cfg(target_os = "windows")]
fn windows_path_parts(path: &Path) -> Vec<String> {
    use std::path::Component;
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect()
}

#[cfg(target_os = "windows")]
fn is_windows_user_temp(path: &Path) -> bool {
    let Some(temp) = env_temp_dir() else {
        return false;
    };
    let Some(local) = env::var("LOCALAPPDATA")
        .ok()
        .map(PathBuf::from)
        .map(|p| p.join("Temp"))
    else {
        return path.starts_with(&temp);
    };

    path.starts_with(&temp) || path.starts_with(&local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_scan_paths_include_common_windows_dev_dirs() {
        let paths = default_scan_paths();
        let joined = paths
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<_>>();

        #[cfg(target_os = "windows")]
        {
            assert!(
                joined
                    .iter()
                    .any(|p| p.ends_with("source\\repos") || p.ends_with("source/repos"))
            );
            assert!(joined.iter().any(|p| p.contains("GitHub")));
        }

        #[cfg(not(target_os = "windows"))]
        {
            assert!(
                joined
                    .iter()
                    .any(|p| p.ends_with("Developer") || p.ends_with("developer"))
            );
        }
    }

    #[test]
    fn resolve_global_path_supports_env_prefix() {
        let resolved = resolve_global_path("$LOCALAPPDATA/npm-cache/_cacache");
        if let Ok(local) = env::var("LOCALAPPDATA") {
            assert_eq!(
                resolved,
                Some(PathBuf::from(local).join("npm-cache/_cacache"))
            );
        }
    }

    #[test]
    fn windows_temp_is_not_protected() {
        if let Some(temp) = env_temp_dir() {
            assert!(!is_protected_system_path(&temp));
        }
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn windows_protection_uses_named_components() {
        assert!(is_protected_system_path(Path::new(r"C:\Windows\System32")));
        assert!(is_protected_system_path(Path::new(
            r"C:\Program Files\Acme"
        )));
        assert!(is_protected_system_path(Path::new(
            r"D:\Program Files (x86)\Acme"
        )));
        assert!(is_protected_system_path(Path::new(
            r"C:\$Recycle.Bin\S-1-5-21"
        )));
        assert!(is_protected_system_path(Path::new(
            r"C:\System Volume Information"
        )));
        // Shared app data, deliberately scannable: the apps view and orphan
        // scan enumerate `%PROGRAMDATA%\<vendor>` residue for cleanup.
        assert!(!is_protected_system_path(Path::new(r"C:\ProgramData\Acme")));
        assert!(!is_protected_system_path(Path::new(r"C:\Users\me\project")));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn unix_protection_uses_component_boundaries() {
        assert!(is_protected_system_path(Path::new("/Library/Caches")));
        assert!(is_protected_system_path(Path::new("/private/var/db")));
        assert!(!is_protected_system_path(Path::new("/libraryfoo/cache")));
        assert!(!is_protected_system_path(Path::new(
            "/Users/me/Library/Caches"
        )));
        assert!(!is_protected_system_path(Path::new(
            "/var/folders/xy/T/cache"
        )));
    }

    #[test]
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    fn linux_protection_keeps_home_scannable() {
        assert!(is_protected_system_path(Path::new("/usr/bin")));
        assert!(is_protected_system_path(Path::new("/etc/passwd")));
        assert!(is_protected_system_path(Path::new("/var/lib/docker")));
        // `/home` is the normal user home on Linux and must stay scannable.
        assert!(!is_protected_system_path(Path::new(
            "/home/me/project/target"
        )));
        assert!(!is_protected_system_path(Path::new("/tmp/build")));
        assert!(!is_protected_system_path(Path::new("/opt/acme/cache")));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn destructive_gate_blocks_os_paths_but_allows_app_bundles() {
        assert!(is_destructive_system_path(Path::new("/usr/bin")));
        assert!(is_destructive_system_path(Path::new("/etc/passwd")));
        assert!(is_destructive_system_path(Path::new("/System/Library")));
        // The apps view legitimately removes user-installed bundles.
        assert!(!is_destructive_system_path(Path::new(
            "/Applications/Foo.app"
        )));
        assert!(!is_destructive_system_path(Path::new(
            "/var/folders/xy/T/com.example/cache"
        )));
    }

    #[test]
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    fn linux_destructive_gate_keeps_home_and_tmp_deletable() {
        assert!(is_destructive_system_path(Path::new("/usr/bin")));
        assert!(is_destructive_system_path(Path::new("/etc/passwd")));
        assert!(is_destructive_system_path(Path::new("/var/log/syslog")));
        assert!(!is_destructive_system_path(Path::new(
            "/home/me/project/target"
        )));
        // The shared root is refused; its children remain deletable.
        assert!(is_destructive_system_path(Path::new("/tmp")));
        assert!(!is_destructive_system_path(Path::new("/tmp/build")));
        assert!(!is_destructive_system_path(Path::new("/opt/acme/cache")));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn installer_cache_matches_only_root_package_files() {
        let root = Path::new(r"C:\Windows\Installer");
        assert!(is_package_in_installer_root(
            Path::new(r"C:\Windows\Installer\1a2b3c.msi"),
            root
        ));
        assert!(is_package_in_installer_root(
            Path::new(r"C:\Windows\Installer\1a2b3c.MSP"),
            root
        ));
        // The `{GUID}` subfolders hold live cached component files.
        assert!(!is_package_in_installer_root(
            Path::new(r"C:\Windows\Installer\{90160000-000F-0000-1000-0000000FF1CE}\x.msi"),
            root
        ));
        assert!(!is_package_in_installer_root(
            Path::new(r"C:\Windows\Installer\readme.txt"),
            root
        ));
        assert!(!is_package_in_installer_root(
            Path::new(r"C:\Windows\System32\foo.msi"),
            root
        ));
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn installer_cache_root_packages_are_not_destructive() {
        let Some(root) = windows_installer_root() else {
            return;
        };
        let package = root.join("deadbeef.msi");
        assert!(!is_destructive_system_path(&package));
        // Component folders and non-package files keep the OS protection.
        assert!(is_destructive_system_path(
            &root
                .join("{90160000-000F-0000-1000-0000000FF1CE}")
                .join("x.msi")
        ));
        assert!(is_destructive_system_path(&root.join("readme.txt")));
    }
}

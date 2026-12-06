use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupImpact {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StartupKind {
    LoginItem,
    LaunchAgent,
    LaunchDaemon,
    ScheduledTask,
    RegistryRun,
    StartupFolder,
    Service,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub impact: StartupImpact,
    pub kind: StartupKind,
    pub path: Option<PathBuf>,
    pub description: String,
}

/// 按名称/命令行启发式估计启动项的开机影响度
///
/// Linux 没有启动项后端，本函数只在 macOS/Windows 的枚举器里使用。
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn guess_impact(name: &str) -> StartupImpact {
    let lower = name.to_lowercase();
    if lower.contains("docker")
        || lower.contains("spotify")
        || lower.contains("steam")
        || lower.contains("dropbox")
        || lower.contains("onedrive")
    {
        StartupImpact::High
    } else if lower.contains("update") || lower.contains("helper") {
        StartupImpact::Medium
    } else {
        StartupImpact::Low
    }
}

pub fn list_startup_items() -> Vec<StartupItem> {
    #[cfg(target_os = "macos")]
    {
        return macos::list_startup_items();
    }
    #[cfg(target_os = "windows")]
    {
        windows::list_startup_items()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub fn set_startup_enabled(id: &str, enabled: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        return macos::set_startup_enabled(id, enabled);
    }
    #[cfg(target_os = "windows")]
    {
        windows::set_startup_enabled(id, enabled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (id, enabled);
        anyhow::bail!("unsupported platform")
    }
}

/// 应用自身开机自启的注册标识：Windows 为 HKCU Run 值名，macOS 为 LaunchAgent Label。
pub const SELF_STARTUP_NAME: &str = "CLV3000Plus";

/// 注册/注销应用自身的开机自启（登录后以 `--minimized` 启动并常驻托盘）。
///
/// 与 [`set_startup_enabled`] 不同：那只能启停**已存在**的启动项（翻
/// StartupApproved 批准标志），本 API 负责创建/删除应用自己的注册条目。
pub fn set_self_startup(enabled: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        return macos::set_self_startup(enabled);
    }
    #[cfg(target_os = "windows")]
    {
        windows::set_self_startup(enabled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = enabled;
        anyhow::bail!("unsupported platform")
    }
}

/// 应用自身的开机自启当前是否已注册。以系统真实状态为准（设置页回显用），
/// 不落在 settings.json 里，避免与任务管理器等外部改动产生漂移。
pub fn self_startup_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        return macos::self_startup_enabled();
    }
    #[cfg(target_os = "windows")]
    {
        windows::self_startup_enabled()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::fs;
    use std::path::Path;

    pub fn list_startup_items() -> Vec<StartupItem> {
        let mut items = Vec::new();
        scan_launch_agents(&mut items, true);
        scan_launch_agents(&mut items, false);
        scan_login_items(&mut items);
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }

    fn scan_launch_agents(items: &mut Vec<StartupItem>, user: bool) {
        let dirs = if user {
            directories::UserDirs::new()
                .map(|u| vec![u.home_dir().join("Library/LaunchAgents")])
                .unwrap_or_default()
        } else {
            vec![PathBuf::from("/Library/LaunchAgents")]
        };

        for dir in dirs {
            if !dir.exists() {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();

                let (plist_path, enabled) = if file_name.ends_with(".plist.disabled") {
                    let stem = file_name.trim_end_matches(".disabled");
                    let original = path.parent().unwrap().join(stem);
                    (original, false)
                } else if path.extension().and_then(|e| e.to_str()) == Some("plist") {
                    (path.clone(), true)
                } else {
                    continue;
                };

                let name = plist_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unknown".into());
                let display = plist_path.display().to_string();
                items.push(StartupItem {
                    id: format!("launchagent:{}", plist_path.display()),
                    name: name.clone(),
                    enabled,
                    impact: guess_impact(&name),
                    kind: if user {
                        StartupKind::LaunchAgent
                    } else {
                        StartupKind::LaunchDaemon
                    },
                    path: Some(plist_path),
                    description: format!("LaunchAgent: {display}"),
                });
            }
        }
    }

    fn scan_login_items(items: &mut Vec<StartupItem>) {
        // Parse `osascript -e 'tell application "System Events" to get the name of every login item'`
        let output = std::process::Command::new("osascript")
            .arg("-e")
            .arg("tell application \"System Events\" to get the name of every login item")
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for name in text.split(',').map(|s| s.trim()) {
                    if name.is_empty() {
                        continue;
                    }
                    items.push(StartupItem {
                        id: format!("loginitem:{name}"),
                        name: name.to_string(),
                        enabled: true,
                        impact: guess_impact(name),
                        kind: StartupKind::LoginItem,
                        path: None,
                        description: "macOS 登录时自动启动".into(),
                    });
                }
            }
        }
    }

    pub fn set_startup_enabled(id: &str, enabled: bool) -> anyhow::Result<()> {
        if let Some(path) = id.strip_prefix("launchagent:") {
            let path = PathBuf::from(path);
            return set_launchagent_enabled(&path, enabled);
        }

        if let Some(name) = id.strip_prefix("loginitem:") {
            return set_login_item_enabled(name, enabled);
        }

        anyhow::bail!("unknown startup item id")
    }

    fn disabled_agent_path(path: &Path) -> PathBuf {
        PathBuf::from(format!("{}.disabled", path.display()))
    }

    fn gui_domain() -> String {
        format!("gui/{}", unsafe { libc::getuid() })
    }

    fn plist_label(path: &Path) -> anyhow::Result<String> {
        let bytes = fs::read(path)?;
        let value: plist::Value = plist::from_bytes(&bytes)?;
        match value {
            plist::Value::Dictionary(dict) => dict
                .get("Label")
                .and_then(|v| v.as_string())
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow::anyhow!("plist 缺少 Label 字段：{}", path.display())),
            _ => anyhow::bail!("无效的 plist：{}", path.display()),
        }
    }

    fn launchctl(args: &[&str]) -> anyhow::Result<std::process::Output> {
        std::process::Command::new("/bin/launchctl")
            .args(args)
            .output()
            .map_err(|e| anyhow::anyhow!("无法执行 launchctl：{e}"))
    }

    fn launchctl_stderr_ok(output: &std::process::Output) -> bool {
        if output.status.success() {
            return true;
        }
        let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
        stderr.contains("already loaded")
            || stderr.contains("already bootstrapped")
            || stderr.contains("no such process")
            || stderr.contains("could not find service")
            || stderr.contains("not found")
    }

    fn set_launchagent_enabled(path: &Path, enabled: bool) -> anyhow::Result<()> {
        let disabled = disabled_agent_path(path);
        let domain = gui_domain();

        if enabled {
            if disabled.exists() {
                fs::rename(&disabled, path)?;
            }
            if !path.exists() {
                anyhow::bail!("找不到 LaunchAgent 配置文件：{}", path.display());
            }

            let label = plist_label(path)?;
            let service = format!("{domain}/{label}");
            let enable = launchctl(&["enable", &service])?;
            if !enable.status.success() {
                let stderr = String::from_utf8_lossy(&enable.stderr);
                anyhow::bail!("无法启用 LaunchAgent：{stderr}");
            }
            // 仅恢复“登录时启动”配置，不 bootstrap —— bootstrap 会立刻加载并运行该 Agent。
            return Ok(());
        }

        if path.exists() {
            if let Ok(label) = plist_label(path) {
                let service = format!("{domain}/{label}");
                let _ = launchctl(&["disable", &service]);
            }
            let bootout = launchctl(&["bootout", &domain, &path.to_string_lossy()]);
            if let Ok(out) = bootout {
                if !launchctl_stderr_ok(&out) {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    tracing::warn!("launchctl bootout: {stderr}");
                }
            }
            fs::rename(path, &disabled)?;
            return Ok(());
        }

        if disabled.exists() {
            return Ok(());
        }

        anyhow::bail!("找不到 LaunchAgent 配置文件：{}", path.display())
    }

    fn set_login_item_enabled(name: &str, enabled: bool) -> anyhow::Result<()> {
        if enabled {
            // macOS 没有写回登录项列表的公开 API：删除后应用无法自行重新
            // 添加。给出可操作步骤，而不是一句模糊的「请重新添加」。
            anyhow::bail!(
                "无法在此处重新启用登录项「{name}」：macOS 不允许应用写回登录项列表。\
                 请打开「系统设置 → 通用 → 登录项与扩展」，在「登录时打开」点击「+」\
                 重新添加该应用；也可以把应用图标从访达拖入该列表。"
            );
        }

        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        let script =
            format!("tell application \"System Events\" to delete login item \"{escaped}\"");
        let output = std::process::Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(&script)
            .output()?;
        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "无法禁用登录项「{name}」：{stderr}。请在系统设置 → 隐私与安全性 → 自动化 中授权本应用控制「System Events」，或在系统设置 → 通用 → 登录项中手动管理"
        )
    }

    /// 应用自身 LaunchAgent 的 Label（`~/Library/LaunchAgents/<label>.plist`）。
    pub const SELF_AGENT_LABEL: &str = "com.clv3000.plus";

    fn self_agent_path() -> Option<PathBuf> {
        directories::UserDirs::new().map(|u| {
            u.home_dir()
                .join(format!("Library/LaunchAgents/{SELF_AGENT_LABEL}.plist"))
        })
    }

    pub fn self_startup_enabled() -> bool {
        self_agent_path().map(|p| p.exists()).unwrap_or(false)
    }

    /// 自启 plist 内容。每次注册都重写：安装路径可能因更新而变化。
    fn self_plist_content(exe: &Path) -> String {
        let exe = exe.display().to_string();
        let exe = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
             \t<key>Label</key>\n\
             \t<string>{SELF_AGENT_LABEL}</string>\n\
             \t<key>ProgramArguments</key>\n\
             \t<array>\n\
             \t\t<string>{exe}</string>\n\
             \t\t<string>--minimized</string>\n\
             \t</array>\n\
             \t<key>RunAtLoad</key>\n\
             \t<true/>\n\
             </dict>\n\
             </plist>\n"
        )
    }

    pub fn set_self_startup(enabled: bool) -> anyhow::Result<()> {
        let Some(path) = self_agent_path() else {
            anyhow::bail!("无法定位用户 LaunchAgents 目录");
        };
        let disabled = disabled_agent_path(&path);
        let domain = gui_domain();
        let service = format!("{domain}/{SELF_AGENT_LABEL}");

        if enabled {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            if disabled.exists() {
                fs::rename(&disabled, &path)?;
            }
            let exe = std::env::current_exe()?;
            fs::write(&path, self_plist_content(&exe))?;
            let enable = launchctl(&["enable", &service])?;
            if !enable.status.success() {
                let stderr = String::from_utf8_lossy(&enable.stderr);
                anyhow::bail!("无法启用开机自启：{stderr}");
            }
            return Ok(());
        }

        if path.exists() {
            let _ = launchctl(&["disable", &service]);
            let bootout = launchctl(&["bootout", &domain, &path.to_string_lossy()]);
            if let Ok(out) = bootout {
                if !launchctl_stderr_ok(&out) {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    tracing::warn!("launchctl bootout: {stderr}");
                }
            }
            fs::rename(&path, &disabled)?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// plist 必须带稳定 Label 与 `--minimized`（启动到托盘），且路径中的
        /// XML 特殊字符必须转义，否则登录时 launchd 会静默加载失败。
        #[test]
        fn self_plist_content_is_valid_and_minimized() {
            let content = self_plist_content(Path::new("/opt/A&B/tool"));
            assert!(content.contains("<string>com.clv3000.plus</string>"));
            assert!(content.contains("<string>--minimized</string>"));
            assert!(content.contains("/opt/A&amp;B/tool"), "路径须做 XML 转义");
            assert!(!content.contains("/opt/A&B/tool"), "未转义的 & 不应出现");

            let content = self_plist_content(Path::new("/Applications/normal.app/clv"));
            assert!(content.contains("<string>/Applications/normal.app/clv</string>"));
        }

        #[test]
        fn self_agent_path_points_at_user_launch_agents() {
            let path = self_agent_path().expect("UserDirs 应可用");
            assert!(path.ends_with("Library/LaunchAgents/com.clv3000.plus.plist"));
            assert_eq!(
                path.file_name().and_then(|n| n.to_str()),
                Some("com.clv3000.plus.plist")
            );
        }

        /// 真实文件往返：注册 → plist 落盘 → 注销 → 沿用 .disabled 约定。
        /// launchctl enable/disable 对未加载服务是幂等的标志位操作，不会拉起进程。
        #[test]
        fn self_startup_file_roundtrip() {
            let path = self_agent_path().expect("UserDirs 应可用");
            let disabled = disabled_agent_path(&path);
            // 保存现场：测试机可能已有本应用的自启配置（含禁用态）
            let original = fs::read_to_string(&path)
                .ok()
                .or_else(|| fs::read_to_string(&disabled).ok());

            set_self_startup(true).expect("注册自启");
            assert!(self_startup_enabled(), "注册后 plist 应存在");
            let content = fs::read_to_string(&path).unwrap();
            assert!(content.contains(SELF_AGENT_LABEL), "须带稳定 Label");
            assert!(
                content.contains("--minimized"),
                "须以 --minimized 启动到托盘"
            );

            set_self_startup(false).expect("注销自启");
            assert!(!self_startup_enabled(), "注销后原路径不应存在");
            assert!(
                disabled.exists(),
                "注销应沿用 .plist.disabled 约定（启动项视图可枚举）"
            );

            // 清理现场：移除测试产物，恢复原有配置
            let _ = fs::remove_file(&disabled);
            if let Some(content) = original {
                fs::write(&path, content).unwrap();
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};
    use winreg::enums::*;
    use winreg::types::FromRegValue;
    use winreg::{HKEY, RegKey, RegValue};

    /// 任务管理器禁用/启用启动项所使用的“启动批准”注册表分支。
    /// 写入 HKCU 即对当前用户生效，无需管理员权限。
    const APPROVED_BASE: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";

    struct RegRunSource {
        /// id 中的来源标记，用于写回时定位批准子键
        token: &'static str,
        hive: HKEY,
        path: &'static str,
        /// 对应的 StartupApproved 子键名
        approved: &'static str,
        label: &'static str,
    }

    const RUN_SOURCES: &[RegRunSource] = &[
        RegRunSource {
            token: "hkcu-run",
            hive: HKEY_CURRENT_USER,
            path: "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            approved: "Run",
            label: "HKCU Run（当前用户）",
        },
        RegRunSource {
            token: "hkcu-runonce",
            hive: HKEY_CURRENT_USER,
            path: "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            approved: "Run",
            label: "HKCU RunOnce（当前用户，一次性）",
        },
        RegRunSource {
            token: "hklm-run",
            hive: HKEY_LOCAL_MACHINE,
            path: "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            approved: "Run",
            label: "HKLM Run（所有用户）",
        },
        RegRunSource {
            token: "hklm-runonce",
            hive: HKEY_LOCAL_MACHINE,
            path: "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            approved: "Run",
            label: "HKLM RunOnce（所有用户，一次性）",
        },
        RegRunSource {
            token: "hklm-run32",
            hive: HKEY_LOCAL_MACHINE,
            path: "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
            approved: "Run32",
            label: "HKLM Run 32 位（所有用户）",
        },
    ];

    pub fn list_startup_items() -> Vec<StartupItem> {
        let mut items = Vec::new();
        for source in RUN_SOURCES {
            scan_registry_run(&mut items, source);
        }
        scan_startup_folder(&mut items, user_startup_folder(), "启动文件夹（当前用户）");
        if let Some(common) = common_startup_folder() {
            scan_startup_folder(&mut items, common, "启动文件夹（所有用户）");
        }
        items.sort_by_key(|a| a.name.to_lowercase());
        items
    }

    fn scan_registry_run(items: &mut Vec<StartupItem>, source: &RegRunSource) {
        let Ok(key) = RegKey::predef(source.hive).open_subkey_with_flags(source.path, KEY_READ)
        else {
            return;
        };
        for entry in key.enum_values().flatten() {
            let (name, value) = entry;
            let command = reg_value_to_string(&value);
            items.push(StartupItem {
                id: format!("reg:{}:{name}", source.token),
                name: name.clone(),
                enabled: !approval_disabled(source.approved, &name),
                impact: guess_impact(&format!("{name} {command}")),
                kind: StartupKind::RegistryRun,
                path: None,
                description: format!("{}：{command}", source.label),
            });
        }
    }

    fn scan_startup_folder(items: &mut Vec<StartupItem>, folder: PathBuf, label: &str) {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            return;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            let lower = file_name.to_lowercase();
            if lower == "desktop.ini" || lower == "thumbs.db" {
                continue;
            }
            let path = entry.path();
            let display_path = path.display().to_string();
            items.push(StartupItem {
                id: format!("startupfolder:{display_path}"),
                name: file_name.clone(),
                // 任务管理器以“文件名（含扩展名）”记录启动文件夹项的批准状态
                enabled: !approval_disabled("StartupFolder", &file_name),
                impact: guess_impact(&file_name),
                kind: StartupKind::StartupFolder,
                path: Some(path),
                description: format!("{label}：{display_path}"),
            });
        }
    }

    fn user_startup_folder() -> PathBuf {
        directories::UserDirs::new()
            .map(|u| {
                u.home_dir()
                    .join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup")
            })
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn common_startup_folder() -> Option<PathBuf> {
        std::env::var_os("ProgramData")
            .map(|dir| PathBuf::from(dir).join("Microsoft/Windows/Start Menu/Programs/Startup"))
    }

    pub fn set_startup_enabled(id: &str, enabled: bool) -> anyhow::Result<()> {
        if let Some(rest) = id.strip_prefix("reg:") {
            let (token, name) = rest
                .split_once(':')
                .ok_or_else(|| anyhow::anyhow!("无效的注册表启动项标识"))?;
            let Some(source) = RUN_SOURCES.iter().find(|s| s.token == token) else {
                anyhow::bail!("未知的注册表启动项来源 {token}");
            };
            return set_approval(source.approved, name, enabled);
        }

        if let Some(path) = id.strip_prefix("startupfolder:") {
            let file_name = Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .ok_or_else(|| anyhow::anyhow!("无效的启动文件夹路径"))?;
            return set_approval("StartupFolder", &file_name, enabled);
        }

        anyhow::bail!("不支持的启动项标识")
    }

    /// 读取启动批准状态：首字节低位置 1（0x01/0x03）为禁用，0x02/0x06 为启用。
    /// 优先取当前用户（HKCU）的覆盖值，其次回退机器级（HKLM）默认状态。
    fn approval_disabled(subkey: &str, name: &str) -> bool {
        read_approval_flag(HKEY_CURRENT_USER, subkey, name)
            .or_else(|| read_approval_flag(HKEY_LOCAL_MACHINE, subkey, name))
            .unwrap_or(false)
    }

    fn read_approval_flag(hive: HKEY, subkey: &str, name: &str) -> Option<bool> {
        let path = format!("{APPROVED_BASE}\\{subkey}");
        let key = RegKey::predef(hive)
            .open_subkey_with_flags(&path, KEY_READ)
            .ok()?;
        let value = key.get_raw_value(name).ok()?;
        Some(!value.bytes.is_empty() && (value.bytes[0] & 1) == 1)
    }

    fn now_millis() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    }

    /// HKCU StartupApproved 原值的备份目录（应用自管数据目录）。
    fn approval_backup_dir() -> anyhow::Result<PathBuf> {
        let dir = directories::ProjectDirs::from("com", "clv3000", "plus")
            .map(|d| d.data_dir().join("startup_approval_backups"))
            .ok_or_else(|| anyhow::anyhow!("无法定位应用数据目录"))?;
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn sanitize_for_filename(s: &str) -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    /// 备份文件名带时间戳与键路径，便于人工核对；读取时按时间戳取最新一份。
    fn approval_backup_suffix(subkey: &str, name: &str) -> String {
        format!(
            "-{}-{}.txt",
            sanitize_for_filename(subkey),
            sanitize_for_filename(name)
        )
    }

    fn approval_backup_file_name(subkey: &str, name: &str) -> String {
        format!("{}{}", now_millis(), approval_backup_suffix(subkey, name))
    }

    fn bytes_to_hex(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            out.push_str(&format!("{b:02x}"));
        }
        out
    }

    fn hex_to_bytes(s: &str) -> Option<Vec<u8>> {
        if !s.len().is_multiple_of(2) {
            return None;
        }
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
            .collect()
    }

    /// 备份 HKCU 原值。`original = None` 表示原本不存在该批准值——恢复时
    /// 必须删除该值（而不是写 0x02），才算精确回滚到初始状态。
    fn write_approval_backup(
        subkey: &str,
        name: &str,
        original: Option<&[u8]>,
    ) -> anyhow::Result<()> {
        let path = approval_backup_dir()?.join(approval_backup_file_name(subkey, name));
        let payload = original
            .map(bytes_to_hex)
            .unwrap_or_else(|| "-".to_string());
        let stamp = now_millis();
        let content = format!(
            "# clv3000-plus StartupApproved backup v1\n\
             # subkey: {subkey}\n\
             # name: {name}\n\
             # saved_at_unix_millis: {stamp}\n\
             {payload}\n"
        );
        std::fs::write(path, content)?;
        Ok(())
    }

    /// `Some(Some(bytes))` = 有备份且原值存在；`Some(None)` = 有备份但原值
    /// 原本不存在；`None` = 找不到备份（回退到任务管理器默认行为）。
    fn read_approval_backup(subkey: &str, name: &str) -> Option<Option<Vec<u8>>> {
        let dir = approval_backup_dir().ok()?;
        let suffix = approval_backup_suffix(subkey, name);
        let latest = std::fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(&suffix))
            })
            .max_by_key(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.split('-').next())
                    .and_then(|s| s.parse::<u128>().ok())
                    .unwrap_or(0)
            })?;
        let content = std::fs::read_to_string(&latest).ok()?;
        let payload = content
            .lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty() && !line.starts_with('#'))?;
        if payload == "-" {
            return Some(None);
        }
        hex_to_bytes(payload).map(Some)
    }

    fn remove_approval_backup(subkey: &str, name: &str) {
        let Ok(dir) = approval_backup_dir() else {
            return;
        };
        let suffix = approval_backup_suffix(subkey, name);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(&suffix))
                {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }

    fn write_approval_flag(path: &str, name: &str, flag: u8) -> anyhow::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(path, KEY_SET_VALUE)
            .map_err(|e| anyhow::anyhow!("无法写入启动批准键 {path}：{e}"))?;
        let mut bytes = vec![flag, 0, 0, 0];
        bytes.extend_from_slice(&filetime_now_bytes());
        key.set_raw_value(
            name,
            &RegValue {
                bytes: bytes.into(),
                vtype: RegType::REG_BINARY,
            },
        )
        .map_err(|e| anyhow::anyhow!("无法更新启动项状态：{e}"))?;
        Ok(())
    }

    /// 写入启动批准状态（写入 HKCU，当前用户生效）。
    /// 禁用前先把 HKCU 原二进制值（含「原值不存在」的情形）备份到应用数据
    /// 目录；重新启用时优先读回原值精确回滚，找不到备份才回退到任务管理器
    /// 默认的 0x02 + FILETIME。这样禁用后不会丢失用户原有的批准位/时间戳。
    fn set_approval(subkey: &str, name: &str, enabled: bool) -> anyhow::Result<()> {
        let path = format!("{APPROVED_BASE}\\{subkey}");

        if enabled {
            if let Some(original) = read_approval_backup(subkey, name) {
                let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                    .create_subkey_with_flags(&path, KEY_SET_VALUE)
                    .map_err(|e| anyhow::anyhow!("无法写入启动批准键 {path}：{e}"))?;
                match original {
                    Some(bytes) => key
                        .set_raw_value(
                            name,
                            &RegValue {
                                bytes: bytes.into(),
                                vtype: RegType::REG_BINARY,
                            },
                        )
                        .map_err(|e| anyhow::anyhow!("无法恢复启动项状态：{e}"))?,
                    None => {
                        // 原本没有该批准值：删掉才能精确回到初始状态。
                        let _ = key.delete_value(name);
                    }
                }
                remove_approval_backup(subkey, name);
                return Ok(());
            }
            // 无备份：保留原有行为（0x02 + FILETIME）。
            return write_approval_flag(&path, name, 0x02);
        }

        // 禁用：先备份 HKCU 原值，再写禁用标志。备份失败即阻断，避免产生
        // 无法精确回滚的禁用状态。
        let original = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(&path, KEY_READ)
            .ok()
            .and_then(|key| key.get_raw_value(name).ok())
            .map(|v| v.bytes);
        write_approval_backup(subkey, name, original.as_deref())
            .map_err(|e| anyhow::anyhow!("无法备份启动批准原值：{e}"))?;
        write_approval_flag(&path, name, 0x03)
    }

    fn reg_value_to_string(value: &RegValue) -> String {
        if matches!(value.vtype, RegType::REG_SZ | RegType::REG_EXPAND_SZ) {
            String::from_reg_value(value).unwrap_or_default()
        } else {
            format!("（{:?} 值数据）", value.vtype)
        }
    }

    /// 应用自注册使用的 HKCU Run 子键（与 RUN_SOURCES 中 hkcu-run 同一位置，
    /// 这样注册后 `list_startup_items` 能直接枚举到它）。
    const SELF_RUN_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

    pub fn self_startup_enabled() -> bool {
        let Ok(run) =
            RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(SELF_RUN_PATH, KEY_READ)
        else {
            return false;
        };
        run.get_value::<String, _>(super::SELF_STARTUP_NAME).is_ok()
    }

    pub fn set_self_startup(enabled: bool) -> anyhow::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        // create_subkey：键不存在时创建（全新 profile / 清理过的注册表），已存在则打开。
        let (run, _) = hkcu
            .create_subkey(SELF_RUN_PATH)
            .map_err(|e| anyhow::anyhow!("打开 HKCU Run 注册表键失败：{e}"))?;
        if enabled {
            let exe = std::env::current_exe()?;
            // 路径含空格时必须加引号，否则 explorer 会把它按空格切开解析。
            let command = format!("\"{}\" --minimized", exe.display());
            run.set_value(super::SELF_STARTUP_NAME, &command)
                .map_err(|e| anyhow::anyhow!("写入开机自启注册表值失败：{e}"))?;
        } else if run.get_value::<String, _>(super::SELF_STARTUP_NAME).is_ok() {
            run.delete_value(super::SELF_STARTUP_NAME)
                .map_err(|e| anyhow::anyhow!("删除开机自启注册表值失败：{e}"))?;
        }
        Ok(())
    }

    /// 当前时间对应的 FILETIME（1601-01-01 起的 100ns 计数），小端字节序
    fn filetime_now_bytes() -> [u8; 8] {
        const UNIX_TO_FILETIME_SECS: u64 = 11_644_473_600;
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        secs.saturating_add(UNIX_TO_FILETIME_SECS)
            .saturating_mul(10_000_000)
            .to_le_bytes()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn list_startup_items_smoke() {
            let items = list_startup_items();
            let mut ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
            let total = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), total, "启动项 id 不应重复");
        }

        #[test]
        fn approval_roundtrip() {
            const NAME: &str = "clv3000-plus-selftest";
            set_approval("Run", NAME, false).expect("写入禁用状态");
            assert!(approval_disabled("Run", NAME), "禁用状态应可读回");
            set_approval("Run", NAME, true).expect("写入启用状态");
            assert!(!approval_disabled("Run", NAME), "启用状态应可读回");
            // 清理测试残留
            if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(format!("{APPROVED_BASE}\\Run"), KEY_SET_VALUE)
            {
                let _ = key.delete_value(NAME);
            }
        }

        #[test]
        fn self_startup_registry_roundtrip() {
            // 保留现场：测试机可能已开启本应用自启（如开发者日常机器）
            let original = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(SELF_RUN_PATH, KEY_READ)
                .ok()
                .and_then(|run| run.get_value::<String, _>(super::SELF_STARTUP_NAME).ok());

            set_self_startup(true).expect("注册自启");
            assert!(self_startup_enabled(), "注册后应能读回");
            // 命令行必须带引号包裹的路径 + --minimized，否则含空格路径会被截断
            let run = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(SELF_RUN_PATH, KEY_READ)
                .unwrap();
            let cmd: String = run.get_value(super::SELF_STARTUP_NAME).unwrap();
            assert!(cmd.starts_with('"'), "路径须用引号包裹：{cmd}");
            assert!(
                cmd.ends_with("--minimized"),
                "须以 --minimized 启动到托盘：{cmd}"
            );

            set_self_startup(false).expect("注销自启");
            assert!(!self_startup_enabled(), "注销后不应残留");

            if let Some(cmd) = original {
                let run = RegKey::predef(HKEY_CURRENT_USER)
                    .open_subkey_with_flags(SELF_RUN_PATH, KEY_SET_VALUE)
                    .unwrap();
                run.set_value(super::SELF_STARTUP_NAME, &cmd).unwrap();
            }
        }
    }
}

use serde::{Deserialize, Serialize};
use sysinfo::{ProcessStatus, System};

#[cfg(target_os = "windows")]
use sysinfo::{Pid, ProcessesToUpdate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessSort {
    Memory,
    Cpu,
    Name,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ProcessCategory {
    System,
    User,
    Dev,
    Agent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub category: ProcessCategory,
}

/// Reusable process enumerator — avoids allocating a new `System` on every poll.
pub struct ProcessEnumerator {
    sys: System,
}

impl ProcessEnumerator {
    pub fn new() -> Self {
        let mut sys = System::new_all().expect("failed to initialize sysinfo");
        sys.refresh_all();
        Self { sys }
    }

    pub fn list(&mut self, sort: ProcessSort) -> Vec<ProcessInfo> {
        self.sys.refresh_all();
        collect_processes(&self.sys, sort)
    }
}

impl Default for ProcessEnumerator {
    fn default() -> Self {
        Self::new()
    }
}

fn is_listable_process(status: ProcessStatus) -> bool {
    !matches!(status, ProcessStatus::Zombie | ProcessStatus::Dead)
}

fn collect_processes(sys: &System, sort: ProcessSort) -> Vec<ProcessInfo> {
    let mut processes: Vec<ProcessInfo> = sys
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            if !is_listable_process(process.status()) {
                return None;
            }
            let name = process.name().to_string_lossy().to_string();
            Some(ProcessInfo {
                pid: pid.as_u32(),
                name: name.clone(),
                cpu_percent: process.cpu_usage(),
                memory_bytes: process.memory(),
                category: categorize_process(&name),
            })
        })
        .collect();

    match sort {
        ProcessSort::Memory => {
            processes.sort_by_key(|p| std::cmp::Reverse(p.memory_bytes));
        }
        ProcessSort::Cpu => processes.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        ProcessSort::Name => processes.sort_by(|a, b| a.name.cmp(&b.name)),
    }

    processes
}

pub fn kill_process(pid: u32) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        kill_process_windows(pid)
    }

    #[cfg(unix)]
    {
        return kill_process_unix(pid);
    }
}

/// Executable paths of all live processes. The app-uninstaller scanner uses
/// these to flag running applications (bundle-path prefix match).
pub fn running_executable_paths() -> Vec<std::path::PathBuf> {
    let Ok(sys) = System::new_all() else {
        return Vec::new();
    };
    sys.processes()
        .values()
        .filter(|p| is_listable_process(p.status()))
        .filter_map(|p| p.exe().map(std::path::PathBuf::from))
        .collect()
}

#[cfg(unix)]
fn kill_process_unix(pid: u32) -> anyhow::Result<()> {
    let pid_s = pid.to_string();

    if signal_process(&pid_s, "-TERM")? {
        std::thread::sleep(std::time::Duration::from_millis(400));
        if !process_exists(&pid_s) {
            return Ok(());
        }
    }

    if signal_process(&pid_s, "-9")? {
        return Ok(());
    }

    unsafe {
        let pid_i32 = pid as i32;
        let pgid = libc::getpgid(pid_i32);
        // 只有确认目标进程本身就是进程组 leader 时才允许组杀：
        // `kill(-pgid, SIGKILL)` 作用于整个进程组，若目标只是组内成员，
        // 会连带杀掉同一 shell / 会话里启动的无关进程（例如并行构建任务）。
        let is_group_leader = pgid > 0 && pgid == pid_i32;
        if is_group_leader {
            tracing::warn!(
                "进程 {pid} 是进程组 leader（pgid={pgid}），将对整个进程组发送 TERM/KILL"
            );
            let _ = libc::kill(-pgid, libc::SIGTERM);
            std::thread::sleep(std::time::Duration::from_millis(200));
            let _ = libc::kill(-pgid, libc::SIGKILL);
        }
        if libc::kill(pid_i32, libc::SIGKILL) == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        // 在错误信息里标注是否发生过组杀，便于排查误杀/权限问题。
        let group_note = if is_group_leader {
            "（已确认为进程组 leader，曾尝试整组终止）"
        } else {
            "（非进程组 leader，未做整组终止，避免误杀同组进程）"
        };
        anyhow::bail!("无法结束进程 {pid}{group_note}：{err}");
    }
}

#[cfg(unix)]
fn signal_process(pid_s: &str, signal: &str) -> anyhow::Result<bool> {
    match std::process::Command::new("/bin/kill")
        .args([signal, pid_s])
        .output()
    {
        Ok(out) if out.status.success() => Ok(true),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("No such process") {
                Ok(true)
            } else {
                Ok(false)
            }
        }
        Err(_) => Ok(false),
    }
}

#[cfg(unix)]
fn process_exists(pid_s: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid_s])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn kill_process_windows(pid: u32) -> anyhow::Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE, GetLastError};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, FALSE, pid);
        if handle.is_null() {
            anyhow::bail!(
                "无法打开进程 {pid}（错误码 {}），可能需要管理员权限",
                GetLastError()
            );
        }

        let terminated = TerminateProcess(handle, 1);
        CloseHandle(handle);

        if terminated == FALSE {
            anyhow::bail!(
                "无法结束进程 {pid}（错误码 {}），可能需要管理员权限",
                GetLastError()
            );
        }
    }

    std::thread::sleep(std::time::Duration::from_millis(150));
    let mut sys = System::new().map_err(|e| anyhow::anyhow!("无法初始化系统信息：{e}"))?;
    let pid_obj = Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid_obj]), false);
    if sys
        .process(pid_obj)
        .is_some_and(|process| is_listable_process(process.status()))
    {
        anyhow::bail!("进程 {pid} 仍在运行，可能需要管理员权限");
    }

    Ok(())
}

fn categorize_process(name: &str) -> ProcessCategory {
    let lower = name.to_lowercase();

    // AI 编码 Agent / 助手是独立的 Agent 进程，归 `ProcessCategory::Agent`。
    // 旧实现把它们和构建工具混在一个名为 `agent_keywords` 的数组里，却统一
    // 返回 `Dev`，语义上是错的：名字里带 agent 关键字的进程被静默归到 Dev。
    const AGENT_KEYWORDS: &[&str] = &["cursor", "claude", "codex", "copilot", "windsurf", "aider"];
    // 语言运行时与构建工具属于开发类，不是 Agent。
    const DEV_KEYWORDS: &[&str] = &[
        "node",
        "cargo",
        "gradle",
        "java",
        "python",
        "dotnet",
        "flutter",
        "dart",
        "xcodebuild",
    ];
    const SYSTEM_KEYWORDS: &[&str] = &["kernel", "launchd", "systemd", "svchost", "windowserver"];

    if AGENT_KEYWORDS.iter().any(|k| lower.contains(k))
        || lower.contains("agent")
        || lower.contains("workbuddy")
    {
        ProcessCategory::Agent
    } else if DEV_KEYWORDS.iter().any(|k| lower.contains(k)) {
        ProcessCategory::Dev
    } else if SYSTEM_KEYWORDS.iter().any(|k| lower.contains(k)) {
        ProcessCategory::System
    } else {
        ProcessCategory::User
    }
}

#[cfg(test)]
mod kill_tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    #[test]
    fn kill_sleep_process() {
        let mut child = Command::new("sleep")
            .arg("999")
            .stdout(Stdio::null())
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();
        kill_process(pid).expect("kill should succeed");
        std::thread::sleep(Duration::from_millis(100));
        assert_ne!(child.try_wait().unwrap(), None, "child should have exited");
    }

    #[test]
    #[allow(clippy::zombie_processes)] // intentionally leaves a zombie to assert it is hidden
    fn collect_processes_hides_zombies_after_kill() {
        let child = Command::new("sleep")
            .arg("999")
            .stdout(Stdio::null())
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();
        kill_process(pid).expect("kill");
        std::thread::sleep(Duration::from_millis(200));

        let mut sys = System::new_all().expect("failed to initialize sysinfo");
        sys.refresh_all();
        let list = collect_processes(&sys, ProcessSort::Name);
        assert!(
            !list.iter().any(|p| p.pid == pid),
            "zombie pid {pid} should not appear in process list"
        );
    }
}

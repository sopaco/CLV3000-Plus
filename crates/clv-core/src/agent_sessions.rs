use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, TechStack};
use std::env;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AgentSessionTarget {
    pub path: PathBuf,
    pub stack: TechStack,
    pub risk: RiskLevel,
    pub category: CleanupCategory,
    pub description: RuleDescription,
}

/// Known coding-agent session / cache locations (inspired by ccusage path resolution).
pub fn discover_agent_session_targets() -> Vec<AgentSessionTarget> {
    let Some(home) = directories::UserDirs::new().map(|d| d.home_dir().to_path_buf()) else {
        return Vec::new();
    };
    agent_session_targets_for_home(&home)
}

/// Build the target list for an explicit home directory. Kept separate from
/// environment discovery so the rule table can be tested with a temp home.
fn agent_session_targets_for_home(home: &Path) -> Vec<AgentSessionTarget> {
    let mut targets = Vec::new();

    for codex_home in codex_home_paths(home) {
        push_dir(
            &mut targets,
            codex_home.join("sessions"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R106,
        );
        push_dir(
            &mut targets,
            codex_home.join("archived_sessions"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R107,
        );
    }

    for claude_root in claude_config_paths(home) {
        push_dir(
            &mut targets,
            claude_root.join("projects"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R108,
        );
    }

    for cursor_root in cursor_data_roots(home) {
        push_dir(
            &mut targets,
            cursor_root.join("CachedData"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R109,
        );
        push_dir(
            &mut targets,
            cursor_root.join("GPUCache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R110,
        );
        push_dir(
            &mut targets,
            cursor_root.join("Code Cache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R111,
        );
        push_dir(
            &mut targets,
            cursor_root.join("CachedExtensionVSIXs"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R112,
        );
        push_dir(
            &mut targets,
            cursor_root.join("logs"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R088,
        );
    }

    for windsurf_root in windsurf_data_roots(home) {
        push_dir(
            &mut targets,
            windsurf_root.join("CachedData"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R113,
        );
        push_dir(
            &mut targets,
            windsurf_root.join("GPUCache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R114,
        );
        push_dir(
            &mut targets,
            windsurf_root.join("Code Cache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R115,
        );
        push_dir(
            &mut targets,
            windsurf_root.join("logs"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R116,
        );
    }

    push_dir(
        &mut targets,
        home.join(".cursor/projects"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R117,
    );

    for workbuddy_root in workbuddy_data_roots(home) {
        push_dir(
            &mut targets,
            workbuddy_root.join("sessions"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R118,
        );
        push_dir(
            &mut targets,
            workbuddy_root.join("logs"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R119,
        );
        push_dir(
            &mut targets,
            workbuddy_root.join("traces"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R120,
        );
        push_dir(
            &mut targets,
            workbuddy_root.join("file-history"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R121,
        );
        push_dir(
            &mut targets,
            workbuddy_root.join("shell-snapshots"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R122,
        );
    }

    for trae_root in trae_app_data_roots(home) {
        push_dir(
            &mut targets,
            trae_root.join("CachedData"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R123,
        );
        push_dir(
            &mut targets,
            trae_root.join("GPUCache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R124,
        );
        push_dir(
            &mut targets,
            trae_root.join("Code Cache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R125,
        );
        push_dir(
            &mut targets,
            trae_root.join("Cache"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R123,
        );
        push_dir(
            &mut targets,
            trae_root.join("logs"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R093,
        );
        push_dir(
            &mut targets,
            trae_root.join("ModularData/ai-agent/snapshot"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R126,
        );
        push_dir(
            &mut targets,
            trae_root.join("User/workspaceStorage"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R127,
        );
        push_dir(
            &mut targets,
            trae_root.join("User/globalStorage"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R128,
        );
    }

    for traex_root in traex_session_roots(home) {
        push_dir(
            &mut targets,
            traex_root.join("sessions"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R129,
        );
        push_dir(
            &mut targets,
            traex_root.join("archived_sessions"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R130,
        );
    }

    for opencode_root in opencode_data_roots(home) {
        push_dir(
            &mut targets,
            opencode_root.join("log"),
            RiskLevel::Safe,
            CleanupCategory::AgentCache,
            RuleDescription::R131,
        );
        push_dir(
            &mut targets,
            opencode_root.join("project"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R132,
        );
        push_dir(
            &mut targets,
            opencode_root.join("storage"),
            RiskLevel::Caution,
            CleanupCategory::AgentSession,
            RuleDescription::R133,
        );
    }

    // --- Additional coding-agent caches ---------------------------------
    // Best-effort, home-relative locations. `push_dir` skips anything that is
    // not present, so these never produce phantom entries on a clean machine.
    // GitHub Copilot CLI
    push_dir(
        &mut targets,
        home.join(".copilot/sessions"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R175,
    );
    push_dir(
        &mut targets,
        home.join(".copilot/logs"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R176,
    );
    // Claude Code
    push_dir(
        &mut targets,
        home.join(".claude/todos"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R177,
    );
    push_dir(
        &mut targets,
        home.join(".claude/shell-snapshots"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R178,
    );
    push_dir(
        &mut targets,
        home.join(".claude/debug"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R179,
    );
    // Gemini CLI
    push_dir(
        &mut targets,
        home.join(".gemini/history"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R180,
    );
    push_dir(
        &mut targets,
        home.join(".gemini/tmp"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R181,
    );
    // Cline / Roo Code
    push_dir(
        &mut targets,
        home.join(".cline/history"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R182,
    );
    push_dir(
        &mut targets,
        home.join(".roo/history"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R183,
    );
    // Amp / Augment
    push_dir(
        &mut targets,
        home.join(".amp/logs"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R184,
    );
    push_dir(
        &mut targets,
        home.join(".augment/logs"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R185,
    );
    // JetBrains AI Assistant
    push_dir(
        &mut targets,
        home.join(".jetbrains/ai"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R186,
    );
    // Cursor todos (the CachedData family is handled above)
    push_dir(
        &mut targets,
        home.join(".cursor/todos"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R187,
    );
    // Codex CLI logs / history
    push_dir(
        &mut targets,
        home.join(".codex/log"),
        RiskLevel::Safe,
        CleanupCategory::AgentCache,
        RuleDescription::R188,
    );
    push_dir(
        &mut targets,
        home.join(".codex/history"),
        RiskLevel::Caution,
        CleanupCategory::AgentSession,
        RuleDescription::R189,
    );

    targets
}

fn push_dir(
    targets: &mut Vec<AgentSessionTarget>,
    path: PathBuf,
    risk: RiskLevel,
    category: CleanupCategory,
    description: RuleDescription,
) {
    if !path.exists() {
        return;
    }
    targets.push(AgentSessionTarget {
        path,
        stack: TechStack::Agent,
        risk,
        category,
        description,
    });
}

fn parse_env_paths(var: &str) -> Vec<PathBuf> {
    env::var(var)
        .ok()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

fn codex_home_paths(home: &Path) -> Vec<PathBuf> {
    let mut paths = parse_env_paths("CODEX_HOME");
    if paths.is_empty() {
        paths.push(home.join(".codex"));
    }
    paths
}

fn claude_config_paths(home: &Path) -> Vec<PathBuf> {
    let mut paths = parse_env_paths("CLAUDE_CONFIG_DIR");
    if paths.is_empty() {
        paths.push(home.join(".claude"));
        #[cfg(not(target_os = "windows"))]
        {
            paths.push(home.join(".config/claude"));
        }
        #[cfg(target_os = "windows")]
        {
            paths.push(home.join("AppData/Roaming/Claude"));
        }
    }
    paths
}

fn cursor_data_roots(home: &Path) -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        vec![home.join("Library/Application Support/Cursor")]
    }
    #[cfg(target_os = "windows")]
    {
        vec![
            home.join("AppData/Roaming/Cursor"),
            home.join("AppData/Local/Programs/cursor"),
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        vec![home.join(".config/Cursor")]
    }
}

fn windsurf_data_roots(home: &Path) -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        vec![home.join("Library/Application Support/Windsurf")]
    }
    #[cfg(target_os = "windows")]
    {
        vec![home.join("AppData/Roaming/Windsurf")]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        vec![home.join(".config/Windsurf")]
    }
}

fn workbuddy_data_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = parse_env_paths("CODEBUDDY_HOME");
    if roots.is_empty() {
        roots.push(home.join(".codebuddy"));
    }
    roots
}

const TRAE_APP_NAMES: &[&str] = &["Trae", "Trae CN", "TRAE SOLO CN"];

fn trae_app_data_roots(home: &Path) -> Vec<PathBuf> {
    let roots = parse_env_paths("TRAE_DIR");
    if !roots.is_empty() {
        return roots
            .into_iter()
            .map(|user_dir| user_dir.parent().map(Path::to_path_buf).unwrap_or(user_dir))
            .collect();
    }

    TRAE_APP_NAMES
        .iter()
        .map(|name| trae_app_data_root(home, name))
        .collect()
}

fn trae_app_data_root(home: &Path, name: &str) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support").join(name)
    }
    #[cfg(target_os = "windows")]
    {
        home.join("AppData/Roaming").join(name)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        home.join(".config").join(name)
    }
}

fn traex_session_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = parse_env_paths("TRAEX_SESSIONS_DIR");
    if roots.is_empty() {
        roots.push(home.join(".trae/cli"));
    } else {
        roots = roots
            .into_iter()
            .map(|path| {
                if path.ends_with("sessions") || path.ends_with("archived_sessions") {
                    path.parent().map(Path::to_path_buf).unwrap_or(path)
                } else {
                    path
                }
            })
            .collect();
    }
    roots
}

fn opencode_data_roots(home: &Path) -> Vec<PathBuf> {
    let mut paths = parse_env_paths("OPENCODE_DIR");
    if paths.is_empty() {
        paths.push(home.join(".local/share/opencode"));
        #[cfg(not(target_os = "windows"))]
        if let Ok(xdg) = env::var("XDG_DATA_HOME") {
            paths.push(PathBuf::from(xdg).join("opencode"));
        }
        #[cfg(target_os = "windows")]
        {
            if let Ok(local) = env::var("LOCALAPPDATA") {
                paths.push(PathBuf::from(local).join("opencode"));
            }
            if let Ok(appdata) = env::var("APPDATA") {
                paths.push(PathBuf::from(appdata).join("opencode"));
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_home_respects_env() {
        let temp = tempfile::tempdir().unwrap();
        let custom = temp.path().join("custom-codex");
        std::fs::create_dir_all(&custom).unwrap();
        unsafe {
            env::set_var("CODEX_HOME", &custom);
        }
        let paths = codex_home_paths(temp.path());
        assert_eq!(paths, vec![custom]);
        unsafe {
            env::remove_var("CODEX_HOME");
        }
    }

    #[test]
    fn claude_defaults_include_home_dot_claude() {
        let temp = tempfile::tempdir().unwrap();
        let paths = claude_config_paths(temp.path());
        assert!(paths.iter().any(|p| p.ends_with(".claude")));
    }

    #[test]
    fn trae_dir_respects_env() {
        let temp = tempfile::tempdir().unwrap();
        let custom_user = temp.path().join("custom-trae/User");
        std::fs::create_dir_all(&custom_user).unwrap();
        unsafe {
            env::set_var("TRAE_DIR", &custom_user);
        }
        let paths = trae_app_data_roots(temp.path());
        assert_eq!(paths, vec![custom_user.parent().unwrap().to_path_buf()]);
        unsafe {
            env::remove_var("TRAE_DIR");
        }
    }

    #[test]
    fn opencode_dir_respects_env() {
        let temp = tempfile::tempdir().unwrap();
        let custom = temp.path().join("custom-opencode");
        std::fs::create_dir_all(&custom).unwrap();
        unsafe {
            env::set_var("OPENCODE_DIR", &custom);
        }
        let paths = opencode_data_roots(temp.path());
        assert_eq!(paths, vec![custom]);
        unsafe {
            env::remove_var("OPENCODE_DIR");
        }
    }

    #[test]
    fn new_agent_cache_targets_are_discovered_for_a_synthetic_home() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        for rel in [
            ".copilot/sessions",
            ".copilot/logs",
            ".claude/todos",
            ".claude/shell-snapshots",
            ".claude/debug",
            ".gemini/history",
            ".gemini/tmp",
            ".cline/history",
            ".roo/history",
            ".amp/logs",
            ".augment/logs",
            ".jetbrains/ai",
            ".cursor/todos",
            ".codex/log",
            ".codex/history",
        ] {
            std::fs::create_dir_all(home.join(rel)).unwrap();
        }

        let targets = agent_session_targets_for_home(home);
        let descriptions: Vec<RuleDescription> =
            targets.iter().map(|target| target.description).collect();
        for expected in [
            RuleDescription::R175,
            RuleDescription::R176,
            RuleDescription::R177,
            RuleDescription::R178,
            RuleDescription::R179,
            RuleDescription::R180,
            RuleDescription::R181,
            RuleDescription::R182,
            RuleDescription::R183,
            RuleDescription::R184,
            RuleDescription::R185,
            RuleDescription::R186,
            RuleDescription::R187,
            RuleDescription::R188,
            RuleDescription::R189,
        ] {
            assert!(
                descriptions.contains(&expected),
                "missing agent target {expected:?}"
            );
        }
        // Nonexistent locations must not produce phantom entries.
        let empty = tempfile::tempdir().unwrap();
        let none = agent_session_targets_for_home(empty.path());
        assert!(none.iter().all(|t| t.path.exists()));
    }
}

use crate::messages::AgentReasonPart;
use crate::models::{AgentProject, ScanItem, TechStack};
use crate::scanner::{agent_path_signals, detect_project_stacks};
use chrono::Utc;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MARKER_INACTIVE_DAYS: i64 = 14;

/// Group cleanup items and known agent roots. Marker-only projects surface
/// when inactive; name-pattern hits always surface. Does not walk the disk.
pub fn detect_agent_projects(
    items: &[ScanItem],
    known_agent_roots: &[PathBuf],
) -> Vec<AgentProject> {
    let mut by_root: HashMap<PathBuf, Vec<ScanItem>> = HashMap::new();

    for item in items {
        if let Some(root) = &item.project_root {
            by_root.entry(root.clone()).or_default().push(item.clone());
        }
    }

    for root in known_agent_roots {
        by_root.entry(root.clone()).or_default();
    }

    let mut projects = Vec::new();

    for (root, root_items) in by_root {
        let (name_hit, marker_hit, mut reason_parts) = agent_path_signals(&root);
        let stacks = detect_project_stacks(&root);
        let is_zombie = !root_items.is_empty()
            && root_items.iter().all(|i| {
                i.last_modified
                    .map(|m| (Utc::now() - m).num_days() > 30)
                    .unwrap_or(true)
            });

        let total_bytes: u64 = root_items.iter().map(|i| i.size_bytes).sum();
        let last_modified = root_items
            .iter()
            .filter_map(|i| i.last_modified)
            .max()
            .or_else(|| last_modified_dir(&root));

        let days_inactive = last_modified.map(|m| (Utc::now() - m).num_days());
        let long_inactive = days_inactive.unwrap_or(i64::MAX) >= MARKER_INACTIVE_DAYS;

        // A name-only hit used to always surface, which mislabels real
        // products whose names happen to contain a tool name (`claude-gateway`,
        // `agent-platform`). An active Git reflog is a strong signal of a
        // maintained repository, so it vetoes that name-only hit. Marker files
        // keep their 14-day inactivity gate for the same reason.
        let git_active = crate::scanner::git_last_activity(&root)
            .is_some_and(|at| (Utc::now() - at).num_days() < MARKER_INACTIVE_DAYS);
        let name_signal = name_hit && !git_active;
        if !should_surface_agent_project(name_signal, marker_hit, long_inactive, is_zombie) {
            continue;
        }

        if git_active && name_hit {
            reason_parts.retain(|p| !matches!(p, AgentReasonPart::NameContainsPattern(_)));
        }
        if !name_signal && !marker_hit {
            reason_parts = vec![AgentReasonPart::LongUnusedProject];
        }
        if (is_zombie || long_inactive)
            && !reason_parts.iter().any(|p| {
                matches!(
                    p,
                    AgentReasonPart::InactiveOver30Days | AgentReasonPart::LongUnusedProject
                )
            })
        {
            reason_parts.push(if is_zombie {
                AgentReasonPart::InactiveOver30Days
            } else {
                AgentReasonPart::LongUnusedProject
            });
        }

        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| root.display().to_string());

        let mut stack_list = stacks;
        if stack_list.is_empty() {
            stack_list = root_items
                .iter()
                .map(|i| i.stack)
                .collect::<std::collections::HashSet<_>>()
                .into_iter()
                .collect();
        }
        if stack_list.is_empty() {
            stack_list.push(TechStack::Agent);
        }

        projects.push(AgentProject {
            path: root,
            name,
            total_bytes,
            stacks: stack_list,
            last_modified,
            days_inactive,
            reason_parts,
            items: root_items,
        });
    }

    projects.sort_by_key(|p| std::cmp::Reverse(p.total_bytes));
    projects
}

/// Whether an agent root should surface in the agent view. Kept pure so the
/// name/marker/git trade-off is testable without touching the filesystem.
fn should_surface_agent_project(
    name_signal: bool,
    marker_hit: bool,
    long_inactive: bool,
    is_zombie: bool,
) -> bool {
    name_signal || (marker_hit && (long_inactive || is_zombie))
}

fn last_modified_dir(path: &Path) -> Option<chrono::DateTime<Utc>> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(chrono::DateTime::<Utc>::from(modified))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_hit_is_vetoed_by_active_git() {
        // The caller folds an active Git reflog into `name_signal = false`,
        // so a live `claude-gateway` repo never surfaces as AI residue.
        assert!(!should_surface_agent_project(false, false, false, false));
        assert!(!should_surface_agent_project(false, true, false, false));
    }

    #[test]
    fn marker_hit_still_requires_inactivity() {
        assert!(!should_surface_agent_project(false, true, false, false));
        assert!(should_surface_agent_project(false, true, true, false));
        assert!(should_surface_agent_project(false, true, false, true));
    }

    #[test]
    fn quiet_name_hit_surfaces_regardless_of_markers() {
        assert!(should_surface_agent_project(true, false, false, false));
        assert!(should_surface_agent_project(true, true, false, false));
    }
}

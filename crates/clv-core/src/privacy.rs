//! Privacy cleanup: delete local traces a privacy-conscious user wants gone.
//!
//! This is deliberately **not** the cleanup pipeline. Cleanup moves things
//! into a per-volume recovery area, which would defeat the point of privacy
//! cleanup: a browser history sitting in a restorable area is not removed.
//! Privacy therefore deletes directly, never writes a trash entry, and never
//! inherits the `soft_delete` setting. Only the path-safety gate is shared
//! ([`validate_deletion_path`]); everything after it is its own code.
//!
//! Scope is intentionally narrow (see the benchmark plan): agent session
//! transcripts, shell history files and Windows recent-item shortcuts. Browser
//! databases, registry MRUs and clipboard contents are out of scope: they need
//! schema detection, a closed browser, or API access this module does not own.
//!
//! A trace is one file. Privacy value is counted in traces, not bytes, so the
//! UI and the history record lead with the count; bytes are secondary.

use crate::cleanup::{
    DeletionGuard, FailedCleanupItem, FailureReason, ProtectedItem, Refusal, is_link_or_reparse,
    validate_deletion_path,
};
use crate::paths::{app_owned_roots, paths_overlap, user_home_dir};
use crate::settings::{ExcludePath, ExcludeScope, covered};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Files offered by a scan; walking huge agent histories must not grow without
/// bound. A cap is honest: the page states how many traces it found, and a
/// second scan after cleaning finds the rest.
const MAX_TRACES: usize = 4000;
/// Agent session trees are nested (one directory per project). Four levels is
/// enough for the layouts that exist today and keeps a runaway tree bounded.
const MAX_WALK_DEPTH: usize = 4;

/// Which area a trace comes from. Typed, because the UI translates it and the
/// domain layer must not carry display strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyKind {
    /// Transcripts and logs written by coding agents.
    AgentSessions,
    /// Shell / REPL history files.
    TerminalHistory,
    /// Windows recent-item shortcuts.
    RecentFiles,
}

impl PrivacyKind {
    /// Stable order for the UI and for grouping.
    pub const ALL: [PrivacyKind; 3] = [
        PrivacyKind::AgentSessions,
        PrivacyKind::TerminalHistory,
        PrivacyKind::RecentFiles,
    ];
}

/// One file offered for deletion. `bytes` is the size at scan time; the
/// executor re-stats before deleting and reports what was actually removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyTrace {
    pub id: String,
    pub kind: PrivacyKind,
    pub path: PathBuf,
    pub bytes: u64,
}

/// Where to look. Separated from the environment so tests (and the isolated
/// screenshot profile) can point at a fixture tree.
///
/// `CLV_PRIVACY_HOME` is the QA override, matching `CLV_CONFIG_DIR`: without it
/// a fixture run would read — and could delete — the real user's traces.
#[derive(Debug, Clone)]
pub struct PrivacyRoots {
    pub home: PathBuf,
    /// `%APPDATA%` on Windows; `None` on macOS, where the
    /// Windows-only sources (PowerShell history, Recent items) do not exist.
    pub app_data: Option<PathBuf>,
}

impl PrivacyRoots {
    pub fn from_environment() -> Option<Self> {
        if let Some(home) = std::env::var_os("CLV_PRIVACY_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
        {
            return Some(Self {
                app_data: Some(home.join("AppData").join("Roaming")),
                home,
            });
        }
        let home = user_home_dir()?;
        let app_data = std::env::var_os("APPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        Some(Self { home, app_data })
    }
}

/// Scan the known trace locations. Excluded paths (cleanup scope) are skipped
/// here as well as at delete time: an exclusion the user set must not show up
/// as an offer.
pub fn scan_privacy(roots: &PrivacyRoots, excludes: &[ExcludePath]) -> Vec<PrivacyTrace> {
    let mut traces = Vec::new();
    let owned = app_owned_roots();

    let mut push_file = |kind: PrivacyKind, path: PathBuf, traces: &mut Vec<PrivacyTrace>| {
        if traces.len() >= MAX_TRACES {
            return;
        }
        if covered(&path, excludes, ExcludeScope::Cleanup) {
            return;
        }
        if owned.iter().any(|root| paths_overlap(&path, root)) {
            return;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return;
        };
        if !meta.is_file() || is_link_or_reparse(&meta) {
            return;
        }
        traces.push(PrivacyTrace {
            id: format!("privacy-{:?}-{}", kind, path.display()),
            kind,
            path,
            bytes: meta.len(),
        });
    };

    // AI traces. Agent transcripts are the differentiating source: they are
    // both privacy-sensitive and usually the largest files in this list.
    for root in [roots.home.join(".claude").join("projects")] {
        walk(
            &root,
            PrivacyKind::AgentSessions,
            excludes,
            &owned,
            &mut push_file,
            &mut traces,
            0,
        );
    }
    for root in [
        roots.home.join(".codex").join("sessions"),
        roots.home.join(".codex").join("archived_sessions"),
    ] {
        walk(
            &root,
            PrivacyKind::AgentSessions,
            excludes,
            &owned,
            &mut push_file,
            &mut traces,
            0,
        );
    }

    // Shell / REPL history.
    for file in [
        roots.home.join(".bash_history"),
        roots.home.join(".zsh_history"),
        roots.home.join(".python_history"),
        roots.home.join(".psql_history"),
        roots
            .home
            .join(".local")
            .join("share")
            .join("fish")
            .join("fish_history"),
    ] {
        push_file(PrivacyKind::TerminalHistory, file, &mut traces);
    }
    if let Some(app_data) = &roots.app_data {
        push_file(
            PrivacyKind::TerminalHistory,
            app_data
                .join("Microsoft")
                .join("Windows")
                .join("PowerShell")
                .join("PSReadLine")
                .join("ConsoleHost_history.txt"),
            &mut traces,
        );
        // Windows recent items: one shortcut per recently opened file.
        if let Ok(entries) = fs::read_dir(app_data.join("Microsoft").join("Windows").join("Recent"))
        {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
                {
                    push_file(PrivacyKind::RecentFiles, path, &mut traces);
                }
            }
        }
    }

    traces.sort_by(|a, b| {
        PrivacyKind::ALL
            .iter()
            .position(|kind| *kind == a.kind)
            .cmp(&PrivacyKind::ALL.iter().position(|kind| *kind == b.kind))
            .then_with(|| a.path.cmp(&b.path))
    });
    traces
}

#[allow(clippy::too_many_arguments)]
fn walk(
    root: &Path,
    kind: PrivacyKind,
    excludes: &[ExcludePath],
    owned: &[PathBuf],
    push_file: &mut impl FnMut(PrivacyKind, PathBuf, &mut Vec<PrivacyTrace>),
    traces: &mut Vec<PrivacyTrace>,
    depth: usize,
) {
    if depth > MAX_WALK_DEPTH || traces.len() >= MAX_TRACES {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if traces.len() >= MAX_TRACES {
            return;
        }
        let path = entry.path();
        if covered(&path, excludes, ExcludeScope::Cleanup) {
            continue;
        }
        if owned.iter().any(|owned| paths_overlap(&path, owned)) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_link_or_reparse(&meta) {
            continue;
        }
        if meta.is_dir() {
            walk(&path, kind, excludes, owned, push_file, traces, depth + 1);
        } else if meta.is_file() {
            push_file(kind, path, traces);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PrivacyProgress {
    pub completed: usize,
    pub total: usize,
    pub current_path: PathBuf,
    pub removed_bytes: u64,
}

/// Result of one privacy run. Deliberately has no trash fields: privacy never
/// makes a copy, so there is nothing to restore and nothing to purge.
#[derive(Debug, Clone, Default)]
pub struct PrivacyReport {
    /// Traces the run set out to remove (the user's selection).
    pub attempted_count: usize,
    pub success_count: usize,
    pub freed_bytes: u64,
    pub failed: Vec<FailedCleanupItem>,
    /// Items refused before deletion. Same type as cleanup so the history row
    /// and its details dialog work unchanged.
    pub protected: Vec<ProtectedItem>,
    pub cancelled: bool,
}

/// Direct-delete executor. Holds settings only for the exclusion list and the
/// allow-list; `soft_delete` is intentionally read nowhere in this file.
pub struct PrivacyExecutor {
    settings: crate::settings::AppSettings,
    allowed_roots: Vec<PathBuf>,
}

impl PrivacyExecutor {
    pub fn new(settings: crate::settings::AppSettings) -> Self {
        Self {
            settings,
            allowed_roots: Vec::new(),
        }
    }

    /// Same allow-list idea as cleanup: when non-empty, a trace outside every
    /// root is refused. Production passes [`crate::cleanup::cleanup_allowed_roots`].
    pub fn with_allowed_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.allowed_roots = roots
            .into_iter()
            .filter(|root| root.is_absolute() && root.components().count() >= 2)
            .collect();
        self
    }

    pub fn execute<F>(&self, traces: &[PrivacyTrace], on_progress: F) -> PrivacyReport
    where
        F: FnMut(PrivacyProgress),
    {
        self.execute_cancellable(traces, &AtomicBool::new(false), on_progress)
    }

    pub fn execute_cancellable<F>(
        &self,
        traces: &[PrivacyTrace],
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> PrivacyReport
    where
        F: FnMut(PrivacyProgress),
    {
        let mut report = PrivacyReport {
            attempted_count: traces.len(),
            cancelled: cancel.load(Ordering::Relaxed),
            ..PrivacyReport::default()
        };
        let total = traces.len();

        for (index, trace) in traces.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            on_progress(PrivacyProgress {
                completed: index,
                total,
                current_path: trace.path.clone(),
                removed_bytes: report.freed_bytes,
            });

            // Gone between scan and click. The stale row still leaves the page
            // (the file is not there to delete), but it is not a deletion this
            // run performed: counting it as success would let an all-vanished
            // list claim "removed 3, 117 KB freed".
            if !trace.path.exists() {
                continue;
            }

            let guard = DeletionGuard {
                allowed_roots: &self.allowed_roots,
                exclude_paths: &self.settings.exclude_paths,
                recovery_roots: &[],
            };
            if let Err(reason) = validate_trace(&trace.path, &guard) {
                tracing::warn!("privacy: refused {} ({reason})", trace.path.display());
                let kind = FailureReason::from_refusal(&trace.path, &reason);
                report.protected.push(ProtectedItem {
                    path: trace.path.clone(),
                    reason: format!("pre-delete validation: {reason}"),
                    kind,
                });
                continue;
            }

            // Re-stat immediately before the unlink: the scan may be minutes
            // old, and a file replaced by a link or a directory must not be
            // followed or recursed into.
            let meta = match fs::symlink_metadata(&trace.path) {
                Ok(meta) => meta,
                Err(error) => {
                    report.failed.push(FailedCleanupItem {
                        path: trace.path.clone(),
                        reason: error.to_string(),
                        reason_kind: FailureReason::classify(&trace.path, &error.to_string()),
                    });
                    continue;
                }
            };
            if is_link_or_reparse(&meta) {
                report.protected.push(ProtectedItem {
                    path: trace.path.clone(),
                    reason: "pre-delete revalidation: path turned into a link or reparse point"
                        .into(),
                    kind: FailureReason::ProtectedLocation,
                });
                continue;
            }
            if !meta.is_file() {
                report.protected.push(ProtectedItem {
                    path: trace.path.clone(),
                    reason: "pre-delete revalidation: path is no longer a regular file".into(),
                    kind: FailureReason::ProtectedLocation,
                });
                continue;
            }
            let size = meta.len();

            match fs::remove_file(&trace.path) {
                Ok(()) => {
                    report.success_count += 1;
                    report.freed_bytes += size;
                }
                Err(error) => {
                    let message = error.to_string();
                    report.failed.push(FailedCleanupItem {
                        path: trace.path.clone(),
                        reason_kind: FailureReason::classify(&trace.path, &message),
                        reason: message,
                    });
                }
            }
        }

        on_progress(PrivacyProgress {
            completed: if report.cancelled {
                report.success_count + report.failed.len() + report.protected.len()
            } else {
                total
            },
            total,
            current_path: PathBuf::new(),
            removed_bytes: report.freed_bytes,
        });
        report
    }
}

/// Privacy only ever unlinks a regular file. The shared gate covers policy;
/// the file-type answer is privacy-specific because cleanup deletes trees.
fn validate_trace(path: &Path, guard: &DeletionGuard<'_>) -> Result<(), Refusal> {
    validate_deletion_path(path, guard)?;
    let meta =
        fs::symlink_metadata(path).map_err(|error| Refusal::Unreadable(error.to_string()))?;
    if !meta.is_file() {
        return Err(Refusal::NotRegularFile);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AppSettings;
    use std::sync::atomic::AtomicBool;

    /// A disposable home + app-data pair. Trace paths must live under a real
    /// directory: `validate_deletion_path` refuses paths that cannot be stat'ed.
    struct Fixture {
        root: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                root: tempfile::tempdir().unwrap(),
            }
        }

        fn roots(&self) -> PrivacyRoots {
            PrivacyRoots {
                home: self.root.path().to_path_buf(),
                app_data: Some(self.root.path().join("AppData").join("Roaming")),
            }
        }

        fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.root.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    fn settings() -> AppSettings {
        AppSettings {
            // Privacy must not inherit this. The test asserts the file is gone,
            // not moved into a recovery area.
            soft_delete: true,
            ..AppSettings::default()
        }
    }

    #[test]
    fn a_scan_finds_agent_terminal_and_recent_traces() {
        let fixture = Fixture::new();
        let agent = fixture.write(".claude/projects/app/session.jsonl", b"trace");
        let bash = fixture.write(".bash_history", b"ls\n");
        let recent = fixture.write("AppData/Roaming/Microsoft/Windows/Recent/a.lnk", b"x");

        let traces = scan_privacy(&fixture.roots(), &[]);
        let paths: Vec<&Path> = traces.iter().map(|t| t.path.as_path()).collect();
        assert!(paths.contains(&agent.as_path()), "{paths:?}");
        assert!(paths.contains(&bash.as_path()), "{paths:?}");
        assert!(paths.contains(&recent.as_path()), "{paths:?}");
        assert!(traces.iter().all(|t| t.bytes > 0), "{traces:?}");
    }

    #[test]
    fn a_scan_skips_user_exclusions_and_server_owned_dirs() {
        let fixture = Fixture::new();
        let kept = fixture.write(".claude/projects/app/session.jsonl", b"trace");
        let excluded_root = fixture.root.path().join(".zsh_history");
        fs::write(&excluded_root, b"history").unwrap();
        let excludes = vec![ExcludePath {
            path: excluded_root.clone(),
            scopes: vec![ExcludeScope::Cleanup],
        }];

        let traces = scan_privacy(&fixture.roots(), &excludes);
        assert!(traces.iter().any(|t| t.path == kept));
        assert!(!traces.iter().any(|t| t.path == excluded_root));
    }

    #[test]
    fn privacy_deletes_even_when_soft_delete_is_on() {
        let fixture = Fixture::new();
        let trace = fixture.write(".bash_history", b"secret command");

        let report = PrivacyExecutor::new(settings()).execute(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: trace.clone(),
                bytes: 14,
            }],
            |_| {},
        );

        assert_eq!(report.success_count, 1, "{report:?}");
        assert!(report.failed.is_empty(), "{report:?}");
        assert!(report.protected.is_empty(), "{report:?}");
        assert!(!trace.exists(), "privacy must delete the file outright");
        // No recovery-area copy exists anywhere under the fixture root.
        let mut leftovers = Vec::new();
        collect_paths(fixture.root.path(), &mut leftovers);
        assert!(
            leftovers
                .iter()
                .all(|p| !p.to_string_lossy().contains("trash")),
            "privacy wrote a recovery-area copy: {leftovers:?}"
        );
    }

    /// A file that vanished between scan and click leaves the list but is not
    /// a deletion: counting it would let an all-vanished run claim freed bytes.
    #[test]
    fn a_trace_gone_before_the_click_is_not_counted_as_deleted() {
        use crate::history::{OperationOutcome, privacy_outcome};

        let fixture = Fixture::new();
        let missing = fixture.root.path().join(".bash_history");
        assert!(!missing.exists());
        let report = PrivacyExecutor::new(settings()).execute(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: missing,
                bytes: 12,
            }],
            |_| {},
        );
        assert_eq!(report.success_count, 0, "{report:?}");
        assert_eq!(report.freed_bytes, 0, "{report:?}");
        assert!(report.failed.is_empty(), "{report:?}");
        assert!(report.protected.is_empty(), "{report:?}");
        assert_eq!(privacy_outcome(&report), OperationOutcome::Completed);
    }

    #[test]
    fn a_symlink_is_refused_not_followed() {
        let fixture = Fixture::new();
        let target = fixture.write("target.txt", b"keep me");
        let link = fixture.root.path().join(".bash_history");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, &link);
        #[cfg(not(windows))]
        let made = std::os::unix::fs::symlink(&target, &link);
        // Some Windows configurations forbid symlink creation without a
        // privilege; the policy is still covered by the reparse check, which
        // runs on every path, so skip the fixture rather than fail the suite.
        if made.is_err() {
            return;
        }

        let report = PrivacyExecutor::new(settings()).execute(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: link.clone(),
                bytes: 7,
            }],
            |_| {},
        );
        assert_eq!(report.success_count, 0, "{report:?}");
        assert_eq!(report.protected.len(), 1, "{report:?}");
        assert_eq!(report.protected[0].kind, FailureReason::ProtectedLocation);
        assert!(target.exists(), "the link target must be untouched");
    }

    #[test]
    fn app_owned_and_excluded_paths_are_refused() {
        let fixture = Fixture::new();
        let secret = fixture.write(".zsh_history", b"history");
        // A normal trace is deleted; the same file becomes a refusal once it
        // sits under an excluded directory.
        let excluded_dir = secret.parent().unwrap().to_path_buf();
        let settings = AppSettings {
            exclude_paths: vec![ExcludePath {
                path: excluded_dir,
                scopes: vec![ExcludeScope::Cleanup],
            }],
            ..AppSettings::default()
        };
        let report = PrivacyExecutor::new(settings).execute(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: secret.clone(),
                bytes: 7,
            }],
            |_| {},
        );
        assert_eq!(report.protected.len(), 1, "{report:?}");
        assert_eq!(report.protected[0].kind, FailureReason::UserExcluded);
        assert!(secret.exists());

        // App-owned paths cannot be exercised through the executor without
        // writing into the real config tree (the scanner drops those paths
        // before they become traces, and a missing file is skipped as stale).
        // Assert the gate directly instead: the app-owned check runs before
        // any filesystem access, so a path that does not exist is refused as
        // AppOwned rather than Unreadable.
        let app_owned = crate::paths::app_owned_roots();
        let root = app_owned
            .first()
            .expect("every supported platform names an app-owned root");
        let guard = DeletionGuard {
            allowed_roots: &[],
            exclude_paths: &[],
            recovery_roots: &[],
        };
        let inside = root.join("qa-refused-trace.jsonl");
        assert!(!inside.exists());
        assert!(
            matches!(validate_trace(&inside, &guard), Err(Refusal::AppOwned)),
            "a path inside the app's own tree must be refused as AppOwned"
        );
    }

    #[test]
    fn a_recovery_area_copy_is_refused() {
        let fixture = Fixture::new();
        // Name-based half of the guard: a file inside a directory named like
        // the recovery area can never be deleted, even if its volume is not
        // enumerable.
        let trace = fixture.write(".clv-trash/leftover.txt", b"keep");
        let report = PrivacyExecutor::new(settings()).execute(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: trace.clone(),
                bytes: 4,
            }],
            |_| {},
        );
        assert_eq!(report.success_count, 0, "{report:?}");
        assert_eq!(report.protected.len(), 1, "{report:?}");
        assert_eq!(report.protected[0].kind, FailureReason::RecoveryArea);
        assert!(trace.exists());
    }

    #[test]
    fn a_directory_masquerading_as_a_trace_is_refused() {
        let fixture = Fixture::new();
        let dir = fixture.root.path().join(".bash_history");
        fs::create_dir_all(&dir).unwrap();

        let report = PrivacyExecutor::new(settings()).execute(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: dir.clone(),
                bytes: 0,
            }],
            |_| {},
        );
        assert_eq!(report.protected.len(), 1, "{report:?}");
        assert_eq!(report.protected[0].kind, FailureReason::ProtectedLocation);
        assert!(dir.is_dir(), "privacy must never recurse into a directory");
    }

    #[test]
    fn a_cancelled_run_reports_cancelled_and_deletes_nothing() {
        let fixture = Fixture::new();
        let trace = fixture.write(".python_history", b"import os");
        let cancel = AtomicBool::new(true);
        let report = PrivacyExecutor::new(settings()).execute_cancellable(
            &[PrivacyTrace {
                id: "t1".into(),
                kind: PrivacyKind::TerminalHistory,
                path: trace.clone(),
                bytes: 9,
            }],
            &cancel,
            |_| {},
        );
        assert!(report.cancelled);
        assert!(trace.exists());
    }

    fn collect_paths(root: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            out.push(entry.path());
            if entry.path().is_dir() {
                collect_paths(&entry.path(), out);
            }
        }
    }
}

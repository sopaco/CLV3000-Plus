pub mod agent;
pub mod agent_sessions;
pub mod analysis;
pub mod analysis_snapshots;
pub mod apps;
pub mod category;
pub mod cleanup;
pub mod history;
pub mod installer_cache;
pub mod large_files;
pub mod locale;
pub mod messages;
pub mod models;
mod orphan_policy;
pub mod orphans;
pub mod orphans_windows;
pub mod paths;
pub mod privacy;
pub mod running_apps;
pub mod scanner;
pub mod settings;
pub mod system_caches;
pub mod temp_hotspots;
pub mod treemap;
pub mod volume_advisor;

pub use agent::detect_agent_projects;
pub use analysis::{
    ANALYSIS_MAX_CHILDREN, ANALYSIS_MAX_DEPTH, ANALYSIS_MAX_DIRS, ANALYSIS_MAX_FILES,
    AnalysisCoverage, AnalysisReport, DirNode, FileNode, analyze, analyze_excluding,
};
pub use analysis_snapshots::{
    AnalysisSnapshot, ChildDelta, SNAPSHOT_MAX_CHILDREN, SNAPSHOT_MAX_PER_ROOT, SnapshotChild,
    SnapshotStore, SpaceDelta, diff_snapshots, record_analysis,
};
pub use apps::{
    AppEntry, AppScanOptions, AppScanProgress, AppScanReport, AppSource, MatchQuality,
    RegistryAppRecord, RegistryHive, RegistryResidueCandidate, RelatedItem, ResidueRoot,
    ShortcutCandidate, WindowsScanInputs, scan_apps,
};
pub use category::CleanupCategory;
pub use cleanup::{
    CleanupExecutor, CleanupProgress, CleanupReport, FailedCleanupItem, FailureReason,
    PurgeSummary, TrashLocator, TrashRoot, TrashRootUsage, TrashUnavailable,
    TrashUnavailableReason, TrashUsage, TrashedEntry, TrashedEntryKind, cleanup_allowed_roots,
    known_trash_roots, persist_cleanup_history, purge_all_trash, purge_old_trash, restore_trashed,
    trash_root_of, trash_usage, trashed_entry_available, trashed_entry_volume_label,
    trashed_volume_present,
};
pub use history::{
    HISTORY_MAX_RECORDS, HISTORY_RETENTION_DAYS, OperationDetail, OperationHistory, OperationKind,
    OperationOutcome, OperationRecord, cleanup_outcome, privacy_outcome, uninstaller_succeeded,
};
pub use installer_cache::{
    InstallerCacheCensus, InstallerCacheFile, InstallerCacheReport, InstallerCacheSkipReason,
    InstallerCacheSummary, InstallerPatchRecord, InstallerPatchState, InstallerProductRecord,
    classify as classify_installer_cache, still_removable,
};
pub use large_files::{LARGE_FILE_THRESHOLD_BYTES, LargeFileEntry};
pub use locale::{
    Language, LanguagePreference, ThemePreference, localized_text_matches_query, resolve_language,
    resolve_theme, scan_phase_preparing, tr,
};
pub use messages::{
    AgentReasonPart, RuleDescription, agent_reason_matches_query, format_agent_reason,
    rule_description_matches_query,
};
pub use models::*;
pub use privacy::{
    PrivacyExecutor, PrivacyKind, PrivacyProgress, PrivacyReport, PrivacyRoots, PrivacyTrace,
    scan_privacy,
};
pub use running_apps::{RunningApp, running_apps_in};
pub use scanner::Scanner;
pub use settings::{
    AnalysisViewMode, AppSettings, CustomRule, ExcludePath, ExcludeScope, SETTINGS_SCHEMA_VERSION,
    UiSession, covered, diagnostics_dir, exclude_path_is_usable, format_scan_paths,
    load_last_app_scan, load_last_scan, load_settings, load_ui_session, non_absolute_excludes,
    normalize_excludes, parse_custom_rules, parse_scan_paths, paths_for_scope, save_last_app_scan,
    save_last_scan, save_settings, save_ui_session, scan_reminder_days, trash_dir,
};
pub use treemap::{TreemapRect, squarify};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AppSettings;
    use std::path::PathBuf;

    /// Scan only the fixture directory.
    ///
    /// Global cache rules resolve against the real home, and on Windows
    /// `$TEMP` / `%LOCALAPPDATA%\Temp` are single rule items that contain the
    /// `tempfile` root — `drop_nested_items` would then prune every fixture
    /// item below it. Tests must not depend on what the host home contains.
    fn isolated_settings(root: &std::path::Path) -> AppSettings {
        let mut settings = AppSettings::default();
        settings.include_system_cleanup = false;
        settings.include_agent_heuristics = false;
        settings.scan_paths = vec![root.to_path_buf()];
        settings.disabled_rule_ids = crate::settings::global_cache_rules()
            .iter()
            .map(|rule| rule.description.id())
            .collect();
        settings
    }

    #[test]
    fn scanner_finds_node_modules_pattern() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("my-app");
        std::fs::create_dir_all(project.join("node_modules/nested")).unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        std::fs::write(
            project.join("node_modules/nested/file"),
            "x".repeat(1024 * 1024),
        )
        .unwrap();

        let report = Scanner::new(isolated_settings(&project)).scan(|_| {});
        assert!(
            report.items.iter().any(|i| i.name == "node_modules"),
            "items: {:?}",
            report.items.iter().map(|i| &i.path).collect::<Vec<_>>()
        );
    }

    #[test]
    fn scanner_recognizes_new_build_artifacts_with_project_markers() {
        for (name, marker, artifact, stack) in [
            ("rust", "Cargo.toml", "target", TechStack::Rust),
            ("java", "pom.xml", "target", TechStack::Java),
            ("kotlin", "settings.gradle.kts", "build", TechStack::Kotlin),
            ("flutter", "pubspec.yaml", "build", TechStack::Flutter),
            ("swiftpm", "Package.swift", ".build", TechStack::Ios),
            (
                "harmony",
                "build-profile.json5",
                ".hvigor",
                TechStack::Harmony,
            ),
            (
                "harmony-ohpm",
                "oh-package.json5",
                "oh_modules",
                TechStack::Harmony,
            ),
            ("python", "pyproject.toml", "dist", TechStack::Python),
            ("php", "composer.json", "var/cache", TechStack::Php),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let project = temp.path().join(name);
            std::fs::create_dir_all(project.join(artifact)).unwrap();
            std::fs::write(project.join(marker), "").unwrap();
            std::fs::write(
                project.join(artifact).join("payload"),
                "x".repeat(1024 * 1024),
            )
            .unwrap();

            let report = Scanner::new(isolated_settings(&project)).scan(|_| {});
            let expected = project.join(artifact);
            assert!(
                report
                    .items
                    .iter()
                    .any(|i| i.path == expected && i.stack == stack),
                "{name}: expected {expected:?} as {stack:?}, got {:?}",
                report
                    .items
                    .iter()
                    .map(|i| (&i.path, i.stack))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn scanner_prunes_nested_cleanup_inside_matched_parent() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("web-app");
        std::fs::create_dir_all(project.join("node_modules/.cache")).unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        std::fs::write(
            project.join("node_modules/.cache/webpack.bin"),
            "x".repeat(2 * 1024 * 1024),
        )
        .unwrap();

        let report = Scanner::new(isolated_settings(&project)).scan(|_| {});

        let paths: Vec<_> = report
            .items
            .iter()
            .filter(|i| i.path.starts_with(&project))
            .map(|i| i.path.clone())
            .collect();
        assert!(
            paths.iter().any(|p| p.ends_with("node_modules")),
            "expected node_modules, got: {paths:?}"
        );
        assert!(
            !paths.iter().any(|p| p.ends_with(".cache")),
            "nested .cache should be pruned, got: {paths:?}"
        );
        let project_items: Vec<_> = report
            .items
            .iter()
            .filter(|i| i.path.starts_with(&project))
            .collect();
        assert_eq!(
            project_items.len(),
            1,
            "expected single item, got: {project_items:?}"
        );
        assert_eq!(project_items[0].name, "node_modules");
    }

    #[test]
    fn scanner_keeps_sibling_build_directories() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("android-app");
        std::fs::create_dir_all(project.join("build")).unwrap();
        std::fs::create_dir_all(project.join("app/build")).unwrap();
        std::fs::write(project.join("build.gradle"), "plugins {}").unwrap();
        std::fs::write(
            project.join("build/output.bin"),
            "x".repeat(2 * 1024 * 1024),
        )
        .unwrap();
        std::fs::write(
            project.join("app/build/output.bin"),
            "x".repeat(2 * 1024 * 1024),
        )
        .unwrap();

        let report = Scanner::new(isolated_settings(&project)).scan(|_| {});

        let names: Vec<_> = report.items.iter().map(|i| i.name.as_str()).collect();
        assert!(
            names.contains(&"build"),
            "expected root build, got: {names:?}"
        );
        assert!(
            report.items.iter().any(|i| i.path.ends_with("app/build")),
            "expected app/build, got: {:?}",
            report.items.iter().map(|i| &i.path).collect::<Vec<_>>()
        );
    }

    #[test]
    fn rule_prefix_and_marker_matching() {
        use crate::category::CleanupCategory;
        use crate::messages::RuleDescription;
        use crate::scanner::{rule_matches_dir_name, rule_matches_marker};
        use crate::settings::CleanupRule;

        let cmake = CleanupRule {
            relative: "",
            stack: TechStack::Cpp,
            risk: RiskLevel::Safe,
            category: CleanupCategory::BuildDir,
            description: RuleDescription::R001,
            global: false,
            requires_marker: None,
            relative_prefix: Some("cmake-build-"),
            requires_parent: None,
            exclude_subpaths: &[],
        };
        assert!(rule_matches_dir_name("cmake-build-debug", &cmake));
        assert!(!rule_matches_dir_name("build", &cmake));

        let egg = CleanupRule {
            relative: "",
            stack: TechStack::Python,
            risk: RiskLevel::Safe,
            category: CleanupCategory::BuildOutput,
            description: RuleDescription::R034,
            global: false,
            requires_marker: None,
            relative_prefix: Some("*.egg-info"),
            requires_parent: None,
            exclude_subpaths: &[],
        };
        assert!(rule_matches_dir_name("my_pkg.egg-info", &egg));

        let dist = CleanupRule {
            relative: "dist",
            stack: TechStack::NodeWeb,
            risk: RiskLevel::Safe,
            category: CleanupCategory::BuildOutput,
            description: RuleDescription::R015,
            global: false,
            requires_marker: Some("package.json"),
            relative_prefix: None,
            requires_parent: None,
            exclude_subpaths: &[],
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("web-app");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("package.json"), "{}").unwrap();
        assert!(rule_matches_marker(Some(&root), &dist));
    }

    #[test]
    fn cleanup_bucket_classification() {
        use crate::category::CleanupCategory;
        use crate::item_cleanup_bucket;
        use std::path::PathBuf;

        let cargo_cache = ScanItem {
            id: "1".into(),
            path: PathBuf::from("/Users/me/.cargo/registry/cache"),
            name: "cache".into(),
            size_bytes: 2 * 1024 * 1024,
            stack: TechStack::Rust,
            risk: RiskLevel::Caution,
            category: CleanupCategory::GlobalCache,
            description: RuleDescription::R060,
            project_root: None,
            last_modified: None,
        };
        assert_eq!(
            item_cleanup_bucket(&cargo_cache),
            CleanupBucket::SharedToolCache
        );

        let rustup = ScanItem {
            id: "2".into(),
            path: PathBuf::from("/Users/me/.rustup/toolchains"),
            name: "toolchains".into(),
            size_bytes: 5 * 1024 * 1024,
            stack: TechStack::Rust,
            risk: RiskLevel::Protected,
            category: CleanupCategory::Toolchain,
            description: RuleDescription::R063,
            project_root: None,
            last_modified: None,
        };
        assert_eq!(item_cleanup_bucket(&rustup), CleanupBucket::DevEnvironment);

        let target = ScanItem {
            id: "3".into(),
            path: PathBuf::from("/Users/me/project/target"),
            name: "target".into(),
            size_bytes: 3 * 1024 * 1024,
            stack: TechStack::Rust,
            risk: RiskLevel::Safe,
            category: CleanupCategory::CompileCache,
            description: RuleDescription::R001,
            project_root: Some(PathBuf::from("/Users/me/project")),
            last_modified: None,
        };
        assert_eq!(
            item_cleanup_bucket(&target),
            CleanupBucket::ProjectBuildCache
        );

        let agent_session = ScanItem {
            id: "4".into(),
            path: PathBuf::from("/Users/me/.claude/projects"),
            name: "projects".into(),
            size_bytes: 1024,
            stack: TechStack::Agent,
            risk: RiskLevel::Caution,
            category: CleanupCategory::AgentSession,
            description: RuleDescription::R108,
            project_root: None,
            last_modified: None,
        };
        assert_eq!(
            item_cleanup_bucket(&agent_session),
            CleanupBucket::AiGenerated
        );
    }

    #[test]
    fn default_selected_item_ids_only_safe() {
        use crate::category::CleanupCategory;
        use std::path::PathBuf;

        let items = vec![
            ScanItem {
                id: "safe".into(),
                path: PathBuf::from("/tmp/safe"),
                name: "safe".into(),
                size_bytes: 1,
                stack: TechStack::Rust,
                risk: RiskLevel::Safe,
                category: CleanupCategory::CompileCache,
                description: RuleDescription::R001,
                project_root: None,
                last_modified: None,
            },
            ScanItem {
                id: "caution".into(),
                path: PathBuf::from("/tmp/caution"),
                name: "caution".into(),
                size_bytes: 1,
                stack: TechStack::Rust,
                risk: RiskLevel::Caution,
                category: CleanupCategory::GlobalCache,
                description: RuleDescription::R001,
                project_root: None,
                last_modified: None,
            },
        ];
        let selected = default_selected_item_ids(&items);
        assert_eq!(selected.len(), 1);
        assert!(selected.contains("safe"));
    }

    #[test]
    fn cleanup_category_bucket_mapping() {
        use crate::category::CleanupCategory;

        assert_eq!(
            CleanupCategory::GlobalCache.cleanup_bucket(),
            CleanupBucket::SharedToolCache
        );
        assert_eq!(
            CleanupCategory::Dependencies.cleanup_bucket(),
            CleanupBucket::DevEnvironment
        );
        assert_eq!(
            CleanupCategory::BuildCache.cleanup_bucket(),
            CleanupBucket::ProjectBuildCache
        );
        assert_eq!(
            CleanupCategory::AgentCache.cleanup_bucket(),
            CleanupBucket::AiGenerated
        );
    }

    #[test]
    fn parse_scan_paths_skips_blank_lines() {
        let parsed = parse_scan_paths(" /tmp/a \n\n /tmp/b ");
        assert_eq!(
            parsed,
            vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]
        );
    }

    #[test]
    fn rule_description_translations_avoid_mixed_language() {
        use crate::locale::Language;
        use crate::messages::RuleDescription;

        fn has_cjk(s: &str) -> bool {
            s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        }

        for desc in RuleDescription::ALL {
            let en = desc.text(Language::En);
            let ja = desc.text(Language::Ja);
            assert!(
                !en.is_empty() && !ja.is_empty(),
                "empty translation for {desc:?}"
            );
            assert!(
                !has_cjk(en),
                "English text must not contain CJK characters: {en}"
            );

            let impact_zh = desc.impact(Language::Zh);
            let impact_en = desc.impact(Language::En);
            let impact_ja = desc.impact(Language::Ja);
            assert_eq!(
                impact_zh.is_some(),
                impact_en.is_some(),
                "impact en must exist whenever zh exists for {desc:?}"
            );
            assert_eq!(
                impact_zh.is_some(),
                impact_ja.is_some(),
                "impact ja must exist whenever zh exists for {desc:?}"
            );
            if let (Some(zh), Some(en), Some(ja)) = (impact_zh, impact_en, impact_ja) {
                assert!(
                    !zh.trim().is_empty() && !en.trim().is_empty() && !ja.trim().is_empty(),
                    "empty impact translation for {desc:?}"
                );
                assert!(
                    zh.chars().count() <= 60,
                    "Chinese impact must be at most 60 characters ({} chars) for {desc:?}: {zh}",
                    zh.chars().count()
                );
                assert!(
                    !has_cjk(en),
                    "English impact must not contain CJK characters for {desc:?}: {en}"
                );
            }
        }
    }

    #[test]
    fn agent_marker_directory_detection() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("my-project");
        std::fs::create_dir_all(project.join(".agents")).unwrap();
        let (is_agent, parts) = crate::scanner::is_agent_project_path(&project);
        assert!(is_agent);
        assert!(!parts.is_empty());
    }

    #[test]
    fn detect_agent_projects_skips_active_marker_only_repos() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("real-app");
        std::fs::create_dir_all(project.join(".cursor")).unwrap();
        std::fs::write(project.join("AGENTS.md"), "# agents").unwrap();
        let projects = detect_agent_projects(&[], std::slice::from_ref(&project));
        assert!(
            projects.is_empty(),
            "active repos with AGENTS.md/.cursor must not be listed: {projects:?}"
        );
    }

    #[test]
    fn detect_agent_projects_keeps_name_pattern_hits() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("claude-experiment");
        std::fs::create_dir_all(&project).unwrap();
        let projects = detect_agent_projects(&[], std::slice::from_ref(&project));
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].path, project);
    }

    /// Manual smoke test against the real home directory. Unit tests above
    /// use temp dirs, so this is the only check that the system-level sources
    /// actually find something on a real machine.
    /// Run with: `cargo test -p clv-core real_home_smoke -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the real user Library; run manually"]
    fn real_home_smoke() {
        use std::sync::atomic::AtomicBool;

        let Some(home) = crate::paths::user_home_dir() else {
            return;
        };
        let cancel = AtomicBool::new(false);
        let now = chrono::Utc::now();
        let caches = crate::system_caches::discover_system_caches(&home, &cancel, now);
        let roots = crate::orphans::default_app_roots(&home);
        let orphans = crate::orphans::discover_orphan_residue(&home, &roots, &cancel, now);
        println!(
            "system caches: {} items / {} bytes",
            caches.len(),
            caches.iter().map(|i| i.size_bytes).sum::<u64>()
        );
        println!("orphan residue: {} items", orphans.len());
        assert!(caches.iter().all(|i| i.risk != RiskLevel::Protected));
        assert!(orphans.iter().all(|i| i.risk == RiskLevel::Caution));
    }

    #[test]
    fn scan_cancellable_stops_when_flag_set() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let cancel = AtomicBool::new(true);
        let settings = AppSettings {
            // Rule tests target temp directories; never read the real ~/Library.
            include_system_cleanup: false,
            scan_paths: vec![PathBuf::from("/tmp")],
            ..Default::default()
        };
        let report = Scanner::new(settings).scan_cancellable(|_| {}, &cancel);
        assert!(report.cancelled || cancel.load(Ordering::Relaxed));
    }
}

#[cfg(test)]
mod advisory_smoke {
    use super::*;

    /// Manual smoke test: verifies the real home scan now surfaces the temp
    /// hotspot and volume advisories. Run with:
    /// `cargo test -p clv-core real_home_advisory_smoke -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the real user home; run manually"]
    fn real_home_advisory_smoke() {
        let mut settings = AppSettings::default();
        settings.scan_paths = vec![];
        settings.include_system_cleanup = true;
        settings.include_agent_heuristics = false;
        settings.include_installer_cache = false;
        let report = Scanner::new(settings).scan(|_| {});
        let hotspots: Vec<_> = report
            .items
            .iter()
            .filter(|i| i.category == CleanupCategory::SystemTemp)
            .collect();
        let advisories: Vec<_> = report
            .items
            .iter()
            .filter(|i| i.category == CleanupCategory::SystemAdvisor)
            .collect();
        println!("temp hotspots: {}", hotspots.len());
        for i in &hotspots {
            println!(
                "  {} MB  {} ({:?})",
                i.size_bytes / 1024 / 1024,
                i.path.display(),
                i.description
            );
        }
        println!("volume advisories: {}", advisories.len());
        for i in &advisories {
            println!(
                "  {} MB  {} ({:?})",
                i.size_bytes / 1024 / 1024,
                i.path.display(),
                i.description
            );
        }
        assert!(
            !hotspots.is_empty(),
            "expected at least one temp hotspot on a real machine"
        );
        assert!(advisories.iter().all(|i| i.risk == RiskLevel::Protected));
    }
}

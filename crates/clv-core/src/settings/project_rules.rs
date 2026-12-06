use crate::category::CleanupCategory;
use crate::messages::RuleDescription;
use crate::models::{RiskLevel, TechStack};
use crate::settings::rule::CleanupRule;
use std::sync::LazyLock;

pub fn project_rules() -> &'static [CleanupRule] {
    static RULES: LazyLock<Vec<CleanupRule>> = LazyLock::new(|| {
        vec![
            // Rust
            CleanupRule::project(
                "target",
                TechStack::Rust,
                RiskLevel::Safe,
                CleanupCategory::CompileCache,
                RuleDescription::R001,
            )
            .marker("Cargo.toml"),
            // Kotlin — kept ahead of the Android `build.gradle.kts` rule so a
            // KMP/Kotlin project is not mislabelled as an Android project.
            CleanupRule::project(
                "build",
                TechStack::Kotlin,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R198,
            )
            .marker("settings.gradle.kts"),
            // Node / Web
            CleanupRule::project(
                "node_modules",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::Dependencies,
                RuleDescription::R002,
            )
            .marker("package.json"),
            CleanupRule::project(
                ".next",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R003,
            ),
            CleanupRule::project(
                ".nuxt",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R004,
            ),
            CleanupRule::project(
                ".turbo",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R005,
            ),
            CleanupRule::project(
                ".vite",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R006,
            ),
            CleanupRule::project(
                ".svelte-kit",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R007,
            ),
            CleanupRule::project(
                ".astro",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R008,
            ),
            CleanupRule::project(
                ".angular",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R009,
            ),
            CleanupRule::project(
                ".output",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R010,
            ),
            CleanupRule::project(
                ".vercel",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R011,
            ),
            CleanupRule::project(
                ".netlify",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R012,
            ),
            CleanupRule::project(
                ".expo",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R013,
            ),
            CleanupRule::project(
                ".webpack",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R014,
            ),
            CleanupRule::project(
                "dist",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R015,
            )
            .marker("package.json"),
            CleanupRule::project(
                "build",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::BuildOutput,
                RuleDescription::R016,
            )
            .marker("package.json"),
            CleanupRule::project(
                "build",
                TechStack::Android,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R017,
            )
            .marker("build.gradle"),
            CleanupRule::project(
                "build",
                TechStack::Android,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R018,
            )
            .marker("build.gradle.kts"),
            CleanupRule::project(
                ".cache",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::ToolCache,
                RuleDescription::R019,
            ),
            CleanupRule::project(
                ".parcel-cache",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R020,
            ),
            CleanupRule::project(
                "cache",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::DependencyCache,
                RuleDescription::R021,
            )
            .marker("package.json")
            .parent(".yarn"),
            CleanupRule::project(
                "coverage",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::TestOutput,
                RuleDescription::R022,
            ),
            CleanupRule::project(
                "htmlcov",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::TestOutput,
                RuleDescription::R023,
            ),
            CleanupRule::project(
                ".nyc_output",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::TestOutput,
                RuleDescription::R024,
            ),
            CleanupRule::project(
                "storybook-static",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R025,
            ),
            CleanupRule::project(
                ".nx",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R206,
            )
            .marker("package.json"),
            // Historical web dependency trees; still common in older repos.
            CleanupRule::project(
                "bower_components",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::Dependencies,
                RuleDescription::R207,
            ),
            CleanupRule::project(
                "jspm_packages",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::Dependencies,
                RuleDescription::R207,
            ),
            CleanupRule::project(
                "web_modules",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::Dependencies,
                RuleDescription::R207,
            ),
            // Python
            CleanupRule::project(
                "__pycache__",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::BytecodeCache,
                RuleDescription::R026,
            ),
            CleanupRule::project(
                ".pytest_cache",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::TestCache,
                RuleDescription::R027,
            ),
            CleanupRule::project(
                ".mypy_cache",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::TypeCheckCache,
                RuleDescription::R028,
            ),
            CleanupRule::project(
                ".ruff_cache",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::LintCache,
                RuleDescription::R029,
            ),
            CleanupRule::project(
                ".tox",
                TechStack::Python,
                RiskLevel::Caution,
                CleanupCategory::TestEnv,
                RuleDescription::R030,
            ),
            CleanupRule::project(
                ".nox",
                TechStack::Python,
                RiskLevel::Caution,
                CleanupCategory::TestEnv,
                RuleDescription::R031,
            ),
            CleanupRule::project(
                ".eggs",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R032,
            ),
            CleanupRule::project(
                ".hypothesis",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::TestCache,
                RuleDescription::R033,
            ),
            CleanupRule::project(
                "",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R034,
            )
            .prefix("*.egg-info"),
            CleanupRule::project(
                ".venv",
                TechStack::Python,
                RiskLevel::Caution,
                CleanupCategory::VirtualEnv,
                RuleDescription::R035,
            ),
            CleanupRule::project(
                "venv",
                TechStack::Python,
                RiskLevel::Caution,
                CleanupCategory::VirtualEnv,
                RuleDescription::R035,
            ),
            // Go / Ruby / PHP
            CleanupRule::project(
                "vendor",
                TechStack::Go,
                RiskLevel::Caution,
                CleanupCategory::Dependency,
                RuleDescription::R036,
            )
            .marker("go.mod"),
            CleanupRule::project(
                "vendor",
                TechStack::Php,
                RiskLevel::Caution,
                CleanupCategory::Dependency,
                RuleDescription::R037,
            )
            .marker("composer.json"),
            // Symfony/Laravel regenerate these on the next request or command.
            CleanupRule::project(
                "cache",
                TechStack::Php,
                RiskLevel::Safe,
                CleanupCategory::ToolCache,
                RuleDescription::R204,
            )
            .marker("composer.json")
            .parent("var"),
            CleanupRule::project(
                "cache",
                TechStack::Php,
                RiskLevel::Safe,
                CleanupCategory::ToolCache,
                RuleDescription::R204,
            )
            .marker("composer.json")
            .parent("bootstrap"),
            CleanupRule::project(
                "bundle",
                TechStack::Ruby,
                RiskLevel::Caution,
                CleanupCategory::Dependency,
                RuleDescription::R038,
            )
            .marker("Gemfile")
            .parent("vendor"),
            // Java / Android / KMP
            CleanupRule::project(
                ".gradle",
                TechStack::Android,
                RiskLevel::Caution,
                CleanupCategory::GradleCache,
                RuleDescription::R039,
            ),
            CleanupRule::project(
                "app/build",
                TechStack::Android,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R040,
            ),
            // NDK/JNI incremental compilation cache (app/.cxx, module/.cxx).
            CleanupRule::project(
                ".cxx",
                TechStack::Android,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R203,
            )
            .marker("build.gradle"),
            CleanupRule::project(
                ".cxx",
                TechStack::Android,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R203,
            )
            .marker("build.gradle.kts"),
            CleanupRule::project(
                "target",
                TechStack::Java,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R041,
            )
            .marker("pom.xml"),
            // IntelliJ's legacy Java compiler output; Maven's target is R041.
            CleanupRule::project(
                "out",
                TechStack::Java,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R201,
            )
            .marker("pom.xml"),
            // iOS
            CleanupRule::project(
                "Pods",
                TechStack::Ios,
                RiskLevel::Caution,
                CleanupCategory::Dependency,
                RuleDescription::R042,
            ),
            CleanupRule::project(
                "DerivedData",
                TechStack::Ios,
                RiskLevel::Safe,
                CleanupCategory::XcodeCache,
                RuleDescription::R043,
            ),
            // Swift Package Manager / Carthage outputs.
            CleanupRule::project(
                ".build",
                TechStack::Ios,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R199,
            )
            .marker("Package.swift"),
            CleanupRule::project(
                ".swiftpm",
                TechStack::Ios,
                RiskLevel::Safe,
                CleanupCategory::ToolCache,
                RuleDescription::R200,
            )
            .marker("Package.swift"),
            CleanupRule::project(
                "Build",
                TechStack::Ios,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R208,
            )
            .marker("Cartfile")
            .parent("Carthage"),
            // Flutter
            CleanupRule::project(
                ".dart_tool",
                TechStack::Flutter,
                RiskLevel::Safe,
                CleanupCategory::ToolCache,
                RuleDescription::R044,
            ),
            CleanupRule::project(
                ".flutter-plugins-dependencies",
                TechStack::Flutter,
                RiskLevel::Safe,
                CleanupCategory::PluginCache,
                RuleDescription::R045,
            ),
            CleanupRule::project(
                "build",
                TechStack::Flutter,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R202,
            )
            .marker("pubspec.yaml"),
            // .NET
            CleanupRule::project(
                "bin",
                TechStack::DotNet,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R046,
            )
            .marker("*.csproj"),
            CleanupRule::project(
                "obj",
                TechStack::DotNet,
                RiskLevel::Safe,
                CleanupCategory::IntermediateOutput,
                RuleDescription::R047,
            )
            .marker("*.csproj"),
            // C/C++
            CleanupRule::project(
                "",
                TechStack::Cpp,
                RiskLevel::Safe,
                CleanupCategory::BuildDir,
                RuleDescription::R048,
            )
            .prefix("cmake-build-"),
            CleanupRule::project(
                "out",
                TechStack::Cpp,
                RiskLevel::Safe,
                CleanupCategory::BuildDir,
                RuleDescription::R049,
            )
            .marker("CMakeLists.txt"),
            CleanupRule::project(
                "zig-cache",
                TechStack::Cpp,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R050,
            )
            .marker("build.zig"),
            CleanupRule::project(
                "zig-out",
                TechStack::Cpp,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R051,
            )
            .marker("build.zig"),
            // Unity
            CleanupRule::project(
                "Library",
                TechStack::Unity,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R052,
            )
            .marker("ProjectSettings/ProjectVersion.txt"),
            CleanupRule::project(
                "Temp",
                TechStack::Unity,
                RiskLevel::Safe,
                CleanupCategory::TempFiles,
                RuleDescription::R053,
            )
            .marker("ProjectSettings/ProjectVersion.txt"),
            CleanupRule::project(
                "Logs",
                TechStack::Unity,
                RiskLevel::Safe,
                CleanupCategory::Logs,
                RuleDescription::R054,
            )
            .marker("ProjectSettings/ProjectVersion.txt"),
            // Godot
            CleanupRule::project(
                ".godot",
                TechStack::Other,
                RiskLevel::Safe,
                CleanupCategory::EditorCache,
                RuleDescription::R055,
            )
            .marker("project.godot"),
            // Terraform
            CleanupRule::project(
                ".terraform",
                TechStack::Infra,
                RiskLevel::Caution,
                CleanupCategory::ProviderCache,
                RuleDescription::R056,
            ),
            // Elixir
            CleanupRule::project(
                "_build",
                TechStack::Other,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R057,
            )
            .marker("mix.exs"),
            CleanupRule::project(
                ".cache",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::ToolCache,
                RuleDescription::R058,
            )
            .marker("package.json")
            .parent("node_modules"),
            CleanupRule::project(
                "deps",
                TechStack::Other,
                RiskLevel::Caution,
                CleanupCategory::Dependency,
                RuleDescription::R059,
            )
            .marker("mix.exs"),
            // --- Package-manager build trees (bun / Yarn Berry / pnpm) ---
            CleanupRule::project(
                ".bun",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::BuildCache,
                RuleDescription::R161,
            ),
            // `.yarn/cache` is already covered by R021 (`cache` + parent `.yarn`);
            // `unplugged` is the other Yarn Berry directory worth listing.
            CleanupRule::project(
                "unplugged",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::Dependencies,
                RuleDescription::R162,
            )
            .parent(".yarn"),
            CleanupRule::project(
                ".pnpm-store",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::DependencyCache,
                RuleDescription::R163,
            ),
            CleanupRule::project(
                ".pnpm",
                TechStack::NodeWeb,
                RiskLevel::Caution,
                CleanupCategory::Dependencies,
                RuleDescription::R164,
            )
            .parent("node_modules"),
            // HarmonyOS (DevEco / Hvigor). Huawei documents .hvigor as a
            // disposable build cache, so it is Safe; oh_modules is restorable
            // with ohpm install.
            CleanupRule::project(
                ".hvigor",
                TechStack::Harmony,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R195,
            )
            .marker("build-profile.json5"),
            CleanupRule::project(
                "oh_modules",
                TechStack::Harmony,
                RiskLevel::Safe,
                CleanupCategory::Dependencies,
                RuleDescription::R196,
            )
            .marker("oh-package.json5"),
            CleanupRule::project(
                "build",
                TechStack::Harmony,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R197,
            )
            .marker("build-profile.json5"),
            // Marked Python outputs must precede the generic `dist`/`out`
            // rules below, otherwise the Caution variants win the first match.
            CleanupRule::project(
                "dist",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R205,
            )
            .marker("pyproject.toml"),
            CleanupRule::project(
                "build",
                TechStack::Python,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R205,
            )
            .marker("pyproject.toml"),
            // Generic build outputs without a marker file: kept at Caution so
            // an arbitrary `out`/`dist` directory is never auto-selected. The
            // earlier marked rules (R015/R049) still win when they match.
            CleanupRule::project(
                "out",
                TechStack::Other,
                RiskLevel::Caution,
                CleanupCategory::BuildOutput,
                RuleDescription::R165,
            ),
            CleanupRule::project(
                "dist",
                TechStack::Other,
                RiskLevel::Caution,
                CleanupCategory::BuildOutput,
                RuleDescription::R166,
            ),
            CleanupRule::project(
                "",
                TechStack::NodeWeb,
                RiskLevel::Safe,
                CleanupCategory::BuildCache,
                RuleDescription::R167,
            )
            .prefix("*.tsbuildinfo"),
            CleanupRule::project(
                ".idea",
                TechStack::Other,
                RiskLevel::Caution,
                CleanupCategory::EditorCache,
                RuleDescription::R168,
            ),
            CleanupRule::project(
                "bin",
                TechStack::Go,
                RiskLevel::Safe,
                CleanupCategory::BuildOutput,
                RuleDescription::R169,
            )
            .marker("go.mod"),
        ]
    });
    RULES.as_slice()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn project_rules_are_name_based_and_never_absolute_system_paths() {
        for rule in project_rules() {
            assert!(!rule.global, "project rules must be project-scoped");
            let rel = rule.relative;
            assert!(
                !Path::new(rel).is_absolute() && !rel.contains(".."),
                "project rule must be a relative name: {rel}"
            );
        }
        // The scanner's protected-path gate is what keeps OS roots out.
        #[cfg(target_os = "macos")]
        for system in ["/System/Library/Caches", "/usr/bin", "/Library/Caches"] {
            assert!(crate::settings::is_protected_system_path(Path::new(system)));
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        for system in ["/usr/bin", "/etc/passwd", "/var/lib/docker"] {
            assert!(crate::settings::is_protected_system_path(Path::new(system)));
        }
        #[cfg(target_os = "windows")]
        assert!(crate::settings::is_protected_system_path(Path::new(
            r"C:\Windows\System32"
        )));
    }

    #[test]
    fn new_project_rules_cover_bun_yarn_pnpm_and_common_outputs() {
        let rules = project_rules();
        for name in [".bun", "unplugged", ".pnpm-store", ".pnpm", ".idea"] {
            assert!(
                rules.iter().any(|r| r.relative == name),
                "missing project rule {name}"
            );
        }
        assert!(
            rules
                .iter()
                .any(|r| r.relative_prefix == Some("*.tsbuildinfo"))
        );
        assert!(rules.iter().any(|r| {
            r.relative == "bin" && r.stack == TechStack::Go && r.requires_marker == Some("go.mod")
        }));
        // Generic marker-free out/dist complements the existing marked rules.
        for name in ["out", "dist"] {
            assert!(
                rules
                    .iter()
                    .any(|r| r.relative == name && r.requires_marker.is_none()),
                "missing generic {name} rule"
            );
        }
    }

    #[test]
    fn build_artifact_rules_cover_all_focus_stacks() {
        let rules = project_rules();
        for stack in [
            TechStack::Rust,
            TechStack::Java,
            TechStack::Kotlin,
            TechStack::Flutter,
            TechStack::NodeWeb,
            TechStack::Android,
            TechStack::Ios,
            TechStack::Harmony,
            TechStack::Php,
            TechStack::Python,
        ] {
            assert!(
                rules.iter().any(|r| r.stack == stack),
                "no project rule for {stack:?}"
            );
        }

        let has = |name: &str, stack: TechStack, marker: &str| {
            rules.iter().any(|r| {
                r.relative == name && r.stack == stack && r.requires_marker == Some(marker)
            })
        };
        assert!(has("target", TechStack::Rust, "Cargo.toml"));
        assert!(has("target", TechStack::Java, "pom.xml"));
        assert!(has("build", TechStack::Kotlin, "settings.gradle.kts"));
        assert!(has("build", TechStack::Flutter, "pubspec.yaml"));
        assert!(has(".hvigor", TechStack::Harmony, "build-profile.json5"));
        assert!(has("oh_modules", TechStack::Harmony, "oh-package.json5"));
        assert!(has(".build", TechStack::Ios, "Package.swift"));
        assert!(has("out", TechStack::Java, "pom.xml"));
        assert!(has(".cxx", TechStack::Android, "build.gradle.kts"));
        assert!(has(".nx", TechStack::NodeWeb, "package.json"));
        assert!(has("dist", TechStack::Python, "pyproject.toml"));
        assert!(has("cache", TechStack::Php, "composer.json"));

        // Marked Python `dist` must be evaluated before the generic Caution
        // `dist` rule, otherwise it can never win the first match.
        let python_dist = rules
            .iter()
            .position(|r| r.relative == "dist" && r.requires_marker == Some("pyproject.toml"))
            .unwrap();
        let generic_dist = rules
            .iter()
            .position(|r| r.relative == "dist" && r.requires_marker.is_none())
            .unwrap();
        assert!(python_dist < generic_dist);
    }
}

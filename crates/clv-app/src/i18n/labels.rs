use clv_core::{
    CleanupBucket, CleanupCategory, Language, RiskLevel, RuleDescription, TechStack,
    localized_text_matches_query, tr,
};
use clv_platform::{ProcessCategory, StartupImpact, StartupKind};

fn localized_label_matches_query(query: &str, label: impl Fn(Language) -> &'static str) -> bool {
    localized_text_matches_query(query, label)
}

pub fn tech_stack_matches_query(stack: TechStack, query: &str) -> bool {
    localized_label_matches_query(query, |lang| tech_stack_label(lang, stack))
}

pub fn process_category_matches_query(category: &ProcessCategory, query: &str) -> bool {
    localized_label_matches_query(query, |lang| process_category_label(lang, category))
}

pub fn risk_label(lang: Language, risk: RiskLevel) -> &'static str {
    match risk {
        RiskLevel::Safe => tr(lang, "安全", "Safe", "安全"),
        RiskLevel::Caution => tr(lang, "建议确认", "Review", "要確認"),
        RiskLevel::Protected => tr(lang, "受保护", "Protected", "保護"),
    }
}

pub fn tech_stack_label(lang: Language, stack: TechStack) -> &'static str {
    match stack {
        TechStack::Rust => "Rust",
        TechStack::NodeWeb => "Node.js / Web",
        TechStack::Android => "Android",
        TechStack::Ios => "iOS",
        TechStack::Flutter => "Flutter",
        TechStack::Kmp => "KMP",
        TechStack::Kotlin => "Kotlin",
        TechStack::Harmony => "HarmonyOS",
        TechStack::Java => "Java",
        TechStack::Python => "Python",
        TechStack::DotNet => ".NET",
        TechStack::Cpp => "C/C++",
        TechStack::Go => "Go",
        TechStack::Ruby => "Ruby",
        TechStack::Php => "PHP",
        TechStack::Unity => "Unity",
        TechStack::Infra => tr(lang, "基础设施", "Infrastructure", "インフラ"),
        TechStack::Agent => tr(lang, "Agent 项目", "Agent Project", "Agent プロジェクト"),
        TechStack::System => tr(lang, "系统缓存", "System Cache", "システムキャッシュ"),
        TechStack::Other => tr(lang, "其他", "Other", "その他"),
    }
}

pub fn startup_impact_label(lang: Language, impact: StartupImpact) -> &'static str {
    match impact {
        StartupImpact::Low => tr(lang, "低", "Low", "低"),
        StartupImpact::Medium => tr(lang, "中", "Medium", "中"),
        StartupImpact::High => tr(lang, "高", "High", "高"),
    }
}

pub fn startup_kind_label(lang: Language, kind: &StartupKind) -> &'static str {
    match kind {
        StartupKind::LoginItem => tr(lang, "登录项", "Login Item", "ログイン項目"),
        StartupKind::LaunchAgent => "LaunchAgent",
        StartupKind::LaunchDaemon => tr(lang, "后台服务", "Launch Daemon", "デーモン"),
        StartupKind::ScheduledTask => tr(lang, "计划任务", "Scheduled Task", "スケジュールタスク"),
        StartupKind::RegistryRun => tr(lang, "注册表启动", "Registry Run", "レジストリ起動"),
        StartupKind::StartupFolder => tr(
            lang,
            "启动文件夹",
            "Startup Folder",
            "スタートアップフォルダ",
        ),
        StartupKind::Service => tr(lang, "系统服务", "System Service", "システムサービス"),
    }
}

pub fn process_category_label(lang: Language, category: &ProcessCategory) -> &'static str {
    match category {
        ProcessCategory::System => tr(lang, "系统", "System", "システム"),
        ProcessCategory::User => tr(lang, "用户", "User", "ユーザー"),
        ProcessCategory::Dev => tr(lang, "开发", "Development", "開発"),
        ProcessCategory::Agent => "Agent",
    }
}

/// Translate scan-item category for display.
pub fn scan_category_label(lang: Language, category: CleanupCategory) -> &'static str {
    use CleanupCategory::*;
    match category {
        CompileCache => tr(lang, "编译缓存", "Compile Cache", "コンパイルキャッシュ"),
        Dependencies => tr(lang, "依赖包", "Dependencies", "依存パッケージ"),
        BuildCache => tr(lang, "构建缓存", "Build Cache", "ビルドキャッシュ"),
        BuildOutput => tr(lang, "构建产物", "Build Output", "ビルド成果物"),
        GlobalCache => tr(lang, "全局缓存", "Global Cache", "グローバルキャッシュ"),
        Toolchain => tr(lang, "工具链", "Toolchain", "ツールチェーン"),
        AgentSession => tr(lang, "Agent 会话", "Agent Session", "Agent セッション"),
        AgentCache => tr(lang, "Agent 缓存", "Agent Cache", "Agent キャッシュ"),
        BuildDir => tr(lang, "构建目录", "Build Directory", "ビルドディレクトリ"),
        BytecodeCache => tr(
            lang,
            "字节码缓存",
            "Bytecode Cache",
            "バイトコードキャッシュ",
        ),
        IntermediateOutput => tr(lang, "中间产物", "Intermediate Output", "中間成果物"),
        XcodeCache => tr(lang, "Xcode 缓存", "Xcode Cache", "Xcode キャッシュ"),
        TestCache => tr(lang, "测试缓存", "Test Cache", "テストキャッシュ"),
        ToolCache => tr(lang, "工具缓存", "Tool Cache", "ツールキャッシュ"),
        TestOutput => tr(lang, "测试产物", "Test Output", "テスト成果物"),
        LintCache => tr(lang, "Lint 缓存", "Lint Cache", "Lint キャッシュ"),
        TypeCheckCache => tr(
            lang,
            "类型检查缓存",
            "Type-check Cache",
            "型チェックキャッシュ",
        ),
        GradleCache => tr(lang, "Gradle 缓存", "Gradle Cache", "Gradle キャッシュ"),
        PluginCache => tr(lang, "插件缓存", "Plugin Cache", "プラグインキャッシュ"),
        EditorCache => tr(lang, "编辑器缓存", "Editor Cache", "エディタキャッシュ"),
        TempFiles => tr(lang, "临时文件", "Temp Files", "一時ファイル"),
        Logs => tr(lang, "日志", "Logs", "ログ"),
        Dependency => tr(lang, "依赖", "Dependencies", "依存"),
        DependencyCache => tr(lang, "依赖缓存", "Dependency Cache", "依存キャッシュ"),
        SystemTemp => tr(lang, "系统临时", "System Temp", "システム一時"),
        VirtualEnv => tr(lang, "虚拟环境", "Virtual Env", "仮想環境"),
        TestEnv => tr(lang, "测试环境", "Test Env", "テスト環境"),
        ProviderCache => tr(
            lang,
            "Provider 缓存",
            "Provider Cache",
            "Provider キャッシュ",
        ),
        SystemAppCache => tr(
            lang,
            "应用缓存（系统级）",
            "App Cache (System)",
            "アプリキャッシュ（システム）",
        ),
        BrowserCache => tr(lang, "浏览器缓存", "Browser Cache", "ブラウザキャッシュ"),
        ExpensiveCache => tr(
            lang,
            "重建代价高",
            "Costly to Rebuild",
            "再構築に時間がかかる",
        ),
        AppBinary => tr(lang, "应用本体", "App Bundle", "アプリ本体"),
        AppSupport => tr(lang, "配置与数据", "App Data", "設定とデータ"),
        AppCache => tr(lang, "应用缓存", "App Cache", "アプリキャッシュ"),
        AppPreference => tr(lang, "偏好设置", "App Preferences", "環境設定"),
        AppContainer => tr(lang, "应用容器", "App Container", "アプリコンテナ"),
        AppGroupContainer => tr(lang, "组容器", "Group Container", "グループコンテナ"),
        AppSavedState => tr(lang, "窗口状态", "Saved State", "ウィンドウ状態"),
        AppWebData => tr(lang, "网页数据", "App Web Data", "ウェブデータ"),
        AppLaunchItem => tr(lang, "启动项", "Launch Item", "起動項目"),
        AppLog => tr(lang, "应用日志", "App Logs", "アプリログ"),
        StrayExecutable => tr(lang, "失效链接", "Broken Link", "無効リンク"),
        OrphanResidue => tr(lang, "游离残留", "Orphan Residue", "孤立残留"),
        RegistryLeftover => tr(lang, "注册表残留", "Registry Residue", "レジストリ残留"),
        AppShortcut => tr(lang, "快捷方式", "Shortcut", "ショートカット"),
        InstallerCache => tr(
            lang,
            "安装包缓存",
            "Installer Cache",
            "インストーラー キャッシュ",
        ),
        SystemAdvisor => tr(
            lang,
            "系统盘提示",
            "System Advisory",
            "システムに関するヒント",
        ),
        AnalysisItem => tr(lang, "空间分析目录", "Analysis Folder", "分析フォルダ"),
    }
}

pub fn rule_description_label(lang: Language, description: RuleDescription) -> &'static str {
    description.text(lang)
}

pub fn rule_impact_label(lang: Language, description: RuleDescription) -> Option<&'static str> {
    description.impact(lang)
}

pub fn cleanup_bucket_label(lang: Language, bucket: CleanupBucket) -> &'static str {
    match bucket {
        CleanupBucket::ProjectBuildCache => tr(
            lang,
            "项目构建缓存",
            "Project Build Cache",
            "ビルドキャッシュ",
        ),
        CleanupBucket::SharedToolCache => {
            tr(lang, "共享下载缓存", "Shared Downloads", "共有ダウンロード")
        }
        CleanupBucket::DevEnvironment => tr(lang, "开发环境", "Dev Environment", "開発環境"),
        CleanupBucket::AiGenerated => tr(lang, "AI 工具数据", "AI Tool Data", "AI ツールデータ"),
        CleanupBucket::SystemCache => tr(lang, "系统缓存", "System Caches", "システムキャッシュ"),
        CleanupBucket::OrphanResidue => {
            tr(lang, "卸载残留", "App Leftovers", "アンインストール残骸")
        }
        CleanupBucket::InstallerCache => tr(
            lang,
            "安装包缓存",
            "Installer Cache",
            "インストーラー キャッシュ",
        ),
        CleanupBucket::AppResidue => tr(lang, "应用残留", "App Residue", "アプリ残留"),
        CleanupBucket::Analysis => tr(lang, "空间分析", "Space Analysis", "スペース分析"),
    }
}

/// One-line "what happens if I clean this" hint shown above the list when a
/// source scope is active. Category names alone cannot tell a C-end user
/// whether a cleanup is cheap to reverse.
pub fn cleanup_scope_hint(lang: Language, bucket: CleanupBucket) -> &'static str {
    match bucket {
        CleanupBucket::ProjectBuildCache => tr(
            lang,
            "项目内的编译与构建中间文件，下次构建会自动重新生成",
            "Build artifacts inside your projects — regenerated on the next build",
            "プロジェクト内のビルド成果物。次回ビルドで再生成されます",
        ),
        CleanupBucket::SharedToolCache => tr(
            lang,
            "npm / Cargo 等工具的共享下载缓存，清理后需要重新下载",
            "Shared npm / Cargo download caches — re-downloaded when needed",
            "npm / Cargo などの共有キャッシュ。削除後は再ダウンロードが必要です",
        ),
        CleanupBucket::DevEnvironment => tr(
            lang,
            "虚拟环境与工具链，清理后需要重新安装或重新配置",
            "Virtual environments and toolchains — reinstall or reconfigure after cleanup",
            "仮想環境・ツールチェーン。削除後は再インストール・再設定が必要です",
        ),
        CleanupBucket::AiGenerated => tr(
            lang,
            "AI 编码工具的会话与缓存，清理后这些工具的对话记录可能无法恢复",
            "AI coding tool sessions and caches — each tool's own transcripts may not survive",
            "AI ツールのセッションとキャッシュ。ツール側の対話記録は残らない場合があります",
        ),
        CleanupBucket::SystemCache => tr(
            lang,
            "应用与浏览器的缓存目录，部分缓存重建耗时较长",
            "App and browser cache folders — some are expensive to rebuild",
            "アプリ／ブラウザのキャッシュ。再構築に時間がかかるものがあります",
        ),
        CleanupBucket::OrphanResidue => tr(
            lang,
            "应用卸载后遗留的数据目录，确认不再需要即可清理",
            "Data left behind by uninstalled apps — clean once you no longer need it",
            "アンインストール済みアプリの残存データ。不要なら削除できます",
        ),
        CleanupBucket::InstallerCache => tr(
            lang,
            "Windows Installer 缓存的安装包，没有任何已安装产品或补丁引用它们；清理后修复/卸载可能需要原始安装介质",
            "Cached Windows Installer packages nothing references — a later repair or uninstall may need the original media",
            "Windows Installer キャッシュのうち、どの製品・パッチからも参照されていないパッケージ。後で修復・アンインストールに元のメディアが必要になる場合があります",
        ),
        CleanupBucket::AppResidue => tr(
            lang,
            "以应用为中心识别的本体与关联残留",
            "App-centric bundles and related residue",
            "アプリ単位で検出した本体と関連残留",
        ),
        CleanupBucket::Analysis => tr(
            lang,
            "从空间分析中手动选中的目录，删除后可在回收区恢复",
            "Folders picked in Space Analysis — restorable from the recovery area",
            "スペース分析で選択したフォルダ。削除後は復元領域から復元できます",
        ),
    }
}

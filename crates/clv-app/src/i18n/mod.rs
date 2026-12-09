//! Application UI internationalization (zh / en / ja).

mod labels;

pub use labels::*;

use clv_core::{AppSettings, CleanupReport, Language, format_bytes, resolve_language, tr};

use crate::app::state::AppPage;

#[derive(Debug, Clone, Copy)]
pub struct I18n {
    pub lang: Language,
}

/// The status bar rounds each category before summing, so a combined total can
/// differ from the sum of its parts by 0.1 GB. Present it as approximate.
fn approx_bytes(lang: Language, bytes: u64) -> String {
    let size = format_bytes(bytes);
    // An empty selection should read "0 B", not "~0 B".
    if bytes == 0 {
        return size;
    }
    match lang {
        Language::Zh => format!("约 {size}"),
        Language::En => format!("~{size}"),
        Language::Ja => format!("約 {size}"),
    }
}

impl I18n {
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            lang: resolve_language(settings.language),
        }
    }

    pub fn t(&self, zh: &'static str, en: &'static str, ja: &'static str) -> &'static str {
        tr(self.lang, zh, en, ja)
    }

    // ── Navigation & pages ───────────────────────────────────────────────

    pub fn nav_home(&self) -> &'static str {
        self.t("首页", "Home", "ホーム")
    }

    pub fn nav_cleanup(&self) -> &'static str {
        self.t("清理", "Clean", "クリーン")
    }

    pub fn nav_agent(&self) -> &'static str {
        "Agent"
    }

    pub fn nav_startup(&self) -> &'static str {
        self.t("启动", "Startup", "起動")
    }

    pub fn nav_process(&self) -> &'static str {
        self.t("进程", "Process", "プロセス")
    }

    pub fn nav_settings(&self) -> &'static str {
        self.t("设置", "Settings", "設定")
    }

    pub fn page_title(&self, page: AppPage) -> &'static str {
        match page {
            AppPage::Dashboard => self.t("首页", "Home", "ホーム"),
            AppPage::Cleanup => self.t("智能清理", "Smart Cleanup", "スマートクリーン"),
            AppPage::Agent => self.t("Agent 项目", "Agent Projects", "Agent プロジェクト"),
            AppPage::Startup => self.t("启动项管理", "Startup Items", "起動項目"),
            AppPage::Process => self.t("进程管理", "Processes", "プロセス管理"),
            AppPage::LargeFiles => self.t("大文件", "Large Files", "大容量ファイル"),
            AppPage::Apps => self.t("应用清理", "App Cleanup", "アプリクリーンアップ"),
            AppPage::Settings => self.t("设置", "Settings", "設定"),
            AppPage::Onboarding => self.t("欢迎", "Welcome", "ようこそ"),
        }
    }

    // ── Common actions ───────────────────────────────────────────────────

    pub fn open_location(&self) -> &'static str {
        self.t("打开位置", "Open Location", "場所を開く")
    }

    pub fn copy_path(&self) -> &'static str {
        self.t("复制路径", "Copy Path", "パスをコピー")
    }

    pub fn details(&self) -> &'static str {
        self.t("详情", "Details", "詳細")
    }

    pub fn detail_full_path(&self) -> &'static str {
        self.t("完整路径", "Full path", "フルパス")
    }

    pub fn detail_rule_desc(&self) -> &'static str {
        self.t("规则说明", "Why it was found", "検出理由")
    }

    pub fn detail_last_modified(&self) -> &'static str {
        self.t("最后修改", "Last modified", "最終更新")
    }

    pub fn refresh(&self) -> &'static str {
        self.t("刷新", "Refresh", "更新")
    }

    pub fn back(&self) -> &'static str {
        self.t("上一步", "Back", "戻る")
    }

    pub fn next(&self) -> &'static str {
        self.t("下一步", "Next", "次へ")
    }

    pub fn select_all(&self) -> &'static str {
        self.t("全选", "Select All", "すべて選択")
    }

    pub fn deselect_all(&self) -> &'static str {
        self.t("取消全选", "Deselect All", "選択解除")
    }

    pub fn kill_process(&self) -> &'static str {
        self.t("结束", "End", "終了")
    }

    pub fn save(&self) -> &'static str {
        self.t("保存", "Save", "保存")
    }

    pub fn unknown(&self) -> &'static str {
        self.t("未知", "Unknown", "不明")
    }

    // ── Settings ───────────────────────────────────────────────────────

    pub fn settings_title(&self) -> &'static str {
        self.t("设置", "Settings", "設定")
    }

    pub fn settings_subtitle(&self) -> &'static str {
        self.t(
            "个性化扫描与清理行为",
            "Customize scan and cleanup behavior",
            "スキャンとクリーンの動作をカスタマイズ",
        )
    }

    pub fn settings_tab_general(&self) -> &'static str {
        self.t("通用", "General", "一般")
    }

    pub fn settings_tab_scan(&self) -> &'static str {
        self.t("扫描范围", "Scan Scope", "スキャン範囲")
    }

    pub fn settings_tab_rules(&self) -> &'static str {
        self.t("规则", "Rules", "ルール")
    }

    pub fn settings_tab_advanced(&self) -> &'static str {
        self.t("高级", "Advanced", "詳細")
    }

    pub fn settings_tab_about(&self) -> &'static str {
        self.t("关于", "About", "情報")
    }

    pub fn language_section_title(&self) -> &'static str {
        self.t("界面语言", "Language", "表示言語")
    }

    pub fn language_section_desc(&self) -> &'static str {
        self.t(
            "默认跟随系统，也可手动选择",
            "Follow system by default, or choose manually",
            "既定はシステムに従い、手動選択も可能",
        )
    }

    pub fn language_system(&self) -> &'static str {
        self.t("跟随系统", "System", "システム")
    }

    pub fn language_zh(&self) -> &'static str {
        "中文"
    }

    pub fn language_en(&self) -> &'static str {
        "English"
    }

    pub fn language_ja(&self) -> &'static str {
        "日本語"
    }

    pub fn theme_section_title(&self) -> &'static str {
        self.t("界面主题", "Appearance", "テーマ")
    }

    pub fn theme_section_desc(&self) -> &'static str {
        self.t(
            "选择你喜欢的视觉风格，立即生效",
            "Pick a visual style — changes apply instantly",
            "好みのスタイルを選択 — すぐに反映",
        )
    }

    pub fn theme_defender_name(&self) -> &'static str {
        self.t("守护蓝", "Defender Blue", "ディフェンダーブルー")
    }

    pub fn theme_defender_desc(&self) -> &'static str {
        self.t(
            "专业安全软件风格，沉稳可靠",
            "Professional security aesthetic — calm and reliable",
            "プロのセキュリティ風 — 落ち着いた信頼感",
        )
    }

    pub fn theme_blossom_name(&self) -> &'static str {
        self.t("樱花粉", "Cherry Blossom", "桜ピンク")
    }

    pub fn theme_blossom_desc(&self) -> &'static str {
        self.t(
            "清透樱花粉与薰衣草，明快不沉闷",
            "Airy cherry blossom and lavender — light and fresh",
            "桜ピンクとラベンダー — 明るく軽やか",
        )
    }

    pub fn theme_neon_name(&self) -> &'static str {
        self.t("霓虹活力", "Neon Pulse", "ネオンパルス")
    }

    pub fn theme_neon_desc(&self) -> &'static str {
        self.t(
            "电光青紫，年轻潮流感十足",
            "Electric cyan and purple — bold youth energy",
            "シアンとパープル — 若々しいエネルギー",
        )
    }

    pub fn theme_aurora_name(&self) -> &'static str {
        self.t("极光薄荷", "Aurora Mint", "オーロラミント")
    }

    pub fn theme_aurora_desc(&self) -> &'static str {
        self.t(
            "明亮薄荷与天蓝，通透清爽",
            "Bright mint and sky blue — crisp and refreshing",
            "明るいミントとスカイブルー — すっきり爽やか",
        )
    }

    pub fn theme_fluent_name(&self) -> &'static str {
        self.t("Fluent 蓝", "Fluent Blue", "Fluentブルー")
    }

    pub fn theme_fluent_desc(&self) -> &'static str {
        self.t(
            "中性灰与 Windows 系统蓝，办公场景沉稳不花哨",
            "Neutral grays with the Windows system blue — calm for the office",
            "ニュートラルグレーと Windows のシステムブルー — オフィス向きの落ち着き",
        )
    }

    pub fn theme_system_name(&self) -> &'static str {
        self.t("跟随系统", "Follow system", "システムに従う")
    }

    pub fn theme_system_desc(&self) -> &'static str {
        self.t(
            "自动匹配系统的深浅色设置",
            "Match the system light/dark setting automatically",
            "システムのライト/ダーク設定に自動で合わせる",
        )
    }

    /// "跟随系统"选项当前解析到的皮肤名，例如"当前：守护蓝"。
    pub fn theme_system_effective(&self, skin_label: &str) -> String {
        match self.lang {
            Language::Zh => format!("当前：{skin_label}"),
            Language::En => format!("Current: {skin_label}"),
            Language::Ja => format!("現在：{skin_label}"),
        }
    }

    pub fn theme_label(&self, theme: clv_core::ThemePreference) -> &'static str {
        match theme {
            clv_core::ThemePreference::System => self.theme_system_name(),
            clv_core::ThemePreference::Defender => self.theme_defender_name(),
            clv_core::ThemePreference::Blossom => self.theme_blossom_name(),
            clv_core::ThemePreference::Neon => self.theme_neon_name(),
            clv_core::ThemePreference::Aurora => self.theme_aurora_name(),
            clv_core::ThemePreference::Fluent => self.theme_fluent_name(),
        }
    }

    pub fn theme_desc(&self, theme: clv_core::ThemePreference) -> &'static str {
        match theme {
            clv_core::ThemePreference::System => self.theme_system_desc(),
            clv_core::ThemePreference::Defender => self.theme_defender_desc(),
            clv_core::ThemePreference::Blossom => self.theme_blossom_desc(),
            clv_core::ThemePreference::Neon => self.theme_neon_desc(),
            clv_core::ThemePreference::Aurora => self.theme_aurora_desc(),
            clv_core::ThemePreference::Fluent => self.theme_fluent_desc(),
        }
    }

    pub fn expert_mode_label(&self) -> &'static str {
        self.t("专家模式", "Expert Mode", "エキスパートモード")
    }

    pub fn expert_mode_desc(&self) -> &'static str {
        self.t(
            "显示完整路径、受保护项与更多可清理项",
            "Show full paths, protected items, and more cleanable targets",
            "フルパス・保護項目・追加の削除対象を表示",
        )
    }

    pub fn soft_delete_label(&self) -> &'static str {
        self.t("软删除", "Soft Delete", "ソフト削除")
    }

    pub fn soft_delete_desc(&self, days: u32) -> String {
        match self.lang {
            Language::Zh => format!("清理的文件移入回收区，{days} 天后自动清除"),
            Language::En => format!("Moved to the recovery area and auto-purged after {days} days"),
            Language::Ja => format!("復元エリアに移動し、{days} 日後に自動削除"),
        }
    }

    pub fn agent_heuristics_label(&self) -> &'static str {
        self.t(
            "Agent 项目识别",
            "Agent Project Detection",
            "Agent プロジェクト検出",
        )
    }

    pub fn agent_heuristics_desc(&self) -> &'static str {
        self.t(
            "按目录名与 Agent 标记识别残留项目",
            "Detect leftovers by directory name and agent markers",
            "ディレクトリ名とマーカーで残留プロジェクトを検出",
        )
    }

    pub fn scan_paths_title(&self) -> &'static str {
        self.t("扫描目录", "Scan Directories", "スキャン対象")
    }

    pub fn scan_paths_desc(&self) -> &'static str {
        self.t(
            "每行一个路径，保存后下次扫描生效",
            "One path per line; takes effect on next scan",
            "1 行に 1 パス。保存後、次回スキャンから有効",
        )
    }

    pub fn scan_paths_placeholder(&self) -> &'static str {
        self.t(
            "每行一个目录路径，支持 ~/Projects",
            "One directory per line, ~/Projects supported",
            "1 行に 1 ディレクトリ。~/Projects 可",
        )
    }

    pub fn save_scan_paths(&self) -> &'static str {
        self.t("保存扫描目录", "Save Scan Paths", "スキャン対象を保存")
    }

    pub fn scan_paths_hint(&self) -> &'static str {
        self.t(
            "留空行会被忽略；支持 ~/ 展开",
            "Blank lines are ignored; ~ expands to home",
            "空行は無視。~ はホームに展開",
        )
    }

    pub fn supported_stacks_title(&self) -> &'static str {
        self.t(
            "支持清理的技术栈",
            "Supported Tech Stacks",
            "対応技術スタック",
        )
    }

    pub fn supported_stacks_list(&self) -> &'static str {
        self.t(
            "Rust · Node.js/Web · Android · iOS · Flutter · KMP · Java · Python · .NET · C/C++ · Go · Ruby · PHP · Unity · Terraform（含项目构建缓存、依赖包、Agent 会话与系统缓存等常见目录）",
            "Rust · Node.js/Web · Android · iOS · Flutter · KMP · Java · Python · .NET · C/C++ · Go · Ruby · PHP · Unity · Terraform — including project build caches, dependency folders, Agent sessions and common system caches",
            "Rust · Node.js/Web · Android · iOS · Flutter · KMP · Java · Python · .NET · C/C++ · Go · Ruby · PHP · Unity · Terraform（プロジェクトのビルドキャッシュ、依存パッケージ、Agent セッション、一般的なシステムキャッシュなどを含む）",
        )
    }

    pub fn app_version(&self) -> String {
        format!("CLV3000 Plus v{}", env!("CARGO_PKG_VERSION"))
    }

    // ── Dashboard ────────────────────────────────────────────────────────

    pub fn scan_now(&self) -> &'static str {
        self.t("立即体检", "Scan Now", "今すぐ診断")
    }

    pub fn scanning_health(&self) -> &'static str {
        self.t("体检中…", "Scanning…", "診断中…")
    }

    pub fn health_score_label(&self) -> &'static str {
        self.t("清爽分", "Health Score", "快適スコア")
    }

    pub fn hero_last_scan(&self, time: &str) -> String {
        match self.lang {
            Language::Zh => format!("上次扫描 {time}"),
            Language::En => format!("Last scan {time}"),
            Language::Ja => format!("前回スキャン {time}"),
        }
    }

    pub fn hero_protection_idle(&self) -> &'static str {
        self.t("安全清理已开启", "Safe cleanup is on", "安全クリーンは有効")
    }

    pub fn hero_not_scanned(&self) -> &'static str {
        self.t("尚未扫描", "Not scanned yet", "未スキャン")
    }

    pub fn hero_title(&self) -> &'static str {
        self.t("让电脑保持轻快", "Keep Your PC Light", "PC を快適に")
    }

    pub fn hero_subtitle_soft(&self) -> &'static str {
        self.t(
            "智能找出 Agent 试验项目与开发缓存，一键移入回收区",
            "Find agent trial projects and dev caches; move them to the recycle area",
            "Agent 試験プロジェクトと開発キャッシュを検出し、復元エリアへ移動",
        )
    }

    pub fn hero_subtitle_permanent(&self) -> &'static str {
        self.t(
            "智能找出 Agent 试验项目与开发缓存，一键释放空间",
            "Find agent trial projects and dev caches, free space in one click",
            "Agent 試験プロジェクトと開発キャッシュを検出し、ワンクリックで解放",
        )
    }

    pub fn hero_subtitle_dry_run(&self) -> &'static str {
        self.t(
            "智能找出 Agent 试验项目与开发缓存，先试运行确认",
            "Find agent trial projects and dev caches, preview before cleaning",
            "Agent 試験プロジェクトと開発キャッシュを検出し、まず試運転で確認",
        )
    }

    pub fn hero_scan_hint(&self) -> &'static str {
        self.t(
            "极速扫描，可继续操作其他功能",
            "Fast scan — keep using the app",
            "高速スキャン — 他の機能も利用可能",
        )
    }

    pub fn disk_usage(&self) -> &'static str {
        self.t("磁盘使用", "Disk Usage", "ディスク使用量")
    }

    pub fn reclaimable_space(&self) -> &'static str {
        self.t("安全可清理", "Safe to clean", "安全に削除可能")
    }

    pub fn cleanable_items_count(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("{count} 个可清理项"),
            Language::En => format!("{count} cleanable item(s)"),
            Language::Ja => format!("{count} 件削除可能"),
        }
    }

    /// Secondary line on the dashboard tile: the amount deliberately kept out
    /// of the primary "safe" number.
    pub fn caution_reclaimable_hint(&self, bytes: &str, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {bytes} · {count} 项需确认"),
            Language::En => format!("+{bytes} · {count} need review"),
            Language::Ja => format!("別に {bytes} · {count} 件要確認"),
        }
    }

    pub fn caution_reclaimable_none(&self) -> &'static str {
        self.t(
            "没有需要确认的项目",
            "Nothing needs review",
            "要確認の項目はありません",
        )
    }

    pub fn needs_review(&self) -> &'static str {
        self.t("需确认", "Needs review", "要確認")
    }

    pub fn safe_reclaimable_legend(&self, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("安全可清理 {bytes}"),
            Language::En => format!("Safe to clean {bytes}"),
            Language::Ja => format!("安全に削除可能 {bytes}"),
        }
    }

    pub fn caution_legend(&self, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("需确认 {bytes}"),
            Language::En => format!("Needs review {bytes}"),
            Language::Ja => format!("要確認 {bytes}"),
        }
    }

    pub fn agent_projects_tile(&self) -> &'static str {
        self.t("Agent 项目", "Agent Projects", "Agent プロジェクト")
    }

    pub fn approx_size(&self, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("约 {size}"),
            Language::En => format!("~{size}"),
            Language::Ja => format!("約 {size}"),
        }
    }

    pub fn startup_items(&self) -> &'static str {
        self.t("启动项", "Startup Items", "起動項目")
    }

    pub fn manage_startup(&self) -> &'static str {
        self.t("管理开机启动", "Manage login items", "ログイン時起動を管理")
    }

    pub fn system_status(&self) -> &'static str {
        self.t("系统状态", "System Status", "システム状態")
    }

    pub fn disk_usage_metric(&self) -> &'static str {
        self.t("磁盘占用", "Disk Used", "ディスク使用率")
    }

    pub fn optimizable_space(&self) -> &'static str {
        self.t("可优化空间", "Optimizable Space", "最適化可能")
    }

    pub fn free_space(&self, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("可用空间 {size}"),
            Language::En => format!("{size} free"),
            Language::Ja => format!("空き {size}"),
        }
    }

    pub fn expert_mode_short(&self) -> &'static str {
        self.t("专家模式", "Expert", "エキスパート")
    }

    pub fn simple_mode_short(&self) -> &'static str {
        self.t("简单模式", "Simple", "シンプル")
    }

    pub fn protection_features_title(&self) -> &'static str {
        self.t("全方位守护", "All-round Protection", "総合保護")
    }

    pub fn feature_agent_detect(&self) -> &'static str {
        self.t(
            "识别 Claude / Cursor / Codex / Trae / OpenCode 等 Agent 试验项目",
            "Detect agent trial projects (Claude, Cursor, Codex, Trae, OpenCode, …)",
            "Claude / Cursor / Codex / Trae / OpenCode 等の Agent 試験プロジェクトを検出",
        )
    }

    pub fn feature_safe_cleanup(&self) -> &'static str {
        self.t(
            "安全清理多技术栈构建产物与依赖缓存",
            "Safely clean build artifacts and dependency caches",
            "複数スタックのビルド成果物と依存キャッシュを安全に削除",
        )
    }

    pub fn feature_startup(&self) -> &'static str {
        self.t(
            "管理登录启动项，减轻开机负担",
            "Manage login startup items",
            "ログイン起動項目を管理し、起動負荷を軽減",
        )
    }

    pub fn feature_process(&self) -> &'static str {
        self.t(
            "查看高占用进程，一键释放系统资源",
            "View heavy processes and free resources",
            "高負荷プロセスを表示し、リソースを解放",
        )
    }

    // ── Cleanup history ────────────────────────────────────────────────

    pub fn cleanup_history_title(&self) -> &'static str {
        self.t("清理趋势", "Cleanup Trend", "削除トレンド")
    }

    pub fn no_cleanup_history(&self) -> String {
        match self.lang {
            Language::Zh => "尚无清理记录".to_string(),
            Language::En => "No cleanup history yet".to_string(),
            Language::Ja => "削除履歴なし".to_string(),
        }
    }

    pub fn history_summary(
        &self,
        freed_7d: &str,
        pending: Option<&str>,
        cleanups: usize,
    ) -> String {
        match (self.lang, pending) {
            (Language::Zh, Some(pending)) => {
                format!("过去 7 天已清理 {freed_7d}（待释放 {pending}），共 {cleanups} 次")
            }
            (Language::Zh, None) => format!("过去 7 天已清理 {freed_7d}，共 {cleanups} 次"),
            (Language::En, Some(pending)) => format!(
                "Cleaned {freed_7d} in the last 7 days ({pending} pending), {cleanups} run(s)"
            ),
            (Language::En, None) => {
                format!("Cleaned {freed_7d} in the last 7 days, {cleanups} run(s)")
            }
            (Language::Ja, Some(pending)) => {
                format!("過去 7 日で {freed_7d} を削除（{pending} 解放待ち）、{cleanups} 回")
            }
            (Language::Ja, None) => format!("過去 7 日で {freed_7d} を削除、{cleanups} 回"),
        }
    }

    // ── Recycle area (soft delete) ───────────────────────────────────────

    pub fn pending_release_title(&self) -> &'static str {
        self.t("待释放空间", "Pending Release", "解放待ちの容量")
    }

    pub fn pending_release_desc(&self, size: &str, count: usize) -> String {
        match self.lang {
            Language::Zh => format!(
                "回收区仍有 {size}（{count} 项）。永久删除后，这部分空间才会真正归还给系统。"
            ),
            Language::En => format!(
                "{size} ({count} item(s)) is still in the recovery area. The space returns to the system only after a permanent delete."
            ),
            Language::Ja => format!(
                "復元エリアに {size}（{count} 件）残っています。完全削除して初めて容量がシステムに戻ります。"
            ),
        }
    }

    pub fn pending_release_path(&self, path: &str) -> String {
        match self.lang {
            Language::Zh => format!("回收区位置：{path}"),
            Language::En => format!("Recovery area: {path}"),
            Language::Ja => format!("復元エリアの場所：{path}"),
        }
    }

    /// 回收区的心智说明：强调这是应用自管的独立区域，不是系统回收站。
    /// 只在回收区卡片里展示一次，不散落到各处按钮/通知。
    pub fn recycle_area_explainer(&self) -> &'static str {
        self.t(
            "已清理的项目会移入应用管理的回收区（独立于 Windows 回收站），可随时恢复或彻底清除。",
            "Cleaned items move into the app-managed recovery area (separate from the Windows Recycle Bin). Restore or purge them anytime.",
            "クリーンアップした項目はアプリ管理の復元エリア（Windows のごみ箱とは別）に移動されます。いつでも復元または完全に削除できます。",
        )
    }

    pub fn purge_now(&self) -> &'static str {
        self.t("立即永久释放", "Delete Permanently", "完全削除")
    }

    pub fn open_trash_folder(&self) -> &'static str {
        self.t("打开回收区", "Open Recovery Area", "復元エリアを開く")
    }

    pub fn purge_confirm_title(&self) -> &'static str {
        self.t(
            "永久删除回收区内容？",
            "Delete the recovery area permanently?",
            "復元エリアの内容を完全削除しますか？",
        )
    }

    pub fn purge_confirm_body(&self, size: &str, count: usize) -> String {
        match self.lang {
            Language::Zh => {
                format!("将永久删除 {count} 项（{size}），删除后无法恢复。确定继续吗？")
            }
            Language::En => format!(
                "This permanently deletes {count} item(s) ({size}) and cannot be undone. Continue?"
            ),
            Language::Ja => {
                format!("{count} 件（{size}）を完全削除します。元に戻せません。続行しますか？")
            }
        }
    }

    pub fn purge_in_progress(&self) -> &'static str {
        self.t("正在永久删除…", "Deleting permanently…", "完全削除中…")
    }

    pub fn purge_done(&self, size: &str, removed: usize) -> String {
        match self.lang {
            Language::Zh => format!("已永久删除 {removed} 项，实际释放 {size}"),
            Language::En => format!("Permanently deleted {removed} item(s), {size} actually freed"),
            Language::Ja => format!("{removed} 件を完全削除し、{size} を実際に解放しました"),
        }
    }

    pub fn purge_done_notification(&self, size: &str, remaining: usize) -> String {
        match (self.lang, remaining) {
            (_, 0) => match self.lang {
                Language::Zh => format!("回收区已清空，实际释放 {size}"),
                Language::En => format!("Recovery area emptied, {size} actually freed"),
                Language::Ja => format!("復元エリアを空にしました。{size} を実際に解放"),
            },
            (_, count) => match self.lang {
                Language::Zh => format!("已释放 {size}，另有 {count} 项因权限未能删除"),
                Language::En => {
                    format!("Freed {size}; {count} item(s) could not be deleted due to permissions")
                }
                Language::Ja => {
                    format!("{size} を解放しました。{count} 件は権限の問題で削除できませんでした")
                }
            },
        }
    }

    pub fn purge_failed(&self, err: &str) -> String {
        match self.lang {
            Language::Zh => format!("永久删除失败：{err}"),
            Language::En => format!("Permanent delete failed: {err}"),
            Language::Ja => format!("完全削除に失敗しました：{err}"),
        }
    }

    /// Purge succeeded on every mounted volume, but some areas were skipped
    /// because their volume is unplugged. Never say "emptied" in this case.
    pub fn purge_done_unavailable(&self, size: &str, removed: usize, volumes: &str) -> String {
        match self.lang {
            Language::Zh => {
                format!("已永久删除 {removed} 项，实际释放 {size}；{volumes} 未挂载，本次未清理")
            }
            Language::En => format!(
                "Permanently deleted {removed} item(s), {size} actually freed; {volumes} is not mounted and was not cleaned"
            ),
            Language::Ja => format!(
                "{removed} 件を完全削除し、{size} を実際に解放しました。{volumes} はマウントされていないため今回は未処理です"
            ),
        }
    }

    pub fn purge_done_unavailable_notification(
        &self,
        size: &str,
        remaining: usize,
        volumes: &str,
    ) -> String {
        match self.lang {
            Language::Zh => format!(
                "已释放 {size}，另有 {remaining} 项仍在回收区；{volumes} 未挂载，接回后可继续清理"
            ),
            Language::En => format!(
                "Freed {size}; {remaining} item(s) remain in recovery areas; {volumes} is not mounted, reconnect it to finish"
            ),
            Language::Ja => format!(
                "{size} を解放しました。復元エリアには {remaining} 件が残っています。{volumes} がマウントされていないため、再接続後に処理してください"
            ),
        }
    }

    // ── Weekly checkup reminder ──────────────────────────────────────────

    pub fn weekly_checkup_label(&self) -> &'static str {
        self.t(
            "每周体检提醒",
            "Weekly checkup reminder",
            "毎週の診断リマインダー",
        )
    }

    pub fn weekly_checkup_desc(&self) -> &'static str {
        self.t(
            "距离上次体检满 7 天时，在首页显示提醒（不会自动扫描）。",
            "Show a reminder on the dashboard once 7 days have passed since the last scan (no automatic scan).",
            "前回の診断から 7 日経過するとダッシュボードに通知します（自動スキャンは行いません）。",
        )
    }

    // ── Launch at startup ────────────────────────────────────────────────

    pub fn self_startup_label(&self) -> &'static str {
        self.t("开机自启动", "Launch at Startup", "起動時に自動起動")
    }

    pub fn self_startup_desc(&self) -> &'static str {
        self.t(
            "开机/登录后在后台启动，最小化到系统托盘。",
            "Start in the background after boot/login and stay minimized in the system tray.",
            "起動・ログイン後にバックグラウンドで起動し、システムトレイに最小化します。",
        )
    }

    pub fn self_startup_failed(&self, detail: &str) -> String {
        match self.lang {
            Language::Zh => format!("设置开机自启失败：{detail}"),
            Language::En => format!("Failed to set launch at startup: {detail}"),
            Language::Ja => format!("自動起動の設定に失敗しました：{detail}"),
        }
    }

    pub fn weekly_checkup_reminder(&self, days: i64) -> String {
        match self.lang {
            Language::Zh => format!("距上次体检已 {days} 天，建议现在扫描一次。"),
            Language::En => {
                format!(
                    "It has been {days} days since the last checkup. A quick scan is recommended."
                )
            }
            Language::Ja => {
                format!("前回の診断から {days} 日経過しました。そろそろスキャンをおすすめします。")
            }
        }
    }

    pub fn dismiss(&self) -> &'static str {
        self.t("稍后提醒", "Remind me later", "後で通知")
    }

    /// The restore target lives on a volume that is not mounted right now.
    pub fn restore_volume_unavailable(&self, label: &str) -> String {
        match self.lang {
            Language::Zh => format!("{label} 未挂载，接回该卷后再恢复这一项"),
            Language::En => {
                format!("{label} is not mounted; reconnect that volume and restore again")
            }
            Language::Ja => {
                format!("{label} がマウントされていません。再接続してから復元してください")
            }
        }
    }

    /// Dashboard row for one recovery area.
    pub fn trash_volume_row(&self, label: &str, size: &str, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("{label}：{size}（{count} 项）"),
            Language::En => format!("{label}: {size} ({count} item(s))"),
            Language::Ja => format!("{label}：{size}（{count} 件）"),
        }
    }

    /// Compact badge for an entry/area whose volume is not mounted.
    pub fn volume_unmounted_badge(&self) -> &'static str {
        self.t("卷未挂载", "volume not mounted", "ボリューム未接続")
    }

    /// Exclusions that were dropped because they were not absolute: a relative
    /// entry matches no scan item and would look like protection while doing
    /// nothing. `list` is the joined raw text of the rejected lines.
    pub fn settings_exclude_paths_rejected(&self, list: &str) -> String {
        match self.lang {
            Language::Zh => format!(
                "排除路径必须是绝对路径，或以 ~/ 开头（例如 C:\\Users\\me\\cache）。以下条目未被保存：{list}"
            ),
            Language::En => format!(
                "Exclusion paths must be absolute or start with ~/ (for example C:\\Users\\me\\cache). These entries were not saved: {list}"
            ),
            Language::Ja => format!(
                "除外パスは絶対パス、または ~/ で始まる形式で指定してください（例: C:\\Users\\me\\cache）。次の項目は保存されませんでした: {list}"
            ),
        }
    }

    pub fn history_7d_freed(&self) -> &'static str {
        self.t("近 7 天", "Last 7 Days", "過去 7 日")
    }

    pub fn history_30d_freed(&self) -> &'static str {
        self.t("近 30 天", "Last 30 Days", "過去 30 日")
    }

    pub fn history_cleanups_count(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("{count} 次清理"),
            Language::En => format!("{count} cleanup(s)"),
            Language::Ja => format!("{count} 回削除"),
        }
    }

    pub fn history_7d_detail(&self, success: usize, failed: usize) -> String {
        if failed == 0 {
            match self.lang {
                Language::Zh => format!("全部成功，共清理 {success} 项"),
                Language::En => format!("All {success} item(s) cleaned successfully"),
                Language::Ja => format!("すべて成功、{success} 件を削除"),
            }
        } else {
            match self.lang {
                Language::Zh => format!("成功 {success} 项，失败 {failed} 项"),
                Language::En => format!("{success} succeeded, {failed} failed"),
                Language::Ja => format!("{success} 件成功、{failed} 件失敗"),
            }
        }
    }

    // ── Health messages ──────────────────────────────────────────────────

    pub fn health_scanning(&self) -> &'static str {
        self.t("正在为你体检…", "Scanning your system…", "診断中…")
    }

    pub fn health_no_scan(&self) -> &'static str {
        self.t(
            "点一下，马上知道电脑状态",
            "Tap to check your system health",
            "タップして PC の状態を確認",
        )
    }

    pub fn health_loading_startup(&self) -> &'static str {
        self.t(
            "正在读取启动项…",
            "Reading startup items…",
            "起動項目を読み込み中…",
        )
    }

    pub fn health_excellent(&self) -> &'static str {
        self.t(
            "状态很棒，继续保持",
            "Excellent — keep it up",
            "良好 — この調子で",
        )
    }

    pub fn health_good(&self) -> &'static str {
        self.t(
            "整体不错，还能更轻快",
            "Good — room to improve",
            "まずまず — さらに快適に",
        )
    }

    pub fn health_fair(&self) -> &'static str {
        self.t(
            "清理一下会更流畅",
            "Cleanup will help",
            "削除するとさらに快適",
        )
    }

    pub fn health_poor(&self) -> &'static str {
        self.t(
            "建议尽快体检清理",
            "Scan and clean soon",
            "早めの診断・削除を推奨",
        )
    }

    // ── Cleanup ──────────────────────────────────────────────────────────

    pub fn filter_label(&self) -> &'static str {
        self.t("筛选", "Filter", "フィルター")
    }

    pub fn filter_all(&self) -> &'static str {
        self.t("全部项目", "All items", "すべて")
    }

    pub fn filter_scope_label(&self) -> &'static str {
        self.t("按来源", "By source", "種類")
    }

    pub fn filter_safety_label(&self) -> &'static str {
        self.t("安全", "Safety", "安全性")
    }

    pub fn filter_safe_only(&self) -> &'static str {
        self.t("仅看安全项目", "Safe items only", "安全な項目のみ")
    }

    pub fn filter_safe_only_hint(&self) -> &'static str {
        self.t(
            "只显示可自动重建、无需确认的项目",
            "Only items that rebuild automatically",
            "自動的に再生成される項目のみ",
        )
    }

    /// Inline banner under the safety toggle. Shown even when the toggle is
    /// on, so the hidden (usually much larger) Caution pool is never silent.
    pub fn safety_hidden_banner(&self, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("已隐藏 {count} 个需确认项（{bytes}）"),
            Language::En => format!("{count} review item(s) hidden ({bytes})"),
            Language::Ja => format!("要確認 {count} 件（{bytes}）を非表示中"),
        }
    }

    pub fn safety_included_banner(&self, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("已包含 {count} 个需确认项（{bytes}）"),
            Language::En => format!("Including {count} review item(s) ({bytes})"),
            Language::Ja => format!("要確認 {count} 件（{bytes}）を含む"),
        }
    }

    pub fn view_action(&self) -> &'static str {
        self.t("查看", "View", "表示")
    }

    pub fn filter_reset(&self) -> &'static str {
        self.t("重置", "Reset", "リセット")
    }

    pub fn filter_reset_filters(&self) -> &'static str {
        self.t("清除筛选条件", "Clear filters", "フィルターを解除")
    }

    pub fn filter_protected_hidden(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {count} 项受保护内容已隐藏"),
            Language::En => format!("{count} protected item(s) hidden"),
            Language::Ja => format!("保護された {count} 件は非表示"),
        }
    }

    pub fn filter_protected_hint(&self) -> &'static str {
        self.t(
            "可在「设置」开启专家模式查看",
            "Enable Expert Mode in Settings to see them",
            "設定のエキスパートモードで表示できます",
        )
    }

    pub fn protected_bulk_hint(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("受保护项不参与批量选择（{count} 项）"),
            Language::En => format!("{count} protected item(s) are skipped by bulk selection"),
            Language::Ja => format!("保護項目（{count} 件）は一括選択の対象外です"),
        }
    }

    pub fn hidden_selection_hint(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {count} 项在其他分类中已勾选，本次不清理"),
            Language::En => format!("{count} checked item(s) outside this view won't be cleaned"),
            Language::Ja => format!("他に選択済みの {count} 件は今回削除しません"),
        }
    }

    pub fn clean_all_selected(&self) -> &'static str {
        self.t("清理全部已选", "Clean all selected", "選択中をすべて削除")
    }

    pub fn select_all_visible(&self) -> &'static str {
        self.t("全选当前筛选", "Select current filter", "絞り込みを全選択")
    }

    pub fn deselect_all_visible(&self) -> &'static str {
        self.t("取消当前筛选", "Clear current filter", "絞り込みを解除")
    }

    pub fn items_filtered_summary(&self, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("当前筛选 {total} 项"),
            Language::En => format!("{total} in current filter"),
            Language::Ja => format!("現在の絞り込み {total} 件"),
        }
    }

    pub fn not_scanned_yet(&self) -> &'static str {
        self.t("尚未扫描", "Not scanned yet", "未スキャン")
    }

    pub fn rescan(&self) -> &'static str {
        self.t("重新扫描", "Rescan", "再スキャン")
    }

    pub fn start_scan(&self) -> &'static str {
        self.t("开始扫描", "Start Scan", "スキャン開始")
    }

    pub fn clean_selected(&self) -> &'static str {
        self.t("清理选中项", "Clean Selected", "選択項目を削除")
    }

    pub fn confirm_cleanup_title(&self) -> &'static str {
        self.t("确认清理", "Confirm Cleanup", "削除の確認")
    }

    pub fn confirm_cleanup_body(
        &self,
        count: usize,
        bytes: u64,
        dry_run: bool,
        soft_delete: bool,
        days: u32,
    ) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if dry_run => {
                format!("将试运行 {count} 项（{size}），不会移动或删除任何文件")
            }
            Language::Zh if soft_delete => format!(
                "将把 {count} 项（{size}）移入回收区，空间暂不释放；{days} 天后自动清除，可在清理历史中恢复"
            ),
            Language::Zh => format!("将永久删除 {count} 项（{size}），立即释放空间，且不可撤销"),
            Language::En if dry_run => {
                format!("Dry run for {count} item(s) ({size}); no files will be moved or deleted")
            }
            Language::En if soft_delete => format!(
                "Move {count} item(s) ({size}) to the recovery area; space is not freed yet. Auto-purged after {days} days and restorable from cleanup history"
            ),
            Language::En => format!(
                "Permanently delete {count} item(s) ({size}); space is freed immediately and this cannot be undone"
            ),
            Language::Ja if dry_run => {
                format!("{count} 件（{size}）を試運転します。ファイルは移動も削除もされません")
            }
            Language::Ja if soft_delete => format!(
                "{count} 件（{size}）を復元エリアへ移動します。容量はすぐには解放されず、{days} 日後に自動削除されます（履歴から復元可能）"
            ),
            Language::Ja => format!(
                "{count} 件（{size}）を完全に削除します。容量はすぐに解放され、元に戻せません"
            ),
        }
    }

    pub fn cleanup_ok_soft(&self) -> &'static str {
        self.t("移入回收区", "Move to Recycle", "復元エリアへ移動")
    }

    pub fn cleanup_ok_permanent(&self) -> &'static str {
        self.t("永久删除", "Delete Permanently", "完全に削除")
    }

    pub fn cleanup_ok_dry_run(&self) -> &'static str {
        self.t("开始试运行", "Run Dry Run", "試運転を開始")
    }

    /// Toolbar switch for the dry-run mode. Kept next to the cleanup CTA so the
    /// user can leave preview mode without digging through Settings.
    pub fn dry_run_toggle(&self, on: bool) -> &'static str {
        match (self.lang, on) {
            (Language::Zh, true) => "试运行：开",
            (Language::Zh, false) => "试运行：关",
            (Language::En, true) => "Dry run: on",
            (Language::En, false) => "Dry run: off",
            (Language::Ja, true) => "ドライラン：オン",
            (Language::Ja, false) => "ドライラン：オフ",
        }
    }

    /// Primary CTA label while dry-run is active — the button must not claim it
    /// will delete anything when the executor is only previewing.
    pub fn preview_selected(&self) -> &'static str {
        self.t("预览选中项", "Preview Selected", "選択項目をプレビュー")
    }

    pub fn dry_run_banner(&self) -> &'static str {
        self.t(
            "试运行已开启：清理只会列出将要删除的内容，不会改动任何文件。",
            "Dry run is on: cleanup only previews what would be removed; no files are changed.",
            "ドライランが有効です。削除予定の内容を表示するだけで、ファイルは変更されません。",
        )
    }

    pub fn disable_dry_run_and_clean(&self) -> &'static str {
        self.t(
            "关闭试运行并清理",
            "Turn Off Dry Run & Clean",
            "ドライランをオフにして削除",
        )
    }

    pub fn empty_filter_title(&self) -> &'static str {
        self.t(
            "这里暂时没有可清理项",
            "Nothing to clean here",
            "削除できる項目はありません",
        )
    }

    pub fn empty_filter_hint(&self) -> &'static str {
        self.t(
            "试试切换来源分类或关闭安全筛选，也可以重新扫描",
            "Try another source, turn off the safety filter, or rescan",
            "種類を変えるか安全フィルターを解除し、再スキャンしてください",
        )
    }

    pub fn empty_search_title(&self) -> &'static str {
        self.t(
            "没有找到匹配的项目",
            "No matching items",
            "一致する項目がありません",
        )
    }

    pub fn empty_search_hint(&self) -> &'static str {
        self.t(
            "换个关键词，或清除当前筛选条件",
            "Try a different keyword or clear the filters",
            "別のキーワードを試すか、フィルターを解除してください",
        )
    }

    pub fn scanning_title(&self) -> &'static str {
        self.t("正在扫描", "Scanning", "スキャン中")
    }

    pub fn scan_progress_detail(
        &self,
        phase: &str,
        found: usize,
        bytes: u64,
        path: Option<&str>,
    ) -> String {
        let size = format_bytes(bytes);
        let base = match self.lang {
            Language::Zh => format!("{phase} · 已发现 {found} 项（{size}）"),
            Language::En => format!("{phase} · {found} found ({size})"),
            Language::Ja => format!("{phase} · {found} 件検出（{size}）"),
        };
        if let Some(path) = path {
            format!("{base}\n{path}")
        } else {
            base
        }
    }

    pub fn no_scan_results_title(&self) -> &'static str {
        self.t("还没有扫描结果", "No scan results yet", "スキャン結果なし")
    }

    pub fn no_scan_results_hint(&self) -> &'static str {
        self.t(
            "扫描后将列出可安全清理的缓存与构建产物",
            "Scan to list caches and build artifacts you can clean",
            "スキャン後、削除可能なキャッシュとビルド成果物を表示",
        )
    }

    pub fn scan_now_short(&self) -> &'static str {
        self.t("立即扫描", "Scan Now", "今すぐスキャン")
    }

    pub fn selected_summary(
        &self,
        count: usize,
        bytes: u64,
        dry_run: bool,
        soft_delete: bool,
    ) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if dry_run => format!("已选 {count} 项 · {size} · 试运行不会改动文件"),
            Language::Zh if soft_delete => {
                format!("已选 {count} 项 · {size} · 移入回收区（空间暂不释放）")
            }
            Language::Zh => format!("已选 {count} 项 · {size} · 永久删除"),
            Language::En if dry_run => {
                format!("{count} selected · {size} · dry run, no files change")
            }
            Language::En if soft_delete => {
                format!("{count} selected · {size} · to recycle area (space not freed yet)")
            }
            Language::En => format!("{count} selected · {size} · permanent delete"),
            Language::Ja if dry_run => {
                format!("{count} 件選択 · {size} · 試運転のため変更なし")
            }
            Language::Ja if soft_delete => {
                format!("{count} 件選択 · {size} · 復元エリアへ移動（容量は未解放）")
            }
            Language::Ja => format!("{count} 件選択 · {size} · 完全に削除"),
        }
    }

    // ── Agent ────────────────────────────────────────────────────────────

    pub fn agent_page_title(&self) -> &'static str {
        self.t(
            "Agent 试验项目",
            "Agent Trial Projects",
            "Agent 試験プロジェクト",
        )
    }

    pub fn agent_search_placeholder(&self) -> &'static str {
        self.t(
            "搜索名称、路径、技术栈或原因…",
            "Search name, path, stack, or reason…",
            "名前・パス・スタック・理由で検索…",
        )
    }

    pub fn agent_projects_found(&self, count: usize, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("搜索到 {count} / {total} 个项目"),
            Language::En => format!("{count} / {total} projects found"),
            Language::Ja => format!("{count} / {total} 件が見つかりました"),
        }
    }

    pub fn agent_projects_total(&self, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("共 {total} 个 Agent 项目"),
            Language::En => format!("{total} agent project(s)"),
            Language::Ja => format!("Agent プロジェクト {total} 件"),
        }
    }

    pub fn agent_page_subtitle_default(&self) -> &'static str {
        self.t(
            "识别 Codex / Claude / Cursor 等 Agent 可能创建的项目",
            "Projects likely created by Codex, Claude, Cursor, etc.",
            "Codex / Claude / Cursor 等が作成した可能性のあるプロジェクト",
        )
    }

    pub fn scan_agent_projects(&self) -> &'static str {
        self.t(
            "扫描 Agent 项目",
            "Scan Agent Projects",
            "Agent プロジェクトをスキャン",
        )
    }

    pub fn scanning_ellipsis(&self) -> &'static str {
        self.t("扫描中…", "Scanning…", "スキャン中…")
    }

    pub fn agent_empty_title(&self) -> &'static str {
        self.t(
            "暂无 Agent 项目",
            "No Agent Projects",
            "Agent プロジェクトなし",
        )
    }

    pub fn agent_empty_hint(&self) -> &'static str {
        self.t(
            "点击上方扫描。仅名称像试验项目，或带 Agent 标记且长期未使用的目录会出现在此。",
            "Scan above. Only experiment-named folders, or marker folders unused for 14+ days, appear here.",
            "上でスキャン。試験的な名前、または 14 日以上未使用のマーカー付きフォルダのみ表示。",
        )
    }

    pub fn agent_empty_after_scan_title(&self) -> &'static str {
        self.t(
            "本次扫描未发现闲置的 Agent 项目",
            "No idle Agent projects in this scan",
            "今回のスキャンで未使用の Agent プロジェクトは見つかりませんでした",
        )
    }

    pub fn agent_empty_scanning_title(&self) -> &'static str {
        self.t(
            "正在扫描 Agent 项目…",
            "Scanning Agent projects…",
            "Agent プロジェクトをスキャン中…",
        )
    }

    pub fn agent_empty_after_scan_hint(&self, roots: usize) -> String {
        match self.lang {
            Language::Zh => format!(
                "已扫描 {roots} 个根目录。这里只列入闲置的 Agent 项目（试验性名称或带 Agent 标记且长期未使用），正在使用的项目不会出现"
            ),
            Language::En => format!(
                "Scanned {roots} root(s). Only idle Agent projects are listed (experiment-like names, or marker folders unused for a long time; active projects are excluded)"
            ),
            Language::Ja => format!(
                "ルート {roots} 件をスキャンしました。未使用の Agent プロジェクトのみ表示します（試験的な名前、または長期間未使用のマーカー付き。使用中のものは除外）"
            ),
        }
    }

    pub fn no_matching_projects(&self) -> &'static str {
        self.t(
            "没有匹配的项目",
            "No matching projects",
            "一致するプロジェクトなし",
        )
    }

    pub fn days_inactive(&self, days: i64) -> String {
        match self.lang {
            Language::Zh => format!("{days} 天未使用"),
            Language::En => format!("Inactive {days}d"),
            Language::Ja => format!("{days} 日未使用"),
        }
    }

    // ── Startup ──────────────────────────────────────────────────────────

    pub fn startup_page_title(&self) -> &'static str {
        self.t("启动项管理", "Startup Items", "起動項目管理")
    }

    pub fn startup_page_subtitle(&self, count: usize, high: usize) -> String {
        match self.lang {
            Language::Zh => format!("共 {count} 项 · {high} 项高影响启动项"),
            Language::En => format!("{count} item(s) · {high} high impact"),
            Language::Ja => format!("{count} 件 · 高影響 {high} 件"),
        }
    }

    pub fn startup_toggle_failed(&self, err: &str) -> String {
        match self.lang {
            Language::Zh => format!("启动项操作失败：{err}"),
            Language::En => format!("Startup toggle failed: {err}"),
            Language::Ja => format!("起動項目の操作に失敗: {err}"),
        }
    }

    pub fn startup_impact(&self, label: &str) -> String {
        match self.lang {
            Language::Zh => format!("影响: {label}"),
            Language::En => format!("Impact: {label}"),
            Language::Ja => format!("影響: {label}"),
        }
    }

    pub fn loading_startup_items(&self) -> &'static str {
        self.t(
            "正在加载启动项…",
            "Loading startup items…",
            "起動項目を読み込み中…",
        )
    }

    pub fn startup_empty_title(&self) -> &'static str {
        self.t("未检测到启动项", "No Startup Items", "起動項目なし")
    }

    pub fn startup_empty_hint(&self) -> &'static str {
        self.t(
            "当前平台暂不支持，或列表为空",
            "Unsupported on this platform, or list is empty",
            "このプラットフォーム非対応、またはリストが空",
        )
    }

    // ── Process ──────────────────────────────────────────────────────────

    pub fn process_page_title(&self) -> &'static str {
        self.t("进程管理", "Processes", "プロセス管理")
    }

    pub fn process_search_found(&self, count: usize, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("搜索到 {count} / {total} 个进程"),
            Language::En => format!("{count} / {total} processes found"),
            Language::Ja => format!("{count} / {total} プロセスが見つかりました"),
        }
    }

    pub fn process_list_summary(&self, shown: usize, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("显示前 {shown} 个进程 · 共 {total} 个"),
            Language::En => format!("Showing top {shown} · {total} total"),
            Language::Ja => format!("上位 {shown} 件を表示 · 合計 {total} 件"),
        }
    }

    pub fn process_search_placeholder(&self) -> &'static str {
        self.t(
            "搜索名称、PID 或类别…",
            "Search name, PID, or category…",
            "名前・PID・カテゴリで検索…",
        )
    }

    pub fn sort_by_memory(&self) -> &'static str {
        self.t("按内存", "By Memory", "メモリ順")
    }

    pub fn sort_by_cpu(&self) -> &'static str {
        self.t("按 CPU", "By CPU", "CPU 順")
    }

    pub fn sort_by_name(&self) -> &'static str {
        self.t("按名称", "By Name", "名前順")
    }

    pub fn col_pid(&self) -> &'static str {
        "PID"
    }

    pub fn col_name(&self) -> &'static str {
        self.t("名称", "Name", "名前")
    }

    pub fn col_cpu(&self) -> &'static str {
        "CPU"
    }

    pub fn col_memory(&self) -> &'static str {
        self.t("内存", "Memory", "メモリ")
    }

    pub fn col_category(&self) -> &'static str {
        self.t("类别", "Category", "カテゴリ")
    }

    pub fn no_matching_processes(&self) -> &'static str {
        self.t(
            "没有匹配的进程",
            "No matching processes",
            "一致するプロセスなし",
        )
    }

    pub fn loading_processes(&self) -> &'static str {
        self.t(
            "正在加载进程列表…",
            "Loading processes…",
            "プロセスを読み込み中…",
        )
    }

    pub fn no_processes_to_show(&self) -> &'static str {
        self.t(
            "没有可显示的进程",
            "No processes to show",
            "表示するプロセスなし",
        )
    }

    // ── Onboarding ───────────────────────────────────────────────────────

    pub fn welcome_title(&self) -> &'static str {
        self.t(
            "欢迎使用 CLV3000 Plus",
            "Welcome to CLV3000 Plus",
            "CLV3000 Plus へようこそ",
        )
    }

    pub fn welcome_subtitle(&self) -> &'static str {
        self.t(
            "您的电脑安全管家",
            "Your PC maintenance companion",
            "PC メンテナンスの相棒",
        )
    }

    pub fn onboard_feature_1(&self) -> &'static str {
        self.t(
            "智能清理 Agent 与开发项目的缓存和依赖",
            "Clean agent and dev project caches and dependencies",
            "Agent と開発プロジェクトのキャッシュ・依存を削除",
        )
    }

    pub fn onboard_feature_2(&self) -> &'static str {
        self.feature_startup()
    }

    pub fn onboard_feature_3(&self) -> &'static str {
        self.t(
            "查看并结束高占用进程",
            "View and end heavy processes",
            "高負荷プロセスの表示と終了",
        )
    }

    pub fn choose_mode(&self) -> &'static str {
        self.t("选择使用模式：", "Choose a mode:", "モードを選択:")
    }

    pub fn simple_mode_title(&self) -> &'static str {
        self.t(
            "简单模式（推荐）",
            "Simple Mode (Recommended)",
            "シンプルモード（推奨）",
        )
    }

    pub fn simple_mode_desc(&self) -> &'static str {
        self.t(
            "用人话解释每一项，默认只清理安全内容",
            "Plain-language explanations; safe items only by default",
            "わかりやすい説明。既定は安全な項目のみ削除",
        )
    }

    pub fn expert_mode_onboard_title(&self) -> &'static str {
        self.expert_mode_label()
    }

    pub fn expert_mode_onboard_desc(&self) -> &'static str {
        self.t(
            "显示完整路径，可清理更多项目",
            "Full paths and more cleanable items",
            "フルパス表示。より多くの項目を削除可能",
        )
    }

    pub fn scan_dirs_intro(&self) -> &'static str {
        self.t(
            "将扫描以下常见目录：",
            "Will scan common directories:",
            "次の一般的なディレクトリをスキャン:",
        )
    }

    pub fn default_scan_dirs(&self) -> &'static str {
        self.t(
            "~/Projects · ~/Documents · ~/Desktop · ~/Developer 等常见目录",
            "Common folders such as ~/Projects, ~/Documents, ~/Desktop and ~/Developer",
            "~/Projects・~/Documents・~/Desktop・~/Developer などの一般的なディレクトリ",
        )
    }

    pub fn start_health_scan(&self) -> &'static str {
        self.scan_now()
    }

    // ── Status bar & scan ────────────────────────────────────────────────

    pub fn status_cleaning(&self) -> &'static str {
        self.t(
            "正在清理选中项，请稍候…",
            "Cleaning selected items…",
            "選択項目を削除中…",
        )
    }

    pub fn status_scanning(&self) -> &'static str {
        self.t(
            "极速扫描中 · 可切换页面继续操作",
            "Fast scan in progress — switch pages freely",
            "高速スキャン中 — ページ切替可能",
        )
    }

    pub fn status_protected(
        &self,
        safe: &str,
        safe_count: usize,
        caution: &str,
        caution_count: usize,
    ) -> String {
        match self.lang {
            Language::Zh => format!(
                "保护中 · 安全可清理 {safe}（{safe_count} 项）· 需确认 {caution}（{caution_count} 项）"
            ),
            Language::En => format!(
                "Protected · {safe} safe to clean ({safe_count}) · {caution} needs review ({caution_count})"
            ),
            Language::Ja => format!(
                "保護中 · 安全に削除可能 {safe}（{safe_count} 件）· 要確認 {caution}（{caution_count} 件）"
            ),
        }
    }

    pub fn status_idle(&self) -> &'static str {
        self.t(
            "实时防护已开启 — 点击首页「立即体检」",
            "Protection on — tap “Scan Now” on Home",
            "保護オン — ホームで「今すぐ診断」をタップ",
        )
    }

    pub fn scan_start_message(&self) -> String {
        #[cfg(target_os = "macos")]
        {
            self.t(
                "正在极速扫描（若长时间无响应，请在「系统设置 → 隐私与安全性 → 完全磁盘访问权限」中授权本应用）",
                "Fast scan in progress (if it stalls, grant Full Disk Access in System Settings → Privacy & Security)",
                "高速スキャン中（応答がない場合は「システム設定 → プライバシーとセキュリティ → フルディスクアクセス」で本アプリを許可）",
            )
            .to_string()
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.t(
                "正在极速扫描，可继续浏览其他页面",
                "Fast scan in progress — browse other pages",
                "高速スキャン中 — 他のページも利用可能",
            )
            .to_string()
        }
    }

    pub fn scan_interrupted(&self) -> &'static str {
        self.t("扫描已中断", "Scan interrupted", "スキャンが中断されました")
    }

    pub fn scan_complete(&self) -> &'static str {
        self.t("扫描完成", "Scan complete", "スキャン完了")
    }

    /// Shown instead of [`Self::scan_complete`] when the scan deadline stopped
    /// traversal early: the report is deliberately partial.
    pub fn scan_budget_exceeded(&self) -> &'static str {
        self.t(
            "扫描超出时间预算，结果可能不完整",
            "Scan hit the time budget; results may be incomplete",
            "スキャンが時間予算を超えたため、結果が不完全な可能性があります",
        )
    }

    pub fn scan_summary(&self, time: &str, roots: usize, duration: &str, skipped: usize) -> String {
        match self.lang {
            Language::Zh => {
                format!("上次扫描 {time} · {roots} 个根目录 · 耗时 {duration} · 跳过 {skipped} 处")
            }
            Language::En => {
                format!("Last scan {time} · {roots} root(s) · {duration} · {skipped} skipped")
            }
            Language::Ja => format!(
                "前回スキャン {time} · ルート {roots} 件 · {duration} · スキップ {skipped} 件"
            ),
        }
    }

    pub fn scan_skipped_title(&self) -> &'static str {
        self.t("扫描跳过的路径", "Skipped paths", "スキップしたパス")
    }

    pub fn scan_skipped_view(&self) -> &'static str {
        self.t("查看跳过项", "View skipped", "スキップ項目を表示")
    }

    pub fn scan_skipped_empty(&self) -> &'static str {
        self.t(
            "没有跳过的路径",
            "No skipped paths",
            "スキップしたパスはありません",
        )
    }

    pub fn scan_skipped_permission(&self) -> &'static str {
        self.t("权限不足", "Permission denied", "権限不足")
    }

    pub fn scan_skipped_io(&self) -> &'static str {
        self.t("读取失败（IO）", "Read error (IO)", "読み取り失敗（IO）")
    }

    pub fn scan_skipped_other(&self) -> &'static str {
        self.t("其他原因", "Other reasons", "その他")
    }

    pub fn scan_skipped_more(&self, shown: usize, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("仅列出前 {shown} 条，共 {total} 条"),
            Language::En => format!("Showing {shown} of {total}"),
            Language::Ja => format!("先頭 {shown} 件のみ表示（全 {total} 件）"),
        }
    }

    pub fn scan_duration_seconds(&self, seconds: f64) -> String {
        match self.lang {
            Language::Zh => format!("{seconds:.1} 秒"),
            Language::En => format!("{seconds:.1}s"),
            Language::Ja => format!("{seconds:.1} 秒"),
        }
    }

    /// Shown when the scan finished but some paths could not be read.
    pub fn scan_complete_with_errors(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("扫描完成，但有 {count} 处路径读取失败"),
            Language::En => format!("Scan complete, but {count} path(s) could not be read"),
            Language::Ja => format!("スキャン完了。ただし {count} 件のパスを読み取れませんでした"),
        }
    }

    pub fn select_items_first(&self) -> &'static str {
        self.t(
            "请先选择要清理的项目",
            "Select items to clean first",
            "削除する項目を選択してください",
        )
    }

    pub fn cleanup_in_progress(&self) -> &'static str {
        self.t(
            "正在清理，请稍候…",
            "Cleaning, please wait…",
            "削除中、お待ちください…",
        )
    }

    pub fn busy_please_wait(&self) -> &'static str {
        self.t(
            "另一项任务正在进行，请等待完成后再试…",
            "Another task is running. Please wait for it to finish…",
            "別のタスクが実行中です。完了してからお試しください…",
        )
    }

    pub fn settings_save_failed(&self, reason: &str) -> String {
        match self.lang {
            Language::Zh => format!("设置保存失败：{reason}"),
            Language::En => format!("Could not save settings: {reason}"),
            Language::Ja => format!("設定を保存できませんでした：{reason}"),
        }
    }

    pub fn export_no_report(&self) -> &'static str {
        self.t(
            "还没有扫描结果可导出",
            "No scan report to export yet",
            "エクスポートできるスキャン結果がありません",
        )
    }

    pub fn export_ok(&self, path: &str) -> String {
        match self.lang {
            Language::Zh => format!("扫描报告已导出：{path}"),
            Language::En => format!("Scan report exported: {path}"),
            Language::Ja => format!("スキャン結果をエクスポートしました：{path}"),
        }
    }

    pub fn export_failed(&self, reason: &str) -> String {
        match self.lang {
            Language::Zh => format!("导出失败：{reason}"),
            Language::En => format!("Export failed: {reason}"),
            Language::Ja => format!("エクスポートに失敗しました：{reason}"),
        }
    }

    pub fn undo_nothing(&self) -> &'static str {
        self.t(
            "没有可恢复的清理记录",
            "Nothing to restore",
            "復元できるクリーン履歴がありません",
        )
    }

    pub fn undo_last_cleanup(&self) -> &'static str {
        self.t("撤销上次清理", "Restore last cleanup", "前回の削除を復元")
    }

    pub fn undo_summary(&self, restored: usize, failed: usize) -> String {
        match self.lang {
            Language::Zh => format!("已恢复 {restored} 项，失败 {failed} 项"),
            Language::En => format!("Restored {restored} item(s), {failed} failed"),
            Language::Ja => format!("{restored} 件を復元、{failed} 件失敗"),
        }
    }

    pub fn cleanup_dry_run_summary(
        &self,
        count: usize,
        bytes: u64,
        trash_unavailable: &[(std::path::PathBuf, String)],
    ) -> String {
        let size = format_bytes(bytes);
        let suffix = self.trash_unavailable_suffix(trash_unavailable);
        match self.lang {
            Language::Zh => {
                format!("试运行：将清理 {count} 项，预计释放 {size}（未做任何改动）{suffix}")
            }
            Language::En => {
                format!(
                    "Dry run: {count} item(s), {size} would be freed — nothing was changed{suffix}"
                )
            }
            Language::Ja => {
                format!("ドライラン：{count} 件、{size} を解放予定（変更はありません）{suffix}")
            }
        }
    }

    /// `，N 项因 D: 无法建立回收区而未处理` — shared by the real and dry-run
    /// summaries so a refused item is never silently dropped from the count.
    fn trash_unavailable_suffix(&self, items: &[(std::path::PathBuf, String)]) -> String {
        if items.is_empty() {
            return String::new();
        }
        let count = items.len();
        let mut labels: Vec<&str> = items.iter().map(|(_, label)| label.as_str()).collect();
        labels.sort_unstable();
        labels.dedup();
        let labels = labels.join(", ");
        match self.lang {
            Language::Zh => {
                format!("，{count} 项因 {labels} 无法建立回收区而未处理（原文件未改动）")
            }
            Language::En => format!(
                ", {count} item(s) were kept because {labels} cannot host a recovery area (originals untouched)"
            ),
            Language::Ja => format!(
                "、{count} 件は {labels} に復元エリアを作成できないため未処理です（元のファイルは変更していません）"
            ),
        }
    }

    pub fn cleanup_progress_title(&self) -> &'static str {
        self.t("正在清理", "Cleaning", "削除中")
    }

    pub fn cleanup_progress_detail(
        &self,
        completed: usize,
        total: usize,
        freed_bytes: u64,
        path: Option<&str>,
        pending: bool,
    ) -> String {
        let size = format_bytes(freed_bytes);
        let base = match (self.lang, pending) {
            (Language::Zh, true) => format!("已完成 {completed}/{total} · 已清理 {size}（待释放）"),
            (Language::Zh, false) => format!("已完成 {completed}/{total} · 已释放 {size}"),
            (Language::En, true) => {
                format!("{completed}/{total} done · {size} cleaned (pending)")
            }
            (Language::En, false) => format!("{completed}/{total} done · {size} freed"),
            (Language::Ja, true) => {
                format!("{completed}/{total} 完了 · {size} を削除（解放待ち）")
            }
            (Language::Ja, false) => format!("{completed}/{total} 完了 · {size} 解放"),
        };
        if let Some(path) = path {
            format!("{base}\n{path}")
        } else {
            base
        }
    }

    pub fn cleanup_interrupted(&self) -> &'static str {
        self.t("清理已中断", "Cleanup interrupted", "削除が中断されました")
    }

    pub fn cleanup_complete_title(&self) -> &'static str {
        self.t("清理完成", "Cleanup Complete", "削除完了")
    }

    pub fn cleanup_complete_notification(&self, report: &CleanupReport, pending: bool) -> String {
        self.cleanup_result_message(report, pending, true)
    }

    pub fn cleanup_summary(&self, report: &CleanupReport, pending: bool) -> String {
        self.cleanup_result_message(report, pending, false)
    }

    fn cleanup_result_message(
        &self,
        report: &CleanupReport,
        pending: bool,
        notification: bool,
    ) -> String {
        let size = format_bytes(report.freed_bytes);
        let mut failed_suffix = String::new();
        if let Some((path, reason)) = report.failed.first() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            let reason: String = reason.chars().take(60).collect();
            failed_suffix.push_str(&match self.lang {
                Language::Zh => format!("，{} 项失败（{}：{}）", report.failed.len(), name, reason),
                Language::En => format!(", {} failed ({}: {})", report.failed.len(), name, reason),
                Language::Ja => format!("、{} 件失敗（{}：{}）", report.failed.len(), name, reason),
            });
        }
        if report.elevation_required {
            failed_suffix.push_str(&match self.lang {
                Language::Zh => "，部分项目需要管理员权限，请以管理员身份重启后重试",
                Language::En => {
                    ", some items need administrator rights; restart as administrator and retry"
                }
                Language::Ja => {
                    "、一部の項目は管理者権限が必要です。管理者として再起動してから再試行してください"
                }
            });
        }
        if !report.protected.is_empty() {
            let kept = report.protected.len();
            failed_suffix.push_str(&match self.lang {
                Language::Zh => format!(
                    "，{kept} 项沙盒容器受 macOS 保护未能删除（可在访达中手动删除）"
                ),
                Language::En => format!(
                    ", {kept} sandbox container(s) protected by macOS were kept (delete them in Finder)"
                ),
                Language::Ja => format!(
                    "、{kept} 件のサンドボックスコンテナは macOS に保護され削除できません（Finder で削除してください）"
                ),
            });
        }
        if !report.trash_unavailable.is_empty() {
            failed_suffix.push_str(&self.trash_unavailable_suffix(&report.trash_unavailable));
        }
        let failed_suffix = failed_suffix.as_str();
        let count = report.success_count;
        match (self.lang, pending, notification) {
            (Language::Zh, true, _) => {
                format!("已清理 {size}（已移入回收区，待永久释放），共 {count} 项{failed_suffix}")
            }
            (Language::Zh, false, true) => {
                format!("成功释放 {size}，共清理 {count} 项{failed_suffix}")
            }
            (Language::Zh, false, false) => {
                format!("已释放 {size}，成功 {count} 项{failed_suffix}")
            }
            (Language::En, true, _) => format!(
                "Cleaned {size} (moved to the recovery area, pending permanent delete), {count} item(s){failed_suffix}"
            ),
            (Language::En, false, _) => {
                format!("Freed {size}, {count} item(s) cleaned{failed_suffix}")
            }
            (Language::Ja, true, _) => format!(
                "{size} を削除しました（復元エリアへ移動、完全削除待ち）、{count} 件{failed_suffix}"
            ),
            (Language::Ja, false, _) => {
                format!("{size} を解放、{count} 件を削除{failed_suffix}")
            }
        }
    }

    pub fn killing_process(&self, pid: u32) -> String {
        match self.lang {
            Language::Zh => format!("正在结束进程 {pid}…"),
            Language::En => format!("Ending process {pid}…"),
            Language::Ja => format!("プロセス {pid} を終了中…"),
        }
    }

    pub fn process_killed(&self, pid: u32) -> String {
        match self.lang {
            Language::Zh => format!("已结束进程 {pid}"),
            Language::En => format!("Ended process {pid}"),
            Language::Ja => format!("プロセス {pid} を終了しました"),
        }
    }

    pub fn kill_process_failed(&self, err: &str) -> String {
        match self.lang {
            Language::Zh => format!("结束进程失败：{err}"),
            Language::En => format!("Failed to end process: {err}"),
            Language::Ja => format!("プロセス終了に失敗: {err}"),
        }
    }

    // ── Scan progress bar ────────────────────────────────────────────────

    pub fn fast_scanning(&self) -> &'static str {
        self.t("正在极速扫描", "Fast Scanning", "高速スキャン中")
    }

    pub fn scan_bar_detail(
        &self,
        phase: &str,
        found: usize,
        bytes: u64,
        path: Option<&str>,
    ) -> String {
        self.scan_progress_detail(phase, found, bytes, path)
    }

    // ── Dashboard P0/P1 enhancements ───────────────────────────────────

    pub fn view_cleanup_details(&self) -> &'static str {
        self.t("查看清理详情", "View Clean Details", "クリーン詳細を見る")
    }

    pub fn reclaim_dual_summary(
        &self,
        safe: &str,
        safe_count: usize,
        caution: &str,
        caution_count: usize,
    ) -> String {
        match self.lang {
            Language::Zh => format!(
                "安全可清理 {safe}（{safe_count} 项）· 需确认 {caution}（{caution_count} 项）"
            ),
            Language::En => format!(
                "{safe} safe to clean ({safe_count}) · {caution} needs review ({caution_count})"
            ),
            Language::Ja => format!(
                "安全に削除可能 {safe}（{safe_count} 件）· 要確認 {caution}（{caution_count} 件）"
            ),
        }
    }

    pub fn disk_volumes_title(&self) -> &'static str {
        self.t("磁盘分区", "Disk Volumes", "ディスクボリューム")
    }

    pub fn disk_volumes_loading(&self) -> &'static str {
        self.t(
            "正在读取分区信息…",
            "Reading volume details…",
            "ボリューム情報を読み込み中…",
        )
    }

    pub fn disk_volumes_empty(&self) -> &'static str {
        self.t(
            "未找到磁盘分区",
            "No disk volumes found",
            "ディスクボリュームが見つかりません",
        )
    }

    pub fn large_files_tile(&self) -> &'static str {
        self.t("大文件", "Large Files", "大容量ファイル")
    }

    pub fn large_files_tile_hint(&self) -> &'static str {
        self.t("查看超大文件", "Review huge files", "巨大ファイルを確認")
    }

    pub fn large_files_title(&self) -> &'static str {
        self.t("大文件查找", "Large File Finder", "大容量ファイル検索")
    }

    pub fn large_files_subtitle(&self, threshold: &str) -> String {
        match self.lang {
            Language::Zh => format!("显示扫描目录中大于 {threshold} 的单个文件"),
            Language::Ja => format!("スキャン対象で {threshold} 超のファイルを表示"),
            Language::En => format!("Individual files above {threshold} in scan paths"),
        }
    }

    pub fn large_files_empty_title(&self) -> &'static str {
        self.t("暂无大文件", "No Large Files", "大容量ファイルなし")
    }

    pub fn large_files_empty_hint(&self) -> &'static str {
        self.t(
            "完成健康扫描后，这里会列出超大文件",
            "Run a health scan to list very large files here",
            "ヘルススキャン後に巨大ファイルを表示します",
        )
    }

    pub fn large_files_empty_after_scan_title(&self) -> &'static str {
        self.t(
            "本次扫描未发现大文件",
            "No large files in this scan",
            "今回のスキャンで大容量ファイルは見つかりませんでした",
        )
    }

    pub fn large_files_empty_after_scan_hint(&self, threshold: &str) -> String {
        match self.lang {
            Language::Zh => {
                format!("已扫描的目录中没有大于 {threshold} 的单个文件；可重新扫描或调整扫描目录")
            }
            Language::En => format!(
                "No single file above {threshold} in the scanned directories; rescan or adjust scan paths"
            ),
            Language::Ja => format!(
                "スキャン済みのディレクトリに {threshold} 超のファイルはありません。再スキャンか対象変更をお試しください"
            ),
        }
    }

    pub fn pick_folders_title(&self) -> &'static str {
        self.t(
            "选择要扫描的文件夹",
            "Choose Folders to Scan",
            "スキャンするフォルダを選択",
        )
    }

    pub fn add_scan_folders(&self) -> &'static str {
        self.t("添加文件夹…", "Add Folders…", "フォルダを追加…")
    }

    pub fn folders_added(&self) -> &'static str {
        self.t(
            "已添加扫描文件夹",
            "Scan folders added",
            "スキャンフォルダを追加しました",
        )
    }

    pub fn onboard_custom_paths_hint(&self) -> &'static str {
        self.t(
            "可添加你存放项目的文件夹；留空则使用默认目录",
            "Add folders where you keep projects, or use defaults",
            "プロジェクトフォルダを追加するか、デフォルトを使用",
        )
    }

    pub fn tray_tooltip(&self, disk_pct: f32) -> String {
        match self.lang {
            Language::Zh => format!("CLV3000 Plus · 磁盘 {disk_pct:.0}%"),
            Language::Ja => format!("CLV3000 Plus · ディスク {disk_pct:.0}%"),
            Language::En => format!("CLV3000 Plus · Disk {disk_pct:.0}%"),
        }
    }

    pub fn tray_open(&self) -> &'static str {
        self.t(
            "打开 CLV3000 Plus",
            "Open CLV3000 Plus",
            "CLV3000 Plus を開く",
        )
    }

    pub fn tray_scan(&self) -> &'static str {
        self.t("立即扫描", "Scan Now", "今すぐスキャン")
    }

    pub fn tray_quit(&self) -> &'static str {
        self.t("退出", "Quit", "終了")
    }

    pub fn cancel(&self) -> &'static str {
        self.t("停止", "Stop", "停止")
    }

    pub fn scan_cancelling(&self) -> &'static str {
        self.t(
            "正在停止扫描…",
            "Stopping scan…",
            "スキャンを停止しています…",
        )
    }

    pub fn scan_cancelled(&self) -> &'static str {
        self.t("扫描已停止", "Scan stopped", "スキャンを停止しました")
    }

    pub fn cleanup_cancelling(&self) -> &'static str {
        self.t(
            "正在停止清理…",
            "Stopping cleanup…",
            "削除を停止しています…",
        )
    }

    pub fn confirm_kill_title(&self) -> &'static str {
        self.t("结束进程？", "End process?", "プロセスを終了しますか？")
    }

    pub fn confirm_kill_body(&self, name: &str, pid: u32) -> String {
        match self.lang {
            Language::Zh => format!("将向 {name}（PID {pid}）发送结束信号。未保存的工作可能丢失。"),
            Language::En => {
                format!("Send a terminate signal to {name} (PID {pid}). Unsaved work may be lost.")
            }
            Language::Ja => format!(
                "{name}（PID {pid}）に終了信号を送ります。未保存の作業は失われる可能性があります。"
            ),
        }
    }

    pub fn confirm_delete_file_title(&self) -> &'static str {
        self.t(
            "删除这个文件？",
            "Delete this file?",
            "このファイルを削除しますか？",
        )
    }

    pub fn confirm_delete_file_body(&self, name: &str, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("即将删除 {name}（{size}）。默认移入应用回收区。"),
            Language::En => {
                format!(
                    "Delete {name} ({size}). It will move to the in-app recovery area by default."
                )
            }
            Language::Ja => {
                format!("{name}（{size}）を削除します。既定ではアプリ内復元エリアへ移動します。")
            }
        }
    }

    pub fn review_in_cleanup(&self) -> &'static str {
        self.t("在清理中查看", "Review in Cleanup", "クリーンで確認")
    }

    pub fn confirm_caution_items_title(&self) -> &'static str {
        self.t(
            "包含需确认的项目",
            "Includes items that need review",
            "要確認の項目が含まれます",
        )
    }

    pub fn confirm_caution_items_body(&self) -> &'static str {
        self.t(
            "将选中该项目下需谨慎处理的缓存。请在清理页核对路径后再删除。",
            "This selects caution-level caches for this project. Review the paths on Cleanup before deleting.",
            "このプロジェクトの要確認キャッシュを選択します。削除前にクリーン画面でパスを確認してください。",
        )
    }

    pub fn dialog_ok(&self) -> &'static str {
        self.t("确定", "OK", "OK")
    }

    pub fn dialog_cancel(&self) -> &'static str {
        self.t("取消", "Cancel", "キャンセル")
    }

    pub fn cleanup_search_placeholder(&self) -> &'static str {
        self.t(
            "搜索名称或路径…",
            "Search name or path…",
            "名前またはパスで検索…",
        )
    }

    pub fn sizes_truncated_hint(&self) -> &'static str {
        self.t(
            "部分目录条目过多，显示大小可能偏低",
            "Some folders were truncated; displayed sizes may be low",
            "一部フォルダは件数上限のため、表示サイズが小さい場合があります",
        )
    }

    pub fn installer_cache_not_elevated(&self) -> &'static str {
        self.t(
            "未以管理员身份运行：安装包缓存已统计大小，但不会列出可清理项",
            "Not running as administrator: the installer cache was measured but no items are offered",
            "管理者として実行していないため、インストーラー キャッシュはサイズのみ集計し、削除候補は表示しません",
        )
    }

    pub fn installer_cache_incomplete(&self) -> &'static str {
        self.t(
            "安装包清单未能完整读取，本次不提供任何安装包缓存清理项",
            "The installer inventory could not be read completely; no installer-cache items are offered this scan",
            "インストーラーの一覧を完全に読み取れなかったため、今回は削除候補を表示しません",
        )
    }

    pub fn installer_cache_busy(&self) -> &'static str {
        self.t(
            "安装或更新正在进行（或系统等待重启），本次不提供安装包缓存清理项",
            "An install or update is in progress (or a reboot is pending); no installer-cache items are offered",
            "インストール／更新の実行中（または再起動待ち）のため、削除候補を表示しません",
        )
    }

    pub fn installer_cache_restart_elevated(&self) -> &'static str {
        self.t(
            "以管理员身份重启",
            "Restart as administrator",
            "管理者として再起動",
        )
    }

    /// Guidance shown when a cleanup could not remove an item solely because
    /// the process is not elevated. Paired with
    /// [`Self::installer_cache_restart_elevated`] as the action.
    pub fn cleanup_elevation_required(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => {
                format!("{count} 项需要管理员权限才能清理。请以管理员身份重启后重试。")
            }
            Language::En => format!(
                "{count} item(s) need administrator rights to be removed. Restart as administrator to retry."
            ),
            Language::Ja => format!(
                "{count} 件の削除には管理者権限が必要です。管理者として再起動してから再試行してください。"
            ),
        }
    }

    /// Count-free variant used after a cleanup already ran: the failure list
    /// mixes elevation denials with unrelated errors, so quoting the total
    /// failure count as "needs administrator rights" would overstate it.
    pub fn cleanup_elevation_required_hint(&self) -> &'static str {
        self.t(
            "上次清理中有项目因缺少管理员权限而未能删除。请以管理员身份重启后重试。",
            "Some items were left behind because this process is not elevated. Restart as administrator and retry.",
            "前回のクリーンアップでは、管理者権限がないために削除できなかった項目があります。管理者として再起動してから再試行してください。",
        )
    }

    /// Shown after the `runas` verb was accepted: the elevated instance opens
    /// its own window, so the current one can be closed.
    pub fn installer_cache_elevation_started(&self) -> &'static str {
        self.t(
            "已请求以管理员身份重新启动：若出现 UAC 提示请允许，新窗口打开后即可关闭当前窗口",
            "Restarting as administrator: accept the UAC prompt, then close this window once the new one opens",
            "管理者として再起動しています。UAC の確認を許可し、新しいウィンドウが開いたらこのウィンドウを閉じてください",
        )
    }

    pub fn installer_cache_elevation_failed(&self, reason: &str) -> String {
        match self.lang {
            Language::Zh => format!("无法以管理员身份重启：{reason}"),
            Language::En => format!("Could not restart as administrator: {reason}"),
            Language::Ja => format!("管理者として再起動できませんでした: {reason}"),
        }
    }

    pub fn installer_cache_left_alone(&self, files: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => {
                format!("另有 {files} 个安装包（{bytes}）仍被引用，已原样保留")
            }
            Language::En => {
                format!(
                    "{files} installer packages ({bytes}) are still referenced and were left untouched"
                )
            }
            Language::Ja => {
                format!(
                    "{files} 個のインストーラー パッケージ（{bytes}）は参照中のためそのまま保持しました"
                )
            }
        }
    }

    pub fn restore(&self) -> &'static str {
        self.t("还原", "Restore", "復元")
    }

    pub fn press_esc_to_close(&self) -> &'static str {
        self.t("按 Esc 关闭", "Press Esc to close", "Esc で閉じる")
    }

    pub fn recently_trashed_summary(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("最近删除（可还原）· {count} 项"),
            Language::En => format!("Recently deleted (restorable) · {count}"),
            Language::Ja => format!("最近削除（復元可）· {count} 件"),
        }
    }

    pub fn restore_ok(&self, name: &str) -> String {
        match self.lang {
            Language::Zh => format!("已还原 {name}"),
            Language::En => format!("Restored {name}"),
            Language::Ja => format!("{name} を復元しました"),
        }
    }

    pub fn restore_failed(&self, err: &str) -> String {
        match self.lang {
            Language::Zh => format!("还原失败：{err}"),
            Language::En => format!("Restore failed: {err}"),
            Language::Ja => format!("復元に失敗：{err}"),
        }
    }

    pub fn delete_file(&self) -> &'static str {
        self.t("删除", "Delete", "削除")
    }

    pub fn nav_large_files(&self) -> &'static str {
        self.t("大文件", "Files", "大容量")
    }

    pub fn filter_with_count(&self, label: &str, count: usize) -> String {
        format!("{label} ({count})")
    }

    // ── App uninstaller (apps view) ──────────────────────────────────────

    pub fn nav_apps(&self) -> &'static str {
        self.t("应用", "Apps", "アプリ")
    }

    pub fn apps_title(&self) -> &'static str {
        self.t("应用清理", "App Cleanup", "アプリクリーンアップ")
    }

    pub fn apps_subtitle(&self) -> &'static str {
        self.t(
            "以应用为中心识别本体与关联残留，打包移入回收区",
            "App-centric detection of bundles and related residue, moved to the recycle area in one pass",
            "アプリ単位で本体と関連残留を検出し、ゴミ箱へまとめて移動します",
        )
    }

    pub fn apps_scan_button(&self) -> &'static str {
        self.t("扫描应用", "Scan Apps", "アプリをスキャン")
    }

    pub fn apps_rescan(&self) -> &'static str {
        self.t("重新扫描", "Rescan", "再スキャン")
    }

    pub fn apps_search_placeholder(&self) -> &'static str {
        self.t("搜索应用", "Search apps", "アプリを検索")
    }

    pub fn app_scan_start_message(&self) -> &'static str {
        self.t(
            "正在扫描应用…",
            "Scanning applications…",
            "アプリをスキャンしています…",
        )
    }

    pub fn app_scan_complete(&self) -> &'static str {
        self.t(
            "应用扫描完成",
            "App scan complete",
            "アプリスキャンが完了しました",
        )
    }

    pub fn app_scan_cancelled(&self) -> &'static str {
        self.t(
            "应用扫描已停止",
            "App scan stopped",
            "アプリスキャンを停止しました",
        )
    }

    pub fn app_scan_cancelling(&self) -> &'static str {
        self.t(
            "正在停止应用扫描…",
            "Stopping app scan…",
            "アプリスキャンを停止しています…",
        )
    }

    pub fn app_scan_interrupted(&self) -> &'static str {
        self.t(
            "应用扫描中断",
            "App scan interrupted",
            "アプリスキャンが中断されました",
        )
    }

    pub fn app_scanning_status(&self, found: usize) -> String {
        match self.lang {
            Language::Zh => format!("正在扫描应用… 已发现 {found} 个"),
            Language::En => format!("Scanning apps… {found} found"),
            Language::Ja => format!("アプリをスキャン中… {found} 件検出"),
        }
    }

    pub fn apps_last_scanned(&self, when: &str) -> String {
        match self.lang {
            Language::Zh => format!("上次扫描：{when}"),
            Language::En => format!("Last scanned: {when}"),
            Language::Ja => format!("最終スキャン：{when}"),
        }
    }

    pub fn apps_empty_title(&self) -> &'static str {
        self.t("未发现应用", "No apps found", "アプリが見つかりません")
    }

    pub fn apps_empty_hint(&self) -> &'static str {
        self.t(
            "重新扫描以枚举已安装与游离应用",
            "Rescan to enumerate installed and stray apps",
            "再スキャンでインストール済みと散在アプリを列挙します",
        )
    }

    pub fn apps_count(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("{count} 个应用"),
            Language::En => format!("{count} apps"),
            Language::Ja => format!("{count} 個のアプリ"),
        }
    }

    /// Header line for the apps page. The big number is the disk usage of the
    /// installed apps themselves; only the residue is actually reclaimable, so
    /// the two must never be blended into a single "reclaimable" promise.
    pub fn apps_installed_usage(&self, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("{count} 个应用 · 应用占用 {bytes}"),
            Language::En => format!("{count} apps · {bytes} installed"),
            Language::Ja => format!("{count} 個のアプリ · 使用量 {bytes}"),
        }
    }

    pub fn apps_cleanable_residue(&self, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("可清理残留 {bytes}"),
            Language::En => format!("{bytes} residue cleanable"),
            Language::Ja => format!("削除可能な残留 {bytes}"),
        }
    }

    pub fn app_source_installed(&self) -> &'static str {
        self.t("已安装", "Installed", "インストール済み")
    }

    pub fn app_source_stray(&self) -> &'static str {
        self.t("游离应用", "Stray app", "散在アプリ")
    }

    pub fn app_source_orphan(&self) -> &'static str {
        self.t("游离残留", "Orphan residue", "孤立残留")
    }

    pub fn app_stray_link(&self) -> &'static str {
        self.t("失效链接", "Broken link", "無効リンク")
    }

    pub fn app_running_badge(&self) -> &'static str {
        self.t("运行中", "Running", "実行中")
    }

    pub fn app_running_hint(&self) -> &'static str {
        self.t(
            "应用正在运行，请退出后再卸载；关联项仍可清理",
            "The app is running — quit it before uninstalling; related items can still be cleaned",
            "アプリが実行中です。終了してからアンインストールしてください。関連項目は削除できます",
        )
    }

    pub fn app_related_header(&self) -> &'static str {
        self.t(
            "关联清理项",
            "Related Cleanup Items",
            "関連クリーンアップ項目",
        )
    }

    pub fn app_related_empty(&self) -> &'static str {
        self.t(
            "未发现关联残留",
            "No related residue found",
            "関連残留は見つかりません",
        )
    }

    /// Shown under the sandbox-container group: macOS 26 protects these
    /// directories, so the app cannot remove them even as the file owner.
    pub fn app_container_protected_hint(&self) -> &'static str {
        self.t(
            "沙盒容器由 macOS 保护，本应用无法删除；如需释放空间，请在访达中手动删除",
            "Sandbox containers are protected by macOS and cannot be removed by this app; delete them in Finder to reclaim the space",
            "サンドボックスコンテナは macOS に保護されているため、このアプリでは削除できません。容量を解放するには Finder で削除してください",
        )
    }

    pub fn app_version_label(&self) -> &'static str {
        self.t("版本", "Version", "バージョン")
    }

    pub fn app_publisher_label(&self) -> &'static str {
        self.t("发布者", "Publisher", "発行者")
    }

    pub fn app_path_label(&self) -> &'static str {
        self.t("路径", "Path", "パス")
    }

    pub fn app_total_size_label(&self) -> &'static str {
        self.t("总体积", "Total Size", "合計サイズ")
    }

    pub fn app_bundle_size_label(&self) -> &'static str {
        self.t("应用本体", "App Bundle", "アプリ本体")
    }

    pub fn app_residue_size_label(&self) -> &'static str {
        self.t("关联残留", "Related Residue", "関連残留")
    }

    pub fn app_fuzzy_badge(&self) -> &'static str {
        self.t("模糊匹配", "Fuzzy match", "あいまい一致")
    }

    pub fn app_selected_summary(&self, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("已选 {count} 项 · {bytes}"),
            Language::En => format!("{count} selected · {bytes}"),
            Language::Ja => format!("{count} 件選択 · {bytes}"),
        }
    }

    pub fn app_uninstall_cta(&self) -> &'static str {
        self.t(
            "卸载并清理",
            "Uninstall & Clean",
            "アンインストールして削除",
        )
    }

    pub fn app_clean_residue_cta(&self) -> &'static str {
        self.t(
            "清理所选残留",
            "Clean Selected Residue",
            "選択した残留を削除",
        )
    }

    pub fn app_run_uninstaller_cta(&self) -> &'static str {
        self.t("运行卸载器", "Run Uninstaller", "アンインストーラーを実行")
    }

    pub fn app_uninstaller_running(&self, name: &str) -> String {
        match self.lang {
            Language::Zh => format!("正在运行 {name} 的卸载器…"),
            Language::En => format!("Running the uninstaller for {name}…"),
            Language::Ja => format!("{name} のアンインストーラーを実行しています…"),
        }
    }

    pub fn app_uninstaller_finished(&self, code: i32) -> String {
        match self.lang {
            Language::Zh => format!("卸载器已退出（代码 {code}），正在重新扫描残留…"),
            Language::En => format!("Uninstaller exited (code {code}); rescanning residue…"),
            Language::Ja => format!(
                "アンインストーラーが終了しました（コード {code}）。残留を再スキャンしています…"
            ),
        }
    }

    pub fn app_uninstaller_failed(&self, error: &str) -> String {
        match self.lang {
            Language::Zh => format!("无法启动卸载器：{error}"),
            Language::En => format!("Could not launch the uninstaller: {error}"),
            Language::Ja => format!("アンインストーラーを起動できませんでした：{error}"),
        }
    }

    pub fn app_clean_links_cta(&self) -> &'static str {
        self.t("清理失效链接", "Clean Broken Links", "無効リンクを削除")
    }

    pub fn app_confirm_uninstall_title(&self) -> &'static str {
        self.t(
            "卸载应用？",
            "Uninstall app?",
            "アプリをアンインストールしますか？",
        )
    }

    pub fn app_confirm_cleanup_title(&self) -> &'static str {
        self.t(
            "清理所选项目？",
            "Clean selected items?",
            "選択した項目を削除しますか？",
        )
    }

    pub fn app_confirm_uninstall_body(&self, name: &str, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!(
                "将把「{name}」的本体与 {count} 项关联内容（共 {bytes}）移入回收区，可在设置中恢复。"
            ),
            Language::En => format!(
                "Move the bundle of “{name}” plus {count} related items ({bytes} total) to the recycle area. You can restore them in Settings."
            ),
            Language::Ja => format!(
                "「{name}」の本体と関連項目 {count} 件（合計 {bytes}）をゴミ箱へ移動します。設定から復元できます。"
            ),
        }
    }

    pub fn app_confirm_cleanup_body(&self, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("将把 {count} 项（{bytes}）移入回收区，可在设置中恢复。"),
            Language::En => format!(
                "Move {count} items ({bytes}) to the recycle area. You can restore them in Settings."
            ),
            Language::Ja => {
                format!("{count} 件（{bytes}）をゴミ箱へ移動します。設定から復元できます。")
            }
        }
    }

    // ── Settings: advanced scan / cleanup options ────────────────────────

    pub fn settings_advanced_title(&self) -> &'static str {
        self.t("高级设置", "Advanced Settings", "詳細設定")
    }

    pub fn settings_system_cleanup_label(&self) -> &'static str {
        self.t(
            "扫描系统级缓存",
            "Scan system caches",
            "システムキャッシュをスキャン",
        )
    }

    pub fn settings_system_cleanup_desc(&self) -> &'static str {
        self.t(
            "读取 ~/Library 等系统缓存目录；在较慢的磁盘上可关闭以缩短扫描时间",
            "Read ~/Library and other system cache folders; disable on slow volumes to speed up scans",
            "~/Library などのシステムキャッシュを読み込みます。低速なディスクではオフにすると高速化できます",
        )
    }

    pub fn settings_installer_cache_label(&self) -> &'static str {
        self.t(
            "扫描 Windows Installer 缓存",
            "Scan the Windows Installer cache",
            "Windows Installer キャッシュをスキャン",
        )
    }

    pub fn settings_installer_cache_desc(&self) -> &'static str {
        self.t(
            "检查 C:\\Windows\\Installer 下已无产品或补丁引用的 .msi / .msp；需管理员权限才能清理",
            "Find cached .msi / .msp packages no product or patch references; administrator rights are needed to clean them",
            "どの製品・パッチからも参照されていない .msi / .msp を検出します。削除には管理者権限が必要です",
        )
    }

    pub fn settings_soft_delete_days_label(&self) -> &'static str {
        self.t(
            "回收区保留天数",
            "Recycle retention (days)",
            "ゴミ箱の保持日数",
        )
    }

    pub fn settings_soft_delete_days_desc(&self) -> &'static str {
        self.t(
            "超过该天数的回收项会自动清除（1–365）",
            "Recycle items older than this are purged automatically (1–365)",
            "この日数を超えたゴミ箱の項目は自動削除されます（1–365）",
        )
    }

    pub fn settings_scan_budget_label(&self) -> &'static str {
        self.t(
            "扫描预算（毫秒）",
            "Scan budget (ms)",
            "スキャン予算（ミリ秒）",
        )
    }

    pub fn settings_scan_budget_desc(&self) -> &'static str {
        self.t(
            "单次扫描的时间上限，超时后停止遍历",
            "Time limit for one scan; traversal stops when exceeded",
            "1 回のスキャンの時間上限。超過すると走査を停止します",
        )
    }

    pub fn settings_max_depth_label(&self) -> &'static str {
        self.t("最大扫描深度", "Max scan depth", "最大スキャン深度")
    }

    pub fn settings_large_file_threshold_label(&self) -> &'static str {
        self.t(
            "大文件门槛（MiB）",
            "Large file threshold (MiB)",
            "大容量ファイルの閾値（MiB）",
        )
    }

    pub fn settings_large_file_threshold_desc(&self) -> &'static str {
        self.t(
            "大于该值的文件进入大文件榜（1–1024）",
            "Files above this size enter the large-file list (1–1024)",
            "この値を超えるファイルを一覧に表示（1–1024）",
        )
    }

    pub fn settings_large_file_max_count_label(&self) -> &'static str {
        self.t(
            "大文件榜容量",
            "Large-file list size",
            "大容量ファイル一覧の件数",
        )
    }

    pub fn settings_large_file_max_count_desc(&self) -> &'static str {
        self.t(
            "最多保留的大文件数量（10–1000）",
            "Maximum large files kept (10–1000)",
            "保持する最大件数（10–1000）",
        )
    }

    pub fn settings_max_depth_desc(&self) -> &'static str {
        self.t(
            "向下遍历的目录层级上限（1–32）",
            "Directory levels to descend (1–32)",
            "走査するディレクトリ階層の上限（1–32）",
        )
    }

    pub fn settings_dry_run_label(&self) -> &'static str {
        self.t(
            "试运行（不删除）",
            "Dry run (no deletion)",
            "ドライラン（削除しない）",
        )
    }

    pub fn settings_dry_run_desc(&self) -> &'static str {
        self.t(
            "只报告将要清理的内容，不改动文件系统",
            "Report what a cleanup would remove without touching the filesystem",
            "削除せず、清理予定の内容のみを報告します",
        )
    }

    pub fn settings_save_advanced(&self) -> &'static str {
        self.t("保存高级设置", "Save advanced settings", "詳細設定を保存")
    }

    pub fn settings_advanced_saved(&self) -> &'static str {
        self.t(
            "高级设置已保存",
            "Advanced settings saved",
            "詳細設定を保存しました",
        )
    }

    pub fn settings_number_invalid(&self) -> &'static str {
        self.t(
            "输入无效，已恢复为有效范围内的值",
            "Invalid input; reverted to a value within range",
            "入力が無効なため、有効範囲内の値に戻しました",
        )
    }

    pub fn settings_exclude_paths_title(&self) -> &'static str {
        self.t("排除目录", "Excluded directories", "除外ディレクトリ")
    }

    pub fn settings_exclude_paths_desc(&self) -> &'static str {
        self.t(
            "每行一个绝对路径，扫描时跳过；优先于扫描根",
            "One absolute path per line; skipped during scan, takes priority over roots",
            "1 行に 1 つの絶対パス。スキャン時に除外し、ルートより優先",
        )
    }

    pub fn settings_custom_rules_title(&self) -> &'static str {
        self.t(
            "自定义清理目录名",
            "Custom cleanup folder names",
            "カスタム清理フォルダ名",
        )
    }

    pub fn settings_custom_rules_desc(&self) -> &'static str {
        self.t(
            "每行一个目录名或受限通配符（* ?）；默认不预勾选",
            "One folder name or limited glob (* ?) per line; never pre-selected",
            "1 行に 1 つのフォルダ名または簡易ワイルドカード（* ?）。既定では未選択",
        )
    }

    pub fn settings_disabled_rules_title(&self) -> &'static str {
        self.t("已禁用规则", "Disabled rules", "無効化した規則")
    }

    pub fn settings_disabled_rules_desc(&self) -> &'static str {
        self.t(
            "一行一个规则编号（如 R016），这些规则将不再命中。",
            "One rule id per line (e.g. R016); these rules will no longer match.",
            "1 行に 1 つの規則 ID（例：R016）。これらの規則は一致しなくなります。",
        )
    }

    pub fn settings_exclude_paths_placeholder(&self) -> &'static str {
        self.t(
            "一行一个绝对路径…",
            "One absolute path per line…",
            "1 行に 1 つの絶対パス…",
        )
    }

    pub fn settings_custom_rules_placeholder(&self) -> &'static str {
        self.t(
            "一行一个目录名…",
            "One folder name per line…",
            "1 行に 1 つのフォルダ名…",
        )
    }

    pub fn settings_disabled_rules_placeholder(&self) -> &'static str {
        self.t(
            "一行一个规则编号，如 R016…",
            "One rule id per line, e.g. R016…",
            "1 行に 1 つの規則 ID（例：R016）…",
        )
    }

    pub fn settings_scan_paths_empty_hint(&self) -> &'static str {
        self.t(
            "清空列表并保存后，将不扫描任何自定义目录（留空即无自定义扫描根）。",
            "Saving an empty list scans no custom directories (empty means no custom scan roots).",
            "空欄で保存するとカスタムディレクトリを一切スキャンしません（空＝カスタムスキャンルートなし）。",
        )
    }

    pub fn settings_scan_paths_clear(&self) -> &'static str {
        self.t("清空全部", "Clear all", "すべてクリア")
    }

    pub fn settings_scan_paths_clear_confirm_title(&self) -> &'static str {
        self.t(
            "清空扫描路径？",
            "Clear all scan paths?",
            "スキャンパスをすべてクリアしますか？",
        )
    }

    pub fn settings_scan_paths_clear_confirm_body(&self) -> &'static str {
        self.t(
            "将移除全部自定义扫描目录，保存后不再扫描这些目录。",
            "All custom scan directories will be removed and no longer scanned after saving.",
            "カスタムスキャンディレクトリをすべて削除し、保存後はスキャンされなくなります。",
        )
    }

    pub fn settings_scan_paths_delete_line(&self) -> &'static str {
        self.t("删除", "Remove", "削除")
    }

    pub fn export_scan_report(&self) -> &'static str {
        self.t(
            "导出扫描报告",
            "Export scan report",
            "スキャン結果をエクスポート",
        )
    }

    pub fn open_diagnostics_dir(&self) -> &'static str {
        self.t(
            "打开诊断目录",
            "Open diagnostics folder",
            "診断フォルダを開く",
        )
    }

    pub fn diagnostics_dir_missing(&self) -> &'static str {
        self.t(
            "无法定位诊断目录",
            "Could not resolve the diagnostics folder",
            "診断フォルダを特定できませんでした",
        )
    }

    // ── Apps view: scan cancel & clean-all ───────────────────────────────

    pub fn app_bundle_id_label(&self) -> &'static str {
        self.t("包标识", "Bundle ID", "バンドル ID")
    }

    pub fn app_cancel_scan(&self) -> &'static str {
        self.t("取消扫描", "Cancel scan", "スキャンを中止")
    }

    pub fn app_uninstall_and_clean_cta(&self) -> &'static str {
        self.t(
            "一键卸载并清理",
            "Uninstall & Clean",
            "アンインストールして一括削除",
        )
    }

    pub fn app_confirm_uninstall_and_clean_title(&self) -> &'static str {
        self.t(
            "一键卸载并清理？",
            "Uninstall and clean in one click?",
            "ワンクリックでアンインストールと削除しますか？",
        )
    }

    pub fn app_confirm_uninstall_and_clean_body(
        &self,
        name: &str,
        count: usize,
        bytes: &str,
    ) -> String {
        match (self.lang, count) {
            (Language::Zh, 0) => {
                format!("将运行「{name}」的官方卸载器；卸载成功后自动重新扫描残留。")
            }
            (Language::Zh, count) => format!(
                "将先运行「{name}」的官方卸载器；卸载成功后自动勾选并清理 {count} 项关联残留（{bytes}），移入回收区，可在设置中恢复。"
            ),
            (Language::En, 0) => format!(
                "This will run the official uninstaller for “{name}” and rescan residue once it succeeds."
            ),
            (Language::En, count) => format!(
                "This will run the official uninstaller for “{name}”. Once it succeeds, {count} related residue items ({bytes}) will be checked and cleaned automatically (moved to the recycle area); you can restore them in Settings."
            ),
            (Language::Ja, 0) => format!(
                "「{name}」の公式アンインストーラーを実行し、成功後に残留を再スキャンします。"
            ),
            (Language::Ja, count) => format!(
                "「{name}」の公式アンインストーラーを実行します。成功後、関連する残留 {count} 件（{bytes}）を自動的に選択してゴミ箱へ移動します。設定から復元できます。"
            ),
        }
    }

    pub fn app_uninstaller_cleanup_skipped(&self, code: i32) -> String {
        match self.lang {
            Language::Zh => {
                format!("卸载器未成功完成（代码 {code}），已跳过自动清理。")
            }
            Language::En => format!(
                "The uninstaller did not finish successfully (code {code}); automatic cleanup was skipped."
            ),
            Language::Ja => format!(
                "アンインストーラーが正常に完了しませんでした（コード {code}）。自動削除はスキップされました。"
            ),
        }
    }

    pub fn app_scan_progress_detail(&self, found: usize, path: Option<&str>) -> String {
        match (self.lang, path) {
            (Language::Zh, Some(p)) => format!("正在扫描应用… 已发现 {found} 个 · {p}"),
            (Language::Zh, None) => format!("正在扫描应用… 已发现 {found} 个"),
            (Language::En, Some(p)) => format!("Scanning apps… {found} found · {p}"),
            (Language::En, None) => format!("Scanning apps… {found} found"),
            (Language::Ja, Some(p)) => format!("アプリをスキャン中… {found} 件検出 · {p}"),
            (Language::Ja, None) => format!("アプリをスキャン中… {found} 件検出"),
        }
    }

    // ── HUD / startup / cleanup / large files / process ──────────────────

    pub fn startup_disable_confirm_title(&self) -> &'static str {
        self.t(
            "禁用系统启动项？",
            "Disable system startup item?",
            "システム起動項目を無効化しますか？",
        )
    }

    pub fn startup_disable_confirm_body(&self, name: &str) -> String {
        match self.lang {
            Language::Zh => format!(
                "将禁用「{name}」的系统级启动配置（LaunchAgent / 注册表等）。这会影响开机自启，确认继续？"
            ),
            Language::En => format!(
                "Disable the system-level startup entry for “{name}” (LaunchAgent / registry, etc.). This affects auto-start at login. Continue?"
            ),
            Language::Ja => format!(
                "「{name}」のシステムレベルの起動設定（LaunchAgent / レジストリ等）を無効化します。ログイン時の自動起動に影響します。続けますか？"
            ),
        }
    }

    pub fn view_failed_details(&self) -> &'static str {
        self.t("查看失败明细", "View failure details", "失敗の詳細を表示")
    }

    pub fn cleanup_failed_details_title(&self) -> &'static str {
        self.t(
            "最近一次清理的失败明细",
            "Last cleanup failure details",
            "前回クリーンの失敗詳細",
        )
    }

    pub fn cleanup_failed_section(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("清理失败 {count} 项"),
            Language::En => format!("{count} item(s) failed to clean"),
            Language::Ja => format!("削除に失敗 {count} 件"),
        }
    }

    pub fn cleanup_protected_section(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("受系统保护而跳过 {count} 项"),
            Language::En => format!("{count} item(s) skipped (OS-protected)"),
            Language::Ja => format!("OS 保護のためスキップ {count} 件"),
        }
    }

    pub fn cleanup_no_failures(&self) -> &'static str {
        self.t(
            "本次清理没有失败或被跳过的项目。",
            "No failed or skipped items in this cleanup.",
            "今回のクリーンで失敗・スキップされた項目はありません。",
        )
    }

    pub fn confirm_cleanup_all_body(
        &self,
        count: usize,
        bytes: u64,
        dry_run: bool,
        soft_delete: bool,
        days: u32,
    ) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if dry_run => {
                format!("将试运行全部已选的 {count} 项（含其他分类，{size}），不会改动任何文件")
            }
            Language::Zh if soft_delete => format!(
                "将把全部已选的 {count} 项（含其他分类，{size}）移入回收区，空间暂不释放；{days} 天后自动清除"
            ),
            Language::Zh => format!(
                "将永久删除全部已选的 {count} 项（含其他分类，{size}），立即释放空间，且不可撤销"
            ),
            Language::En if dry_run => format!(
                "Dry run for all {count} checked item(s) ({size}), including ones outside this view; nothing changes"
            ),
            Language::En if soft_delete => format!(
                "Move all {count} checked item(s) ({size}), including ones outside this view, to the recovery area; space is not freed yet, auto-purged after {days} days"
            ),
            Language::En => format!(
                "Permanently delete all {count} checked item(s) ({size}), including ones outside this view; space is freed immediately and this cannot be undone"
            ),
            Language::Ja if dry_run => format!(
                "選択済みの全 {count} 件（この画面外を含む、{size}）を試運転します。何も変更されません"
            ),
            Language::Ja if soft_delete => format!(
                "選択済みの全 {count} 件（この画面外を含む、{size}）を復元エリアへ移動します。容量は未解放で、{days} 日後に自動削除されます"
            ),
            Language::Ja => format!(
                "選択済みの全 {count} 件（この画面外を含む、{size}）を完全に削除します。容量はすぐに解放され、元に戻せません"
            ),
        }
    }

    pub fn large_files_select_all(&self) -> &'static str {
        self.t("全选", "Select all", "すべて選択")
    }

    pub fn large_files_selected(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("已选 {count} 个文件"),
            Language::En => format!("{count} file(s) selected"),
            Language::Ja => format!("{count} 件選択"),
        }
    }

    pub fn large_files_delete_selected(&self) -> &'static str {
        self.t("删除所选", "Delete selected", "選択項目を削除")
    }

    pub fn confirm_delete_files_title(&self) -> &'static str {
        self.t(
            "删除所选文件？",
            "Delete selected files?",
            "選択したファイルを削除しますか？",
        )
    }

    pub fn confirm_delete_files_body(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => {
                format!("即将删除 {count} 个文件。默认移入应用回收区，可在设置中恢复。")
            }
            Language::En => format!(
                "Delete {count} file(s). They move to the in-app recovery area by default and can be restored in Settings."
            ),
            Language::Ja => format!(
                "{count} 件のファイルを削除します。既定ではアプリ内復元エリアへ移動し、設定から復元できます。"
            ),
        }
    }

    pub fn process_select_all(&self) -> &'static str {
        self.t("全选本页", "Select this view", "この画面を全選択")
    }

    pub fn process_kill_selected(&self) -> &'static str {
        self.t(
            "结束所选进程",
            "End selected processes",
            "選択したプロセスを終了",
        )
    }

    pub fn process_selected_count(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("已选 {count} 个进程"),
            Language::En => format!("{count} process(es) selected"),
            Language::Ja => format!("{count} 個のプロセスを選択"),
        }
    }

    pub fn confirm_kill_selected_title(&self) -> &'static str {
        self.t(
            "批量结束进程？",
            "End selected processes?",
            "選択したプロセスを終了しますか？",
        )
    }

    pub fn confirm_kill_selected_body(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("将向 {count} 个进程发送结束信号。未保存的工作可能丢失。"),
            Language::En => {
                format!("Send a terminate signal to {count} process(es). Unsaved work may be lost.")
            }
            Language::Ja => format!(
                "{count} 個のプロセスに終了信号を送ります。未保存の作業は失われる可能性があります。"
            ),
        }
    }
}

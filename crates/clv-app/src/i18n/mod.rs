//! Application UI internationalization (zh / en / ja).

mod labels;

pub use labels::*;

use clv_core::{
    AppSettings, CleanupReport, FailureReason, Language, OperationOutcome, PrivacyKind,
    PrivacyReport, ScanCoverage, format_bytes, resolve_language, tr,
};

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

/// Which "not counted" cause a number belongs to. Kept as a typed value so the
/// label can never be attached to the wrong count when the line is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CoverageCount {
    Permission,
    Read,
    Other,
    Excluded,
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
            AppPage::Analysis => self.t("空间分析", "Space Analysis", "スペース分析"),
            AppPage::Apps => self.t("应用清理", "App Cleanup", "アプリクリーンアップ"),
            AppPage::Privacy => self.privacy_title(),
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

    pub fn detail_rule_impact(&self) -> &'static str {
        self.t("删除后影响", "What changes after deletion", "削除後の影響")
    }

    pub fn more_impact_notes(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {count} 条影响说明"),
            Language::En => en_count(count, "more impact note", "more impact notes"),
            Language::Ja => format!("他 {count} 件の影響説明"),
        }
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

    pub fn theme_defender_name(&self) -> &'static str {
        self.t("守护蓝", "Defender Blue", "ディフェンダーブルー")
    }

    pub fn theme_blossom_name(&self) -> &'static str {
        self.t("樱花粉", "Cherry Blossom", "桜ピンク")
    }

    pub fn theme_neon_name(&self) -> &'static str {
        self.t("霓虹活力", "Neon Pulse", "ネオンパルス")
    }

    pub fn theme_aurora_name(&self) -> &'static str {
        self.t("极光薄荷", "Aurora Mint", "オーロラミント")
    }

    pub fn theme_fluent_name(&self) -> &'static str {
        self.t("Fluent 蓝", "Fluent Blue", "Fluentブルー")
    }

    pub fn theme_system_name(&self) -> &'static str {
        self.t("跟随系统", "Follow system", "システムに従う")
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

    pub fn about_tagline(&self) -> &'static str {
        self.t(
            "轻量、快速、可逆的系统清理与磁盘空间管理工具",
            "Fast, lightweight, reversible cleanup and disk space management",
            "高速・軽量・取り消し可能なクリーニングとディスク管理",
        )
    }

    pub fn about_website_title(&self) -> &'static str {
        self.t("官方网站", "Official Website", "公式サイト")
    }

    pub fn about_github_title(&self) -> &'static str {
        self.t("GitHub 仓库", "GitHub Repository", "GitHub リポジトリ")
    }

    pub fn about_system_info_title(&self) -> &'static str {
        self.t("系统信息", "System Information", "システム情報")
    }

    pub fn about_system_info_desc(&self) -> &'static str {
        self.t(
            "当前设备与运行环境概览",
            "Current device and runtime environment",
            "現在のデバイスと実行環境の概要",
        )
    }

    pub fn about_system_os(&self) -> &'static str {
        self.t("操作系统", "Operating System", "OS")
    }

    pub fn about_system_kernel(&self) -> &'static str {
        self.t("内核版本", "Kernel Version", "カーネルバージョン")
    }

    pub fn about_system_arch(&self) -> &'static str {
        self.t("系统架构", "Architecture", "アーキテクチャ")
    }

    pub fn about_system_cpu(&self) -> &'static str {
        self.t("处理器", "Processor", "プロセッサー")
    }

    pub fn about_system_memory(&self) -> &'static str {
        self.t("内存", "Memory", "メモリ")
    }

    pub fn about_system_host(&self) -> &'static str {
        self.t("设备名称", "Device Name", "デバイス名")
    }

    pub fn about_supported_stacks_desc(&self) -> &'static str {
        self.t(
            "覆盖常见开发栈与系统缓存目录",
            "Covers common developer stacks and system cache folders",
            "一般的な開発スタックとシステムキャッシュをカバー",
        )
    }

    pub fn about_footer(&self) -> &'static str {
        self.t(
            "基于 Rust 构建 · MIT 许可证",
            "Built with Rust · MIT License",
            "Rust 製 · MIT ライセンス",
        )
    }

    pub fn app_version(&self) -> String {
        format!("v{}", env!("CARGO_PKG_VERSION"))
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
            Language::En => format!("{} cleanable", en_items(count)),
            Language::Ja => format!("{count} 件削除可能"),
        }
    }

    /// Secondary line on the dashboard tile: the amount deliberately kept out
    /// of the primary "safe" number.
    pub fn caution_reclaimable_hint(&self, bytes: &str, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {bytes} · {count} 项"),
            Language::En => format!("+{bytes} · {count} items"),
            Language::Ja => format!("別に {bytes} · {count} 件"),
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

    /// Dashboard tile hint: the count alone does not say what is counted.
    pub fn startup_tile_hint(&self) -> &'static str {
        self.t(
            "随系统启动",
            "Starts with the system",
            "システム起動時に開始",
        )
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

    pub fn feature_startup(&self) -> &'static str {
        self.t(
            "管理登录启动项，减轻开机负担",
            "Manage login startup items",
            "ログイン起動項目を管理し、起動負荷を軽減",
        )
    }

    // ── Activity history (dashboard card) ───────────────────────────────

    pub fn history_card_title(&self) -> &'static str {
        self.t("最近操作", "Recent Activity", "最近の操作")
    }

    pub fn no_activity_yet(&self) -> String {
        match self.lang {
            Language::Zh => "尚无操作记录".to_string(),
            Language::En => "No activity yet".to_string(),
            Language::Ja => "操作の記録はまだありません".to_string(),
        }
    }

    /// The audit trail could not be written. Worth a status line: the run
    /// itself succeeded, but its undo record is missing.
    pub fn history_save_failed(&self, error: &str) -> String {
        match self.lang {
            Language::Zh => format!("操作记录保存失败：{error}"),
            Language::En => format!("Could not save the activity record: {error}"),
            Language::Ja => format!("操作履歴を保存できませんでした：{error}"),
        }
    }

    // ── Activity record file recovery ────────────────────────────────────

    /// The old history file could not be read and was preserved under another
    /// name. The trail starts empty, but nothing was thrown away.
    pub fn history_load_recovered(&self, backup: &str) -> String {
        match self.lang {
            Language::Zh => {
                format!("操作记录文件无法读取，已备份为 {backup}，正在使用新的记录。")
            }
            Language::En => {
                format!(
                    "The activity file could not be read; it was kept as {backup} and a new one was started."
                )
            }
            Language::Ja => {
                format!(
                    "操作履歴を読み取れなかったため {backup} に退避し、新しい履歴を使用します。"
                )
            }
        }
    }

    /// Same situation as [`Self::history_load_recovered`], but the file could be
    /// neither read nor moved aside — so this session will not write at all
    /// rather than overwrite the only copy of the trail.
    pub fn history_load_blocked(&self) -> &'static str {
        self.t(
            "操作记录文件无法读取，也无法备份；为免覆盖原文件，本次不会写入新的记录。",
            "The activity file could not be read or backed up; nothing new will be written so the original is not overwritten.",
            "操作履歴を読み取ることも退避することもできませんでした。元のファイルを上書きしないよう、今回は新しい記録を書き込みません。",
        )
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
                "Cleaned {freed_7d} in the last 7 days ({pending} pending), {}",
                en_count(cleanups, "run", "runs")
            ),
            (Language::En, None) => {
                format!(
                    "Cleaned {freed_7d} in the last 7 days, {}",
                    en_count(cleanups, "run", "runs")
                )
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
                "{size} ({}) is still in the recovery area. The space returns to the system only after a permanent delete.",
                en_items(count)
            ),
            Language::Ja => format!(
                "復元エリアに {size}（{count} 件）残っています。完全削除して初めて容量がシステムに戻ります。"
            ),
        }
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
                "This permanently deletes {} ({size}) and cannot be undone. Continue?",
                en_items(count)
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
            Language::En => {
                format!(
                    "Permanently deleted {}, {size} actually freed",
                    en_items(removed)
                )
            }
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
                    format!(
                        "Freed {size}; {} could not be deleted due to permissions",
                        en_items(count)
                    )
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
                "Permanently deleted {}, {size} actually freed; {volumes} is not mounted and was not cleaned",
                en_items(removed)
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
                "Freed {size}; {} remain in recovery areas; {volumes} is not mounted, reconnect it to finish",
                en_items(remaining)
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
            Language::En => format!("{label}: {size} ({})", en_items(count)),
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
            Language::En => en_count(count, "cleanup", "cleanups"),
            Language::Ja => format!("{count} 回削除"),
        }
    }

    pub fn history_7d_detail(&self, success: usize, failed: usize) -> String {
        if failed == 0 {
            match self.lang {
                Language::Zh => format!("全部成功，共清理 {success} 项"),
                Language::En => format!("All {} cleaned successfully", en_items(success)),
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
            Language::En => format!("Hidden {} for review ({bytes})", en_items(count)),
            Language::Ja => format!("要確認 {count} 件（{bytes}）を非表示中"),
        }
    }

    pub fn safety_included_banner(&self, count: usize, bytes: &str) -> String {
        match self.lang {
            Language::Zh => format!("已包含 {count} 个需确认项（{bytes}）"),
            Language::En => format!("Including {} for review ({bytes})", en_items(count)),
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
            Language::Zh => format!("已隐藏 {count} 项受保护内容"),
            Language::En => format!("{} hidden (protected)", en_items(count)),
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
            Language::En => format!("{} protected from bulk selection", en_items(count)),
            Language::Ja => format!("保護項目（{count} 件）は一括選択の対象外です"),
        }
    }

    pub fn hidden_selection_hint(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {count} 项在其他分类中已勾选，本次不清理"),
            Language::En => format!(
                "{} checked outside this view won't be cleaned",
                en_items(count)
            ),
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

    pub fn items_filtered_summary(&self, total: usize, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("当前筛选 {total} 项 · {size}"),
            Language::En => format!("{total} in current filter · {size}"),
            Language::Ja => format!("現在の絞り込み {total} 件 · {size}"),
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
        soft_delete: bool,
        days: u32,
    ) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if soft_delete => format!(
                "将把 {count} 项（{size}）移入回收区，空间暂不释放；{days} 天后自动清除，可在首页最近删除中还原"
            ),
            Language::Zh => format!("将永久删除 {count} 项（{size}），立即释放空间，且不可撤销"),
            Language::En if soft_delete => format!(
                "Move {} ({size}) to the recovery area; space is not freed yet. Auto-purged after {days} days, restorable from Recently deleted on the dashboard until then",
                en_items(count)
            ),
            Language::En => format!(
                "Permanently delete {} ({size}); space is freed immediately and this cannot be undone",
                en_items(count)
            ),
            Language::Ja if soft_delete => format!(
                "{count} 件（{size}）を復元エリアへ移動します。容量はすぐには解放されず、{days} 日後に自動削除されます（ホームの最近の削除から復元可能）"
            ),
            Language::Ja => format!(
                "{count} 件（{size}）を完全に削除します。容量はすぐに解放され、元に戻せません"
            ),
        }
    }

    /// One line in the cleanup confirmation when a known app is running. It
    /// says why some files may survive; it never blocks or cancels the run.
    /// `first` is a product name, `total` the number of known apps found.
    pub fn cleanup_running_apps_hint(&self, first: &str, total: usize) -> String {
        let total = total.max(1);
        if total == 1 {
            return match self.lang {
                Language::Zh => format!("{first} 正在运行，被占用的文件会保留"),
                Language::En => format!("{first} is running; files it holds will be kept"),
                Language::Ja => format!("{first} が実行中です。使用中のファイルは残ります"),
            };
        }
        match self.lang {
            Language::Zh => format!("{first} 等 {total} 个应用正在运行，被占用的文件会保留"),
            Language::En => {
                format!("{total} apps including {first} are running; files they hold will be kept")
            }
            Language::Ja => {
                format!("{first} など {total} 個のアプリが実行中です。使用中のファイルは残ります")
            }
        }
    }

    pub fn cleanup_ok_soft(&self) -> &'static str {
        self.t("移入回收区", "Move to Recycle", "復元エリアへ移動")
    }

    pub fn cleanup_ok_permanent(&self) -> &'static str {
        self.t("永久删除", "Delete Permanently", "完全に削除")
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

    /// Header action-area summary: the selected count and estimated space,
    /// always visible above the list instead of only in a bottom bar.
    pub fn header_selection_summary(&self, count: usize, bytes: u64, soft_delete: bool) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if soft_delete => {
                format!("已选 {count} 项 · 预计释放 {size}（移入回收区，空间暂不释放）")
            }
            Language::Zh => format!("已选 {count} 项 · 预计释放 {size}"),
            Language::En if soft_delete => format!(
                "{count} selected · est. {size} to free (moved to recovery area, not freed yet)"
            ),
            Language::En => format!("{count} selected · est. {size} to free"),
            Language::Ja if soft_delete => {
                format!("{count} 件選択 · 解放見込み {size}（復元エリアへ移動、容量は未解放）")
            }
            Language::Ja => format!("{count} 件選択 · 解放見込み {size}"),
        }
    }

    pub fn selected_summary(&self, count: usize, bytes: u64, soft_delete: bool) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if soft_delete => {
                format!("已选 {count} 项 · {size} · 移入回收区（空间暂不释放）")
            }
            Language::Zh => format!("已选 {count} 项 · {size} · 永久删除"),
            Language::En if soft_delete => {
                format!("{count} selected · {size} · to recycle area (space not freed yet)")
            }
            Language::En => format!("{count} selected · {size} · permanent delete"),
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
            "搜索名称、路径或技术栈…",
            "Search name, path, or stack…",
            "名前・パス・スタックで検索…",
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
            Language::En => en_count(total, "agent project", "agent projects"),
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
            "点击扫描，仅显示闲置的 Agent 项目",
            "Scan to list idle agent projects",
            "スキャンで未使用の Agent プロジェクトのみ表示",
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
            Language::Zh => format!("已扫描 {roots} 个根目录，未发现闲置项目"),
            Language::En => format!("Scanned {}; none idle", en_count(roots, "root", "roots")),
            Language::Ja => format!("ルート {roots} 件をスキャン、未使用なし"),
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
            Language::En => format!("{} · {high} high impact", en_items(count)),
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

    /// Short scan-start line. One line, no permission lecture: on macOS the
    /// guidance is long, rarely needed and belongs in a tooltip
    /// (`scan_permission_hint`).
    pub fn scan_start_message(&self) -> String {
        self.t("正在极速扫描…", "Fast scan in progress…", "高速スキャン中…")
            .to_string()
    }

    /// macOS-only permission guidance for a scan that appears stuck. `None` on
    /// other platforms, where there is nothing to explain.
    pub fn scan_permission_hint(&self) -> Option<&'static str> {
        #[cfg(target_os = "macos")]
        {
            Some(self.t(
                "若长时间无响应，请在「系统设置 → 隐私与安全性 → 完全磁盘访问权限」中授权本应用",
                "If it stalls, grant Full Disk Access in System Settings → Privacy & Security",
                "応答がない場合は「システム設定 → プライバシーとセキュリティ」でフルディスクアクセスを許可",
            ))
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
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
                format!(
                    "Last scan {time} · {} · {duration} · {skipped} skipped",
                    en_count(roots, "root", "roots")
                )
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
            Language::En => format!(
                "Scan complete, but {} could not be read",
                en_count(count, "path", "paths")
            ),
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
            Language::En => format!("Restored {}, {failed} failed", en_items(restored)),
            Language::Ja => format!("{restored} 件を復元、{failed} 件失敗"),
        }
    }

    /// `，N 项因 D: 无法建立回收区而未处理` — keeps a refused item visible in
    /// the summary so it is never silently dropped from the count.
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
                ", {} kept because {labels} cannot host a recovery area (originals untouched)",
                en_items(count)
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

    /// Completion toast title, chosen from the same verdict the history row
    /// stores. A run that ended up failing must not be titled "Cleanup
    /// Complete", and one the user stopped must not either.
    pub fn cleanup_toast_title(&self, outcome: OperationOutcome) -> &'static str {
        match outcome {
            OperationOutcome::Cancelled => self.cleanup_cancelled_title(),
            OperationOutcome::Failed => self.cleanup_failed_title(),
            OperationOutcome::Skipped => self.cleanup_skipped_title(),
            // Completed and Partial both finished; the body names the partial
            // case, and the toast is styled as a warning for it.
            _ => self.cleanup_complete_title(),
        }
    }

    pub fn cleanup_cancelled_title(&self) -> &'static str {
        self.t(
            "清理已取消",
            "Cleanup Cancelled",
            "削除はキャンセルされました",
        )
    }

    /// A run whose items were all refused before deletion removed nothing, but
    /// nothing failed either. Titled after what really happened so the toast and
    /// the history row use one verdict.
    pub fn cleanup_skipped_title(&self) -> &'static str {
        self.t(
            "清理已跳过",
            "Cleanup Skipped",
            "クリーンをスキップしました",
        )
    }

    pub fn cleanup_failed_title(&self) -> &'static str {
        self.t("清理失败", "Cleanup Failed", "クリーンに失敗しました")
    }

    /// Leading words for a cancelled run's summary. What did move is still
    /// reported (it really moved), but the sentence must not open with a
    /// completed-cleanup claim.
    pub fn cleanup_cancelled_prefix(&self) -> &'static str {
        self.t("已取消：", "Cancelled: ", "キャンセル済み：")
    }

    pub fn cleanup_complete_notification(
        &self,
        report: &CleanupReport,
        pending: bool,
        disk_free_delta: Option<i64>,
    ) -> String {
        self.cleanup_result_message(report, pending, disk_free_delta)
    }

    pub fn cleanup_summary(
        &self,
        report: &CleanupReport,
        pending: bool,
        disk_free_delta: Option<i64>,
    ) -> String {
        self.cleanup_result_message(report, pending, disk_free_delta)
    }

    /// Actual free-space change is measured separately from the scan-scope
    /// total because compression, snapshots, other processes and the recovery
    /// area can make the two differ. Never hide a missing measurement.
    ///
    /// A signed number (`-8.0 KB`) read like an error code rather than an
    /// answer, so the direction is spelled out in words. A *negative* delta is
    /// legitimate — the recovery area still holds the bytes, or another process
    /// wrote during the run — and must not look like a failed cleanup.
    fn disk_free_delta_text(&self, delta: Option<i64>) -> String {
        match delta {
            None => match self.lang {
                Language::Zh => "未测得".to_string(),
                Language::En => "not measured".to_string(),
                Language::Ja => "測定不可".to_string(),
            },
            Some(0) => match self.lang {
                Language::Zh => "0 B（无变化）".to_string(),
                Language::En => "0 B (no change)".to_string(),
                Language::Ja => "0 B（変化なし）".to_string(),
            },
            Some(delta) => {
                let size = format_bytes(delta.unsigned_abs());
                match (self.lang, delta > 0) {
                    (Language::Zh, true) => format!("增加 {size}"),
                    (Language::Zh, false) => format!("减少 {size}"),
                    (Language::En, true) => format!("up by {size}"),
                    (Language::En, false) => format!("down by {size}"),
                    (Language::Ja, true) => format!("{size} 増加"),
                    (Language::Ja, false) => format!("{size} 減少"),
                }
            }
        }
    }

    fn cleanup_result_message(
        &self,
        report: &CleanupReport,
        pending: bool,
        disk_free_delta: Option<i64>,
    ) -> String {
        let size = format_bytes(report.freed_bytes);
        let disk_delta = self.disk_free_delta_text(disk_free_delta);
        let mut failed_suffix = String::new();
        if let Some((path, reason)) = report.failed.first() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            // The dialog carries the raw OS text; the status bar names the
            // cause so a single line still fits at narrow widths.
            let kind = FailureReason::classify(path, reason);
            let cause = if kind == FailureReason::Other {
                reason.chars().take(60).collect::<String>()
            } else {
                self.cleanup_failure_kind_label(kind).to_string()
            };
            failed_suffix.push_str(&match self.lang {
                Language::Zh => format!("，{} 项失败（{}：{}）", report.failed.len(), cause, name),
                Language::En => format!(", {} failed ({}: {})", report.failed.len(), cause, name),
                Language::Ja => format!("、{} 件失敗（{}：{}）", report.failed.len(), cause, name),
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
            // One clause per cause instead of a blanket "sandbox container"
            // claim: the refusals include the app's own directory, recovery
            // areas, user exclusions and protected locations, and naming the
            // wrong one sends the user to the wrong place.
            let mut counts: Vec<(FailureReason, usize)> = Vec::new();
            for item in &report.protected {
                match counts.iter_mut().find(|(kind, _)| *kind == item.kind) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((item.kind, 1)),
                }
            }
            for (kind, count) in counts {
                failed_suffix.push_str(&self.cleanup_protected_suffix(kind, count));
            }
        }
        if !report.trash_unavailable.is_empty() {
            failed_suffix.push_str(&self.trash_unavailable_suffix(&report.trash_unavailable));
        }
        let failed_suffix = failed_suffix.as_str();
        let count = report.success_count;
        // A cancelled run leads with that fact: its record says 「已取消」, so
        // "cleanup finished" here would be the second verdict on one run.
        // Everything that did move is still stated (it is true and restorable).
        let head = if report.cancelled {
            self.cleanup_cancelled_prefix()
        } else if count > 0 && !report.failed.is_empty() {
            // Partial success is the case users misread as total success, so
            // name it up front instead of only appending a failure count.
            self.cleanup_partial_success_prefix()
        } else {
            ""
        };
        match (self.lang, pending) {
            (Language::Zh, true) => format!(
                "{head}扫描口径清理 {size}（已移入回收区，待永久释放），共 {count} 项；磁盘可用空间实际变化 {disk_delta}{failed_suffix}"
            ),
            (Language::Zh, false) => format!(
                "{head}扫描口径释放 {size}，共清理 {count} 项；磁盘可用空间实际变化 {disk_delta}{failed_suffix}"
            ),
            (Language::En, true) => format!(
                "{head}Scan-scope cleanup {size} (moved to the recovery area, pending permanent delete), {}; actual disk free space change {disk_delta}{failed_suffix}",
                en_items(count)
            ),
            (Language::En, false) => format!(
                "{head}Scan-scope freed {size}, {} cleaned; actual disk free space change {disk_delta}{failed_suffix}",
                en_items(count)
            ),
            (Language::Ja, true) => format!(
                "{head}スキャン口径 {size} を削除（復元エリアへ移動、完全削除待ち）、{count} 件；ディスク空き容量の実際の変化 {disk_delta}{failed_suffix}"
            ),
            (Language::Ja, false) => format!(
                "{head}スキャン口径で {size} を解放、{count} 件を削除；ディスク空き容量の実際の変化 {disk_delta}{failed_suffix}"
            ),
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

    pub fn large_files_title(&self) -> &'static str {
        self.t("大文件查找", "Large File Finder", "大容量ファイル検索")
    }

    /// Threshold shown as a chip next to the page title: numbers instead of a
    /// subtitle sentence. `format_bytes` renders `100.0 MB`; a chip reads
    /// better as `> 100 MB`, so the redundant `.0` is dropped.
    pub fn large_files_threshold_chip(&self, threshold: &str) -> String {
        format!("> {}", threshold.replace(".0 ", " "))
    }

    pub fn large_files_empty_title(&self) -> &'static str {
        self.t("暂无大文件", "No Large Files", "大容量ファイルなし")
    }

    pub fn large_files_empty_hint(&self) -> &'static str {
        self.t(
            "完成扫描后在此列出",
            "Listed after a health scan",
            "スキャン後に表示",
        )
    }

    pub fn large_files_empty_after_scan_title(&self) -> &'static str {
        self.t(
            "本次扫描未发现大文件",
            "No large files in this scan",
            "今回のスキャンで大容量ファイルは見つかりませんでした",
        )
    }

    pub fn large_files_empty_after_scan_hint(&self) -> String {
        match self.lang {
            Language::Zh => "可重新扫描或调整扫描目录".to_string(),
            Language::En => "Rescan or adjust scan paths".to_string(),
            Language::Ja => "再スキャンか対象変更をお試しください".to_string(),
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

    /// One line answering "what did this scan not look at?". Numbers over
    /// sentences: each part only appears when non-zero, user exclusions are
    /// listed next to real failures, and a capped error list switches the
    /// wording to a lower bound. `None` when the scan covered everything it
    /// was asked to (see `ScanCoverage::has_omissions`).
    ///
    /// The worst case (all four counts plus all three completion flags) would
    /// wrap to two lines at the 1024px floor, so the two tail counts merge into
    /// one segment and the three flags into one `/`-joined clause. See
    /// `worst_case_coverage_line_fits_one_line`.
    pub fn scan_coverage_line(&self, coverage: &ScanCoverage) -> Option<String> {
        if !coverage.has_omissions() {
            return None;
        }
        let counts_raw = [
            (coverage.permission_denied, CoverageCount::Permission),
            (coverage.read_errors, CoverageCount::Read),
            (coverage.other_errors, CoverageCount::Other),
            (coverage.excluded, CoverageCount::Excluded),
        ];
        let mut counts: Vec<String> = counts_raw
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, kind)| self.coverage_count(*n, *kind))
            .collect();
        if counts.len() > 3 {
            // Keep the two most actionable causes separate; merge the tail so
            // four counts never cost four labels.
            let tail: usize = counts_raw.iter().skip(2).map(|(n, _)| *n).sum();
            counts.truncate(2);
            counts.push(match self.lang {
                Language::Zh => format!("其他/排除 {tail} 项"),
                Language::En => format!("{tail} other/excluded"),
                Language::Ja => format!("その他/除外 {tail} 件"),
            });
        }

        let mut parts = counts;
        let mut flags: Vec<&'static str> = Vec::new();
        if coverage.cancelled {
            flags.push(self.t("已取消", "cancelled", "中止"));
        }
        if coverage.budget_exceeded {
            flags.push(self.t("超出时间预算", "over budget", "時間超過"));
        }
        if coverage.sizes_truncated {
            flags.push(self.t("部分尺寸偏低", "sizes low", "サイズ過小"));
        }
        match flags.len() {
            0 => {}
            // Three full flags are the one combination that breaks the line;
            // compressed they keep the meaning and cost one segment.
            3 => parts.push(match self.lang {
                Language::Zh => "已取消/超时/偏低".to_string(),
                Language::En => "cancelled/over budget/low sizes".to_string(),
                Language::Ja => "中止/時間超過/過小".to_string(),
            }),
            _ => parts.extend(flags.into_iter().map(str::to_string)),
        }
        let head = if coverage.errors_capped {
            self.t(
                "本次至少未统计",
                "At least not counted",
                "少なくとも今回未集計",
            )
        } else {
            self.t("本次未统计", "Not counted", "今回未集計")
        };
        let separator = match self.lang {
            Language::En => ": ",
            Language::Zh | Language::Ja => "：",
        };
        Some(format!("{head}{separator}{}", parts.join(" · ")))
    }

    fn coverage_count(&self, n: usize, kind: CoverageCount) -> String {
        match (self.lang, kind) {
            (Language::Zh, CoverageCount::Permission) => format!("权限拒绝 {n} 项"),
            (Language::Zh, CoverageCount::Read) => format!("读取失败 {n} 项"),
            (Language::Zh, CoverageCount::Other) => format!("其他 {n} 项"),
            (Language::Zh, CoverageCount::Excluded) => format!("已排除 {n} 项"),
            (Language::En, CoverageCount::Permission) => format!("{n} permission denied"),
            (Language::En, CoverageCount::Read) => format!("{n} read failed"),
            (Language::En, CoverageCount::Other) => format!("{n} other"),
            (Language::En, CoverageCount::Excluded) => format!("{n} excluded"),
            (Language::Ja, CoverageCount::Permission) => format!("権限拒否 {n} 件"),
            (Language::Ja, CoverageCount::Read) => format!("読み取り失敗 {n} 件"),
            (Language::Ja, CoverageCount::Other) => format!("その他 {n} 件"),
            (Language::Ja, CoverageCount::Excluded) => format!("除外済み {n} 件"),
        }
    }

    pub fn installer_cache_not_elevated(&self) -> &'static str {
        self.t(
            "未以管理员身份运行 · 安装包缓存未列出",
            "Not elevated · installer cache not listed",
            "管理者権限なし · インストーラーキャッシュは非表示",
        )
    }

    /// Single-line banner when both elevation notices would otherwise be
    /// concatenated: four short fragments wrap to two lines at 1024px.
    pub fn admin_combined_hint(&self) -> &'static str {
        self.t(
            "缺少管理员权限 · 安装包缓存与部分项目未处理",
            "Not elevated · installer cache and some items skipped",
            "管理者権限なし · キャッシュと一部項目は未処理",
        )
    }

    pub fn installer_cache_incomplete(&self) -> &'static str {
        self.t(
            "安装包清单读取不完整 · 本次不列出缓存项",
            "Installer inventory incomplete · nothing listed this scan",
            "インストーラー一覧が不完全 · 今回は非表示",
        )
    }

    pub fn installer_cache_busy(&self) -> &'static str {
        self.t(
            "安装或更新进行中 · 本次不列出缓存项",
            "Install or update in progress · nothing listed this scan",
            "インストール／更新中 · 今回は非表示",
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
                "{} need administrator rights to be removed. Restart as administrator to retry.",
                en_items(count)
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
            "有项目因缺少管理员权限未删除 · 请重启后重试",
            "Some items were kept (admin rights) · restart to retry",
            "管理者権限がなく未削除の項目あり · 再起動後に再試行",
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

    // ── Recycle area (soft delete) ───────────────────────────────────────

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

    // ── Privacy (traces view) ────────────────────────────────────────────

    pub fn nav_privacy(&self) -> &'static str {
        self.t("隐私", "Privacy", "プライバシー")
    }

    pub fn privacy_title(&self) -> &'static str {
        self.t("隐私痕迹", "Privacy Traces", "プライバシーの痕跡")
    }

    pub fn privacy_subtitle(&self) -> &'static str {
        self.t(
            "本机上的 Agent 会话、终端历史与最近文件记录。",
            "Agent sessions, terminal history and recent-file shortcuts on this machine.",
            "この PC 上の Agent セッション、ターミナル履歴、最近使ったファイルの記録。",
        )
    }

    /// The one-line warning next to the title. The confirmation dialog repeats
    /// it as its first sentence; nothing else on the page explains it, because
    /// a second paragraph would read as a second policy.
    pub fn privacy_irreversible_note(&self) -> &'static str {
        self.t("不可恢复", "Irreversible", "取り消せません")
    }

    pub fn privacy_scan(&self) -> &'static str {
        self.t("扫描痕迹", "Scan traces", "痕跡をスキャン")
    }

    pub fn privacy_scan_again(&self) -> &'static str {
        self.t("重新扫描", "Scan again", "再スキャン")
    }

    pub fn privacy_scanning(&self) -> &'static str {
        self.t(
            "正在扫描痕迹…",
            "Scanning traces…",
            "痕跡をスキャンしています…",
        )
    }

    pub fn privacy_empty_title(&self) -> &'static str {
        self.t(
            "没有找到可清理的痕迹",
            "No traces found",
            "削除できる痕跡はありません",
        )
    }

    pub fn privacy_kind_label(&self, kind: PrivacyKind) -> &'static str {
        match kind {
            PrivacyKind::AgentSessions => {
                self.t("Agent 会话", "Agent sessions", "Agent セッション")
            }
            PrivacyKind::TerminalHistory => {
                self.t("终端历史", "Terminal history", "ターミナル履歴")
            }
            PrivacyKind::RecentFiles => self.t("最近文件", "Recent files", "最近使ったファイル"),
        }
    }

    pub fn privacy_selected(&self, count: usize, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("{count} 条 · {size}"),
            Language::En => format!("{} · {size}", en_count(count, "trace", "traces")),
            Language::Ja => format!("{count} 件 · {size}"),
        }
    }

    pub fn privacy_delete(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("删除 {count} 条痕迹"),
            Language::En => format!("Delete {}", en_count(count, "trace", "traces")),
            Language::Ja => format!("{count} 件の痕跡を削除"),
        }
    }

    pub fn privacy_confirm_title(&self) -> &'static str {
        self.t(
            "永久删除这些痕迹？",
            "Delete these traces permanently?",
            "これらの痕跡を完全に削除しますか？",
        )
    }

    /// Label of the one destructive button in the app. Deliberately not the
    /// generic "OK": the click cannot be undone, and the button must say so.
    pub fn privacy_confirm_action(&self) -> &'static str {
        self.t("永久删除", "Delete permanently", "完全に削除")
    }

    /// The dialog is the only gate, so its first sentence is the truth about
    /// what happens to the files: no recovery area, no restore.
    pub fn privacy_confirm_body(&self, count: usize, size: &str) -> String {
        match self.lang {
            Language::Zh => format!(
                "此操作不可恢复。选中的 {count} 条痕迹（{size}）会被直接删除，不进入回收区。"
            ),
            Language::En => format!(
                "This cannot be undone. The {} you selected ({size}) are deleted outright, with no recovery area.",
                en_count(count, "trace", "traces")
            ),
            Language::Ja => format!(
                "この操作は取り消せません。選択した {count} 件（{size}）は直接削除され、復元領域には移動しません。"
            ),
        }
    }

    pub fn privacy_toast_title(&self, outcome: OperationOutcome) -> &'static str {
        match outcome {
            OperationOutcome::Completed => {
                self.t("痕迹已清理", "Traces removed", "痕跡を削除しました")
            }
            OperationOutcome::Partial => self.t(
                "隐私清理部分完成",
                "Traces partly removed",
                "痕跡を一部削除しました",
            ),
            OperationOutcome::Failed => self.t(
                "隐私清理失败",
                "Privacy cleanup failed",
                "痕跡の削除に失敗しました",
            ),
            OperationOutcome::Skipped => self.t(
                "隐私清理已跳过",
                "Privacy cleanup skipped",
                "痕跡の削除をスキップしました",
            ),
            OperationOutcome::Cancelled => self.t(
                "隐私清理已取消",
                "Privacy cleanup cancelled",
                "痕跡の削除をキャンセルしました",
            ),
            OperationOutcome::Unknown | OperationOutcome::HandedOver => self.t(
                "隐私清理结束",
                "Privacy cleanup finished",
                "痕跡の削除が終了しました",
            ),
        }
    }

    /// Completion sentence. Leads with the trace count: privacy value is
    /// measured in traces, not bytes.
    pub fn privacy_result_message(&self, report: &PrivacyReport) -> String {
        let size = format_bytes(report.freed_bytes);
        let failed = report.failed.len();
        let protected = report.protected.len();
        match self.lang {
            Language::Zh => {
                if report.success_count == 0 && failed == 0 && protected == 0 {
                    return "没有删除任何痕迹".into();
                }
                let mut text = format!("已删除 {} 条，释放 {size}", report.success_count);
                if protected > 0 {
                    text.push_str(&format!("，{protected} 条被跳过"));
                }
                if failed > 0 {
                    text.push_str(&format!("，{failed} 条失败"));
                }
                text
            }
            Language::En => {
                if report.success_count == 0 && failed == 0 && protected == 0 {
                    return "No traces were removed".into();
                }
                let mut text = format!(
                    "{}, {size} freed",
                    en_count(report.success_count, "trace", "traces")
                );
                if protected > 0 {
                    text.push_str(&format!(", {protected} skipped"));
                }
                if failed > 0 {
                    text.push_str(&format!(", {}", en_count(failed, "failure", "failures")));
                }
                text
            }
            Language::Ja => {
                if report.success_count == 0 && failed == 0 && protected == 0 {
                    return "痕跡は削除されませんでした".into();
                }
                let mut text =
                    format!("{} 件を削除し、{size} を解放しました", report.success_count);
                if protected > 0 {
                    text.push_str(&format!("。{protected} 件はスキップ"));
                }
                if failed > 0 {
                    text.push_str(&format!("。{failed} 件は失敗"));
                }
                text
            }
        }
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
            "为每个目录选择要保护的功能；三个范围全部关闭即移除该目录",
            "Choose which features each folder is hidden from; turn all three off to remove the row",
            "フォルダごとに保護する機能を選びます。3 つすべてをオフにすると行が削除されます",
        )
    }

    /// Scope chips on one exclusion row. Product-approved labels.
    pub fn settings_exclude_scope_cleanup(&self) -> &'static str {
        self.t("清理", "Cleanup", "クリーン")
    }

    pub fn settings_exclude_scope_large_files(&self) -> &'static str {
        self.t("大文件", "Large files", "大きいファイル")
    }

    pub fn settings_exclude_scope_analysis(&self) -> &'static str {
        self.t("空间分析", "Space analysis", "容量分析")
    }

    pub fn settings_exclude_add(&self) -> &'static str {
        self.t(
            "添加排除目录…",
            "Add Excluded Folder…",
            "除外フォルダを追加…",
        )
    }

    pub fn settings_exclude_remove(&self) -> &'static str {
        self.t("移除", "Remove", "削除")
    }

    pub fn settings_exclude_empty_hint(&self) -> &'static str {
        self.t(
            "尚未排除任何目录",
            "No excluded folders yet",
            "除外フォルダはまだありません",
        )
    }

    pub fn exclude_folders_added(&self) -> &'static str {
        self.t(
            "已添加排除目录",
            "Excluded folders added",
            "除外フォルダを追加しました",
        )
    }

    pub fn pick_exclude_folders_title(&self) -> &'static str {
        self.t(
            "选择要排除的文件夹",
            "Choose Folders to Exclude",
            "除外するフォルダを選択",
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

    /// Same entry for a run with no real failure: everything was refused
    /// before deletion, so "failure details" would invent one.
    pub fn view_skipped_details(&self) -> &'static str {
        self.t(
            "查看跳过明细",
            "View skipped details",
            "スキップの詳細を表示",
        )
    }

    /// Shared by the Clean page (the run that just finished) and the History
    /// page (an older record), so nothing here may say "the last run".
    pub fn cleanup_failed_details_title(&self) -> &'static str {
        self.t(
            "清理失败明细",
            "Cleanup failure details",
            "クリーンの失敗詳細",
        )
    }

    /// A run can end with zero failures and only refused items (e.g. the whole
    /// selection was excluded). The dialog then shows skipped groups alone, so
    /// calling it "failure details" would invent a failure that never happened.
    pub fn cleanup_skipped_details_title(&self) -> &'static str {
        self.t(
            "已跳过明细",
            "Skipped item details",
            "スキップした項目の詳細",
        )
    }

    /// Subtitle of the failure details dialog. Deliberately count-only: the
    /// dialog title already says "cleanup failure details", so repeating
    /// "cleanup failed N items" underneath it reads like two different verdicts
    /// stacked on one run.
    pub fn cleanup_failed_count(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("{count} 项"),
            Language::En => en_items(count),
            Language::Ja => format!("{count} 件"),
        }
    }

    /// Human label for one structured failure cause.
    pub fn cleanup_failure_kind_label(&self, kind: FailureReason) -> &'static str {
        match kind {
            FailureReason::Busy => self.t("文件被占用", "File in use", "ファイル使用中"),
            FailureReason::PermissionDenied => {
                self.t("权限不足", "Permission denied", "権限がありません")
            }
            FailureReason::Protected => self.t("系统保护", "Protected by the OS", "OS による保護"),
            FailureReason::NotFound => self.t("已不存在", "No longer exists", "存在しません"),
            FailureReason::Changed => {
                self.t("内容已变化", "Contents changed", "内容が変更されました")
            }
            FailureReason::AppOwned => {
                self.t("应用自身目录", "This app's own data", "アプリ自身のデータ")
            }
            FailureReason::RecoveryArea => self.t("恢复区内", "Recovery area", "復元エリア内"),
            FailureReason::UserExcluded => self.t("排除列表", "Excluded by you", "除外リスト"),
            FailureReason::ProtectedLocation => {
                self.t("受保护位置", "Protected location", "保護された場所")
            }
            FailureReason::Other => self.t("其他原因", "Other reason", "その他の理由"),
        }
    }

    /// Group header for the failure list: cause + count.
    pub fn cleanup_failure_group_title(&self, kind: FailureReason, count: usize) -> String {
        let label = self.cleanup_failure_kind_label(kind);
        match self.lang {
            Language::Zh => format!("{label} · {count} 项"),
            Language::En => format!("{label} · {}", en_items(count)),
            Language::Ja => format!("{label} · {count} 件"),
        }
    }

    /// One actionable next step per cause, shown under the group header.
    pub fn cleanup_failure_hint(&self, kind: FailureReason) -> &'static str {
        match kind {
            FailureReason::Busy => self.t(
                "关闭占用该文件的程序后重新扫描并重试。",
                "Close the program using these files, then rescan and retry.",
                "ファイルを使用しているプログラムを閉じて、再スキャンしてから再試行してください。",
            ),
            FailureReason::PermissionDenied => self.t(
                "以管理员身份重启后重试；仍失败时请检查文件权限。",
                "Restart as administrator and retry; if it still fails, check the file permissions.",
                "管理者として再起動して再試行してください。それでも失敗する場合はファイルの権限を確認してください。",
            ),
            FailureReason::Protected => self.t(
                "系统保护这些路径：请在访达 / 资源管理器中手动处理。",
                "The OS protects these paths: remove them manually in Finder / Explorer.",
                "OS が保護しているパスです。Finder / エクスプローラーで手動で削除してください。",
            ),
            FailureReason::NotFound => self.t(
                "扫描后文件已被移走，重新扫描即可，无需重试。",
                "The item moved after the scan; rescan instead of retrying.",
                "スキャン後に移動された項目です。再スキャンしてください。",
            ),
            FailureReason::Changed => self.t(
                "清理过程中内容发生变化，重新扫描后再试。",
                "The contents changed during cleanup; rescan and try again.",
                "クリーン中に内容が変化しました。再スキャンしてから再試行してください。",
            ),
            FailureReason::AppOwned => self.t(
                "这是本应用自己的配置 / 数据目录，不能删除；如需重置，请在设置中恢复默认值。",
                "This is this app's own config or data directory; reset it from Settings instead of deleting it.",
                "アプリ自身の設定・データディレクトリのため削除できません。リセットする場合は設定から既定値に戻してください。",
            ),
            FailureReason::RecoveryArea => self.t(
                "该路径位于恢复区（可撤销的删除记录）内，不能清理；如需永久删除，请在首页点「立即永久释放」。",
                "The path is inside a recovery area holding undo records; use Delete Permanently on the dashboard instead.",
                "復元エリア（元に戻せる削除記録）内のパスのためクリーンできません。完全削除はホームの「完全削除」から行ってください。",
            ),
            FailureReason::UserExcluded => self.t(
                "该路径在你的排除列表中；如确实要清理，先在设置中移除这条排除。",
                "The path is in your exclusion list; remove that entry in Settings before cleaning it.",
                "除外リストに含まれるパスです。クリーンする場合は設定で除外を解除してください。",
            ),
            FailureReason::ProtectedLocation => self.t(
                "该位置属于系统或受清理规则保护，无法清理。",
                "The location belongs to the system or is protected by a cleanup rule.",
                "システムまたはクリーンルールで保護されている場所のため削除できません。",
            ),
            FailureReason::Other => self.t(
                "展开原始信息排查；反复失败时重新扫描后再试。",
                "Check the raw message; rescan and retry if it keeps failing.",
                "元のメッセージを確認してください。繰り返し失敗する場合は再スキャンしてから再試行してください。",
            ),
        }
    }

    /// Explicit partial-success sentence: some items were removed, some were
    /// not. Used at the top of the failure details dialog.
    pub fn cleanup_partial_summary(&self, success: usize, failed: usize) -> String {
        match self.lang {
            Language::Zh => format!("部分完成：成功 {success} 项，失败 {failed} 项"),
            Language::En => format!("Partially completed: {success} succeeded, {failed} failed"),
            Language::Ja => format!("一部完了：{success} 件成功、{failed} 件失敗"),
        }
    }

    /// Short prefix used in the status bar when a cleanup only partly ran.
    pub fn cleanup_partial_success_prefix(&self) -> &'static str {
        self.t("部分完成：", "Partially completed: ", "一部完了：")
    }

    /// Heading of the "skipped before deletion" block. Neutral on purpose: a
    /// refusal is not necessarily the OS protecting something (it can be the
    /// app's own directory, a recovery area or the user's exclusion list), so
    /// the wording must stay true on every platform.
    pub fn cleanup_protected_section(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("已跳过 {count} 项"),
            Language::En => format!("{} skipped", en_items(count)),
            Language::Ja => format!("スキップ {count} 件"),
        }
    }

    /// One clause per skipped cause, appended to the single-line completion
    /// summary. Grouped rather than "N were kept" so the reason is visible
    /// without opening the details dialog; the macOS sandbox case keeps its
    /// original sentence because only macOS can produce it.
    pub fn cleanup_protected_suffix(&self, kind: FailureReason, count: usize) -> String {
        match kind {
            FailureReason::Protected => match self.lang {
                Language::Zh => {
                    format!("，{count} 项沙盒容器受 macOS 保护未能删除（可在访达中手动删除）")
                }
                Language::En => format!(
                    ", {} protected by macOS (delete in Finder)",
                    en_count(count, "sandbox container", "sandbox containers")
                ),
                Language::Ja => format!(
                    "、{count} 件のサンドボックスコンテナは macOS に保護され削除できません（Finder で削除してください）"
                ),
            },
            FailureReason::AppOwned => match self.lang {
                Language::Zh => format!("，{count} 项属于本应用的配置或数据目录，已跳过"),
                Language::En => format!(
                    ", {} skipped: this app's own config or data",
                    en_items(count)
                ),
                Language::Ja => {
                    format!("、{count} 件はアプリ自身の設定・データのためスキップしました")
                }
            },
            FailureReason::RecoveryArea => match self.lang {
                Language::Zh => format!("，{count} 项位于恢复区内，已跳过"),
                Language::En => {
                    format!(", {} skipped: inside a recovery area", en_items(count))
                }
                Language::Ja => format!("、{count} 件は復元エリア内のためスキップしました"),
            },
            FailureReason::UserExcluded => match self.lang {
                Language::Zh => format!("，{count} 项在排除列表中，已跳过"),
                Language::En => {
                    format!(", {} skipped: in your exclusion list", en_items(count))
                }
                Language::Ja => format!("、{count} 件は除外リストにあるためスキップしました"),
            },
            FailureReason::ProtectedLocation => match self.lang {
                Language::Zh => format!("，{count} 项位于受保护位置，已跳过"),
                Language::En => format!(", {} skipped: protected location", en_items(count)),
                Language::Ja => format!("、{count} 件は保護された場所のためスキップしました"),
            },
            _ => {
                let label = self.cleanup_failure_kind_label(kind);
                match self.lang {
                    Language::Zh => format!("，{count} 项因{label}未能删除"),
                    Language::En => format!(", {} not removed ({label})", en_items(count)),
                    Language::Ja => {
                        format!("、{count} 件は{label}のため削除できませんでした")
                    }
                }
            }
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
        soft_delete: bool,
        days: u32,
    ) -> String {
        let size = approx_bytes(self.lang, bytes);
        match self.lang {
            Language::Zh if soft_delete => format!(
                "将把全部已选的 {count} 项（含其他分类，{size}）移入回收区，空间暂不释放；{days} 天后自动清除"
            ),
            Language::Zh => format!(
                "将永久删除全部已选的 {count} 项（含其他分类，{size}），立即释放空间，且不可撤销"
            ),
            Language::En if soft_delete => format!(
                "Move all of these {} ({size}), including ones outside this view, to the recovery area; space is not freed yet, auto-purged after {days} days",
                en_items(count)
            ),
            Language::En => format!(
                "Permanently delete all of these {} ({size}), including ones outside this view; space is freed immediately and this cannot be undone",
                en_items(count)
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
            Language::En => format!("{} selected", en_count(count, "file", "files")),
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
            Language::En => {
                let (pronoun, verb) = if count == 1 {
                    ("It", "moves")
                } else {
                    ("They", "move")
                };
                format!(
                    "Delete {}. {pronoun} {verb} to the in-app recovery area by default and can be restored in Settings.",
                    en_count(count, "file", "files")
                )
            }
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

    /// Confirmation label for the end-process dialogs: the verb that names the
    /// destructive action, not a bare "OK". Mirrors the privacy dialog, whose
    /// confirm button already reads 永久删除 / Delete Permanently.
    pub fn confirm_end_process_ok(&self) -> &'static str {
        self.t("结束进程", "End process", "終了する")
    }

    // ── Space analysis (drill-down folder view) ──────────────────────────

    pub fn nav_analysis(&self) -> &'static str {
        self.t("空间", "Space", "容量")
    }

    pub fn analysis_title(&self) -> &'static str {
        self.t("空间分析", "Space Analysis", "スペース分析")
    }

    pub fn analysis_start(&self) -> &'static str {
        self.t("开始分析", "Analyze", "分析を開始")
    }

    pub fn analysis_rescan(&self) -> &'static str {
        self.t("重新分析", "Analyze again", "再分析")
    }

    pub fn analysis_analyzing(&self) -> &'static str {
        self.t("正在分析文件夹…", "Analyzing folders…", "フォルダを分析中…")
    }

    pub fn analysis_analyzing_hint(&self) -> &'static str {
        self.t(
            "大目录可能需要几十秒，期间其他页面仍可操作",
            "Large folders can take a while — the rest of the app stays usable",
            "大きなフォルダでは時間がかかりますが、他の画面は操作できます",
        )
    }

    pub fn analysis_empty_title(&self) -> &'static str {
        self.t("尚未分析", "Nothing analyzed yet", "まだ分析していません")
    }

    pub fn analysis_empty_hint(&self) -> &'static str {
        self.t(
            "统计用户目录下文件夹和文件的占用，可逐层下钻查看",
            "Measures folder and file sizes under your home directory so you can drill down",
            "ホームディレクトリ内のフォルダとファイルの容量を集計し、階層をたどれます",
        )
    }

    /// Not a breadcrumb "up": the walk itself is long (40k directories on a
    /// slow disk), so the running state needs a way out.
    pub fn analysis_cancel(&self) -> &'static str {
        self.t("取消分析", "Cancel", "中止")
    }

    /// Shown under the summary when the walk stopped on request: the numbers
    /// are real measurements of what was visited, but only a floor.
    pub fn analysis_cancelled_notice(&self) -> &'static str {
        self.t(
            "分析已取消，数字为已测量部分的下限",
            "Analysis cancelled — these are lower bounds",
            "分析を中止しました。容量は測定済み範囲の下限値です",
        )
    }

    /// First breadcrumb segment: the home folder's own name ("Tusa") means
    /// nothing without this label.
    pub fn analysis_home_root(&self) -> &'static str {
        self.t("用户目录", "Home", "ホーム")
    }

    pub fn analysis_empty_folder(&self) -> &'static str {
        self.t(
            "这个文件夹是空的",
            "This folder is empty",
            "このフォルダは空です",
        )
    }

    pub fn analysis_no_match(&self) -> &'static str {
        self.t(
            "没有匹配的文件夹或文件",
            "No matching folders or files",
            "一致するフォルダ・ファイルはありません",
        )
    }

    pub fn analysis_search_placeholder(&self) -> &'static str {
        self.t(
            "搜索文件夹或文件",
            "Search folders and files",
            "フォルダとファイルを検索",
        )
    }

    pub fn analysis_sort_size(&self) -> &'static str {
        self.t("大小", "Size", "サイズ")
    }

    pub fn analysis_sort_name(&self) -> &'static str {
        self.t("名称", "Name", "名前")
    }

    /// Page-level body switch: the measured list or the treemap. Short enough
    /// for a two-segment control at the 1024px minimum width.
    pub fn analysis_view_list(&self) -> &'static str {
        self.t("列表", "List", "リスト")
    }

    pub fn analysis_view_graphic(&self) -> &'static str {
        self.t("图形", "Chart", "グラフ")
    }

    /// The graphic view draws at most `ANALYSIS_MAX_CHILDREN` blocks; when the
    /// folder has more, one line above the canvas says what is kept and what is
    /// folded into the total. Both numbers lead the sentence.
    pub fn analysis_graphic_capped(&self, shown: usize, hidden: usize) -> String {
        match self.lang {
            Language::Zh => format!("{shown} 项封顶，另有 {hidden} 项计入合计"),
            Language::En => format!(
                "{shown} max, {} in the total",
                en_count(hidden, "more subfolder", "more subfolders")
            ),
            Language::Ja => format!("{shown} 件まで、残り {hidden} 件は合計に含む"),
        }
    }

    /// After a delete the measured sizes are no longer verified; say so
    /// instead of showing numbers that silently went stale.
    pub fn analysis_stale_notice(&self) -> &'static str {
        self.t(
            "已删除部分内容，大小尚未重新校验",
            "Some content was deleted — sizes are no longer verified",
            "一部の内容を削除したため、容量は再検証されていません",
        )
    }

    /// Current-level summary line: counts first, size last — the size is also
    /// shown on the rows, so it should not lead. Both counts describe what
    /// lives directly in this folder (subfolders + direct files).
    pub fn analysis_summary(&self, dirs: usize, files: usize, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("本层 {dirs} 个文件夹 · {files} 个文件 · 合计 {size}"),
            Language::En => format!(
                "This level: {} · {} · {size} total",
                en_count(dirs, "folder", "folders"),
                en_count(files, "file", "files")
            ),
            Language::Ja => format!("この階層: {dirs} フォルダ · {files} ファイル · 合計 {size}"),
        }
    }

    pub fn analysis_row_meta(&self, files: usize, dirs: usize) -> String {
        match self.lang {
            Language::Zh => format!("{files} 个文件 · {dirs} 个子文件夹"),
            Language::En => format!(
                "{} · {}",
                en_count(files, "file", "files"),
                en_count(dirs, "subfolder", "subfolders")
            ),
            Language::Ja => format!("{files} ファイル · {dirs} サブフォルダ"),
        }
    }

    /// Meta line for a direct file row: the icon and row shape already say
    /// "file", this keeps the same two-column rhythm as folder rows.
    pub fn analysis_row_file_meta(&self) -> &'static str {
        self.t("文件", "File", "ファイル")
    }

    pub fn analysis_share(&self, share: f32) -> String {
        format!("{}%", (share * 100.).round() as i64)
    }

    pub fn analysis_partial_hint(&self) -> &'static str {
        self.t(
            "部分内容无法读取，占用为下限",
            "Some content could not be read — this size is a lower bound",
            "一部を読み取れないため、容量は下限値です",
        )
    }

    /// Nothing failed; the walk simply stops at its depth / child caps, so the
    /// size is a lower bound for a structural reason. Muted, not a warning.
    pub fn analysis_partial_capped(&self) -> &'static str {
        self.t(
            "更深层内容未展开，占用为下限",
            "Deeper content not expanded — this size is a lower bound",
            "より深い階層は未展開のため、容量は下限値です",
        )
    }

    pub fn analysis_hidden_children(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {count} 个子文件夹未列出（已计入合计）"),
            Language::En => format!(
                "{} not listed (already in the total)",
                en_count(count, "more subfolder", "more subfolders")
            ),
            Language::Ja => format!("他 {count} 件のサブフォルダは未表示（合計には含まれます）"),
        }
    }

    pub fn analysis_hidden_files(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("另有 {count} 个文件未列出（已计入合计）"),
            Language::En => format!(
                "{} not listed (already in the total)",
                en_count(count, "more file", "more files")
            ),
            Language::Ja => format!("他 {count} 件のファイルは未表示（合計には含まれます）"),
        }
    }

    /// One-line space change above the list: "较 3 天前 +1.2 GB".
    /// `days = None` means the baseline was measured earlier the same day, so
    /// "0 天前" never appears. `amount` already carries its sign and, when
    /// either side is a lower bound, the approximate word.
    pub fn analysis_space_delta_since(&self, days: Option<i64>, amount: &str) -> String {
        match (self.lang, days) {
            (Language::Zh, Some(days)) => format!("较 {days} 天前 {amount}"),
            (Language::Zh, None) => format!("较今天 {amount}"),
            (Language::En, Some(1)) => format!("{amount} vs 1 day ago"),
            (Language::En, Some(days)) => format!("{amount} vs {days} days ago"),
            (Language::En, None) => format!("{amount} vs earlier today"),
            (Language::Ja, Some(days)) => format!("{days} 日前より {amount}"),
            (Language::Ja, None) => format!("今日より {amount}"),
        }
    }

    /// Prefix for a difference whose sides are lower bounds. The true change
    /// can be larger or smaller, so it is approximate, never "at least" — that
    /// direction is only valid for growth against an exact baseline.
    pub fn analysis_space_delta_about(&self) -> &'static str {
        self.t("约", "about", "約")
    }

    /// One inline child change: "node_modules +820 MB".
    pub fn analysis_space_delta_child(&self, name: &str, amount: &str) -> String {
        format!("{name} {amount}")
    }

    /// The mark set spans folders and both view modes, so the count and the
    /// total describe everything marked, not just the rows on screen.
    pub fn analysis_selected(&self, count: usize, size: &str) -> String {
        match self.lang {
            Language::Zh => format!("已标记 {count} 项 · 约 {size}"),
            Language::En => format!("{count} marked · about {size}"),
            Language::Ja => format!("{count} 件をマーク · 約 {size}"),
        }
    }

    /// Visible entry point on the breadcrumb row: opens the folder on screen,
    /// root or drilled in.
    pub fn analysis_open_folder(&self) -> &'static str {
        self.t("打开当前文件夹", "Open this folder", "このフォルダを開く")
    }

    /// Row and tile context menu: add this folder or file to the delete batch.
    pub fn analysis_menu_mark(&self) -> &'static str {
        self.t("标记删除", "Mark for deletion", "削除対象にする")
    }

    /// Same menu entry once the folder is already in the batch.
    pub fn analysis_menu_unmark(&self) -> &'static str {
        self.t("取消标记", "Unmark", "マークを解除")
    }

    /// Empties the mark set without deleting anything.
    pub fn analysis_clear_marks(&self) -> &'static str {
        self.t("清除标记", "Clear marks", "マークをすべて解除")
    }

    pub fn analysis_delete_marked(&self) -> &'static str {
        self.t("删除已标记", "Delete marked", "マーク分を削除")
    }

    pub fn analysis_confirm_title(&self) -> &'static str {
        self.t(
            "删除已标记的内容？",
            "Delete the marked items?",
            "マークした項目を削除しますか？",
        )
    }

    /// The destructive footer button names its action. "OK" says nothing about
    /// what is about to leave the disk; the process and privacy confirmations
    /// name theirs too.
    pub fn analysis_confirm_delete(&self) -> &'static str {
        self.t("删除", "Delete", "削除")
    }

    /// `restorable` mirrors the cleanup settings: the body must not promise a
    /// recovery area the executor will not use.
    ///
    /// The sentence names the Home page's recovery card, because that is where
    /// the restore button lives — the previous wording pointed at Settings,
    /// where there is no such action. Kept short enough for one line at the
    /// dialog's width.
    pub fn analysis_confirm_body(&self, count: usize, size: &str, restorable: bool) -> String {
        match (self.lang, restorable) {
            (Language::Zh, true) => {
                format!("共 {count} 项、约 {size}，移入回收区，可在首页恢复。")
            }
            (Language::Zh, false) => {
                format!("共 {count} 项、约 {size}，将被永久删除，无法恢复。")
            }
            (Language::En, true) => format!(
                "{}, about {size} — moved to the recovery area, restorable from Home.",
                en_items(count)
            ),
            (Language::En, false) => format!(
                "{}, about {size}. Permanently deleted and cannot be restored.",
                en_items(count)
            ),
            (Language::Ja, true) => {
                format!("{count} 件・約 {size}。回復エリアへ移動し、ホーム画面から復元できます。")
            }
            (Language::Ja, false) => {
                format!("{count} 件・約 {size}。完全に削除され、復元できません。")
            }
        }
    }

    /// Folded tail of the confirm dialog's item list. These are hand-picked
    /// folders and files with no rule table behind them, so the dialog names
    /// what is about to go instead of only counting it.
    pub fn analysis_confirm_more(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("等 {count} 项"),
            Language::En => format!("and {count} more"),
            Language::Ja => format!("他 {count} 件"),
        }
    }

    /// Header chip: the count is a number, the reason lives in the dialog.
    pub fn analysis_coverage_chip(&self, total: usize) -> String {
        match self.lang {
            Language::Zh => format!("未计入 · {total}"),
            Language::En => format!("Not counted · {total}"),
            Language::Ja => format!("未計上 · {total}"),
        }
    }

    /// Chip used when nothing failed but the walk was capped, so the sizes are
    /// lower bounds. No number: the cap count is in the thousands and would
    /// read as a failure.
    pub fn analysis_coverage_details(&self) -> &'static str {
        self.t("覆盖说明", "Coverage details", "カバレッジ詳細")
    }

    pub fn analysis_coverage_title(&self) -> &'static str {
        self.t(
            "未完全计入的部分",
            "What was not counted",
            "計上できなかった内容",
        )
    }

    pub fn analysis_coverage_intro(&self) -> &'static str {
        self.t(
            "以下内容没有计入容量数字，实际占用可能更大。",
            "The sizes above exclude the following, so the real usage may be larger.",
            "以下の内容は容量に含まれていないため、実際の使用量はより大きい可能性があります。",
        )
    }

    pub fn analysis_omit_permission(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("访问被拒绝 · {count} 处"),
            Language::En => format!("Permission denied · {count}"),
            Language::Ja => format!("アクセス拒否 · {count} 件"),
        }
    }

    pub fn analysis_omit_read_errors(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("读取错误 · {count} 处"),
            Language::En => format!("Read errors · {count}"),
            Language::Ja => format!("読み取りエラー · {count} 件"),
        }
    }

    pub fn analysis_omit_links(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("链接 / 挂载点（未跟随） · {count} 处"),
            Language::En => format!("Links / mount points (not followed) · {count}"),
            Language::Ja => format!("リンク・マウントポイント（追跡せず） · {count} 件"),
        }
    }

    pub fn analysis_omit_listings(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("子项过多的文件夹（只列最大的 64 项） · {count} 处"),
            Language::En => format!("Folders with too many children (largest 64 listed) · {count}"),
            Language::Ja => format!("子項目が多すぎるフォルダ（最大 64 件のみ表示） · {count} 件"),
        }
    }

    pub fn analysis_omit_depth(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("超过 6 层、未继续展开的目录 · {count} 处"),
            Language::En => format!("Deeper than 6 levels, not expanded · {count}"),
            Language::Ja => format!("6 階層を超え展開しなかったディレクトリ · {count} 件"),
        }
    }

    pub fn analysis_omit_other(&self, count: usize) -> String {
        match self.lang {
            Language::Zh => format!("其他跳过项 · {count} 处"),
            Language::En => format!("Other skipped entries · {count}"),
            Language::Ja => format!("その他のスキップ · {count} 件"),
        }
    }

    pub fn analysis_omit_budget(&self) -> &'static str {
        self.t(
            "目录数量达到上限，剩余目录未分析",
            "Directory limit reached — the rest was not analyzed",
            "ディレクトリ数の上限に達し、残りは分析していません",
        )
    }

    pub fn analysis_elevated_state(&self) -> &'static str {
        self.t(
            "当前以管理员身份运行",
            "Running as administrator",
            "管理者として実行中",
        )
    }

    pub fn analysis_standard_state(&self) -> &'static str {
        self.t(
            "当前为标准用户；部分系统目录需要管理员权限",
            "Running as a standard user — some system folders need administrator rights",
            "標準ユーザーで実行中。一部のシステムフォルダには管理者権限が必要です",
        )
    }

    pub fn analysis_relaunch_elevated(&self) -> &'static str {
        self.t(
            "以管理员身份重启",
            "Restart as administrator",
            "管理者として再起動",
        )
    }

    pub fn analysis_failed_title(&self) -> &'static str {
        self.t("分析失败", "Analysis failed", "分析に失敗しました")
    }

    pub fn analysis_scan_failed(&self, reason: &str) -> String {
        match self.lang {
            Language::Zh => format!("原因：{reason}"),
            Language::En => format!("Reason: {reason}"),
            Language::Ja => format!("原因：{reason}"),
        }
    }
}

/// English count of items. Chinese and Japanese do not inflect, so only the
/// English branches use this — "1 item(s)" is the one place our text visibly
/// reads like a form letter.
fn en_items(count: usize) -> String {
    if count == 1 {
        "1 item".to_string()
    } else {
        format!("{count} items")
    }
}

/// Same idea for every other counted noun. `plural` is spelled out instead of
/// appended with "(s)" so a single file never reads "1 file(s)".
fn en_count(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn report(success: usize, failed: Vec<(PathBuf, String)>) -> CleanupReport {
        CleanupReport {
            freed_bytes: success as u64 * 1024,
            success_count: success,
            successful_paths: Vec::new(),
            failed,
            protected: Vec::new(),
            elevation_required: false,
            trashed: Vec::new(),
            trashed_entries: Vec::new(),
            trash_unavailable: Vec::new(),
            cancelled: false,
        }
    }

    #[test]
    fn partial_success_is_named_before_the_numbers() {
        let failed = vec![(
            PathBuf::from("C:\\temp\\locked.log"),
            "The process cannot access the file because it is being used by another process. (os error 32)"
                .to_string(),
        )];
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            let message =
                i18n.cleanup_result_message(&report(2, failed.clone()), false, Some(2048));
            assert!(
                message.starts_with(i18n.cleanup_partial_success_prefix()),
                "{lang:?}: {message}"
            );
            // The status bar names the cause instead of pasting the raw OS text.
            assert!(
                message.contains(i18n.cleanup_failure_kind_label(FailureReason::Busy)),
                "{lang:?}: {message}"
            );
            assert!(!message.contains("os error 32"), "{lang:?}: {message}");
        }
    }

    /// Refusals are policy decisions, not macOS sandboxes. The completion
    /// sentence must name the real cause and must never send a Windows user to
    /// Finder; the genuine sandbox case keeps its original wording.
    #[test]
    fn refused_items_name_their_real_cause() {
        use clv_core::cleanup::ProtectedItem;

        let mut refused = report(1, Vec::new());
        refused.protected = vec![
            ProtectedItem {
                path: PathBuf::from("/home/me/.config/clv3000-plus"),
                reason: "pre-delete validation: path overlaps this app's config".into(),
                kind: FailureReason::AppOwned,
            },
            ProtectedItem {
                path: PathBuf::from("/home/me/private"),
                reason: "pre-delete validation: path is under a directory the user excluded".into(),
                kind: FailureReason::UserExcluded,
            },
        ];

        let en = I18n { lang: Language::En };
        let message = en.cleanup_result_message(&refused, false, None);
        assert!(
            message.contains("this app's own config or data"),
            "the app-owned refusal is named: {message}"
        );
        assert!(
            message.contains("in your exclusion list"),
            "the user exclusion is named: {message}"
        );
        for forbidden in ["macOS", "Finder", "sandbox", "OS-protected"] {
            assert!(
                !message.contains(forbidden),
                "a policy refusal must not mention {forbidden}: {message}"
            );
        }

        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            for kind in [
                FailureReason::AppOwned,
                FailureReason::RecoveryArea,
                FailureReason::UserExcluded,
                FailureReason::ProtectedLocation,
            ] {
                let clause = i18n.cleanup_protected_suffix(kind, 2);
                for forbidden in ["macOS", "Finder", "sandbox", "沙盒", "访达", "受系统保护"]
                {
                    assert!(
                        !clause.contains(forbidden),
                        "{lang:?}/{kind:?}: {clause} mentions {forbidden}"
                    );
                }
            }
            // The skipped block heading is neutral too.
            let heading = i18n.cleanup_protected_section(2);
            for forbidden in ["macOS", "Finder", "OS-protected", "受系统保护", "OS 保護"] {
                assert!(
                    !heading.contains(forbidden),
                    "{lang:?}: {heading} mentions {forbidden}"
                );
            }
        }

        // macOS sandbox containers keep the sentence they always had (the count
        // now inflects instead of printing "container(s)").
        assert!(
            en.cleanup_protected_suffix(FailureReason::Protected, 1)
                .contains("1 sandbox container protected by macOS")
        );
        assert!(
            en.cleanup_protected_suffix(FailureReason::Protected, 3)
                .contains("3 sandbox containers protected by macOS")
        );
    }

    #[test]
    fn failure_details_subtitle_is_count_only() {
        let en = I18n { lang: Language::En };
        assert_eq!(en.cleanup_failed_count(1), "1 item");
        assert_eq!(en.cleanup_failed_count(3), "3 items");
        assert!(!en.cleanup_failed_count(1).contains("failed"));
    }

    /// A run whose every item was refused before deletion has no failure, so
    /// the row must still reach the dialog (it holds the paths) but neither the
    /// entry point nor the dialog title may claim a failure happened.
    #[test]
    fn all_refused_runs_link_as_skipped_not_failed() {
        let en = I18n { lang: Language::En };
        let link = en.view_skipped_details();
        assert!(!link.contains("fail"), "{link}");
        assert!(!en.cleanup_skipped_details_title().contains("failure"));
    }

    /// Privacy wording has three hard rules: the confirmation leads with
    /// "irreversible", a skipped run never says "failed", and every count
    /// inflects instead of printing "trace(s)".
    #[test]
    fn privacy_wording_is_irreversible_and_never_borrows_cleanup_failure_words() {
        let mut refused = PrivacyReport::default();
        refused.attempted_count = 1;
        refused.protected.push(clv_core::cleanup::ProtectedItem {
            path: PathBuf::from("C:\\Users\\me\\.zsh_history"),
            reason: "pre-delete validation: path is under a directory the user excluded".into(),
            kind: FailureReason::UserExcluded,
        });

        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            let marker = match lang {
                Language::Zh => "不可恢复",
                Language::En => "cannot be undone",
                Language::Ja => "取り消せません",
            };
            let confirm_action = match lang {
                Language::Zh => "永久删除",
                Language::En => "Delete permanently",
                Language::Ja => "完全に削除",
            };
            let body = i18n.privacy_confirm_body(3, "1.5 MB");
            let first = body.split(['。', '.']).next().unwrap_or_default();
            assert!(
                first.contains(marker),
                "{lang:?}: the first sentence must say it is irreversible: {body:?}"
            );
            assert!(
                body.contains("3") && body.contains("1.5 MB"),
                "{lang:?}: the dialog must show the count and the size: {body:?}"
            );

            // A refused-only run is skipped, not failed, in the toast and in
            // the completion sentence.
            let skipped_title = i18n.privacy_toast_title(OperationOutcome::Skipped);
            let skip_word = match lang {
                Language::Zh => "跳过",
                Language::En => "skipped",
                Language::Ja => "スキップ",
            };
            assert!(
                skipped_title.contains(skip_word),
                "{lang:?}: {skipped_title:?} must say skipped"
            );
            let message = i18n.privacy_result_message(&refused);
            for banned in ["失败", "failed", "Failed", "失敗"] {
                assert!(
                    !message.contains(banned),
                    "{lang:?}: {message:?} calls a refused run a failure"
                );
            }

            // The completion sentence carries the same count word as the
            // button and the history row: "2 条", not a bare "2".
            let mut done = PrivacyReport::default();
            done.success_count = 2;
            done.freed_bytes = 2048;
            let count_word = match lang {
                Language::Zh => "2 条，释放",
                Language::En => "2 traces, ",
                Language::Ja => "2 件を削除",
            };
            let done_message = i18n.privacy_result_message(&done);
            assert!(
                done_message.contains(count_word),
                "{lang:?}: {done_message:?} must say {count_word:?}"
            );

            // One destructive button, one wording: the dialog never says a
            // generic "OK" over an irreversible click.
            assert_eq!(i18n.privacy_confirm_action(), confirm_action);
        }

        // No "(s)" placeholder and no "1 traces".
        let en = I18n { lang: Language::En };
        assert_eq!(en.privacy_delete(1), "Delete 1 trace");
        assert_eq!(en.privacy_delete(2), "Delete 2 traces");
        assert_eq!(en.privacy_selected(1, "1.0 KB"), "1 trace · 1.0 KB");
        for text in [
            en.privacy_delete(2),
            en.privacy_selected(2, "1.0 KB"),
            en.privacy_result_message(&PrivacyReport::default()),
        ] {
            assert!(!text.contains("(s)"), "{text:?}");
        }
    }

    /// One run, four surfaces (toast title, page entry, dialog title, completion
    /// sentence). They must all agree that a skipped run is not a failed one, in
    /// every language.
    #[test]
    fn a_skipped_run_says_skipped_everywhere() {
        // The completion sentence for a refused-only run is a fifth surface:
        // it must not append a failure clause either.
        let mut refused = report(0, Vec::new());
        refused.protected = vec![clv_core::cleanup::ProtectedItem {
            path: PathBuf::from("C:\\Users\\me\\secret"),
            reason: "pre-delete validation: path is under a directory the user excluded".into(),
            kind: FailureReason::UserExcluded,
        }];
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            let surfaces = [
                i18n.cleanup_toast_title(OperationOutcome::Skipped)
                    .to_string(),
                i18n.view_skipped_details().to_string(),
                i18n.cleanup_skipped_details_title().to_string(),
                i18n.cleanup_result_message(&refused, false, None),
            ];
            for text in &surfaces {
                for banned in ["失败", "failed", "Failed", "失敗"] {
                    assert!(
                        !text.contains(banned),
                        "{lang:?}: {text:?} claims a failure for a skipped run"
                    );
                }
            }
            // The failed surfaces still say failed, so the two verdicts stay
            // distinguishable instead of collapsing into one neutral word.
            let failure_word = match lang {
                Language::Zh => "失败",
                Language::En => "failed",
                Language::Ja => "失敗",
            };
            assert!(
                i18n.cleanup_toast_title(OperationOutcome::Failed)
                    .to_lowercase()
                    .contains(failure_word),
                "{lang:?}: the failed toast must still say failed"
            );
            assert_ne!(
                i18n.cleanup_toast_title(OperationOutcome::Skipped),
                i18n.cleanup_toast_title(OperationOutcome::Failed)
            );
        }
    }

    #[test]
    fn full_success_has_no_partial_prefix() {
        let i18n = I18n { lang: Language::Zh };
        let message = i18n.cleanup_result_message(&report(3, Vec::new()), false, Some(3072));
        assert!(!message.contains(i18n.cleanup_partial_success_prefix()));
        assert!(message.contains("共清理 3 项"));
    }

    /// A run the user stopped is not a completed one. The completion sentence
    /// and the toast title must agree with the 「已取消」 history row, while the
    /// bytes and items that really did move are still reported.
    #[test]
    fn cancelled_runs_report_as_cancelled() {
        let mut cancelled = report(2, Vec::new());
        cancelled.cancelled = true;
        let mut cancelled_with_failure = report(
            1,
            vec![(
                PathBuf::from("C:\\temp\\locked.log"),
                "The process cannot access the file because it is being used by another process. (os error 32)"
                    .to_string(),
            )],
        );
        cancelled_with_failure.cancelled = true;

        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            for pending in [false, true] {
                let message = i18n.cleanup_result_message(&cancelled, pending, Some(2048));
                assert!(
                    message.starts_with(i18n.cleanup_cancelled_prefix()),
                    "{lang:?}/{pending}: {message}"
                );
                // What moved is real and restorable: the size stays.
                assert!(
                    message.contains(&format_bytes(cancelled.freed_bytes)),
                    "{lang:?}/{pending}: {message}"
                );
                assert!(
                    message.contains("2") || message.contains("2 件"),
                    "{lang:?}/{pending}: {message}"
                );
                // A stopped run must not claim completion.
                assert!(
                    !message.contains(i18n.cleanup_partial_success_prefix()),
                    "{lang:?}/{pending}: {message}"
                );
            }

            let with_failure =
                i18n.cleanup_result_message(&cancelled_with_failure, false, Some(2048));
            assert!(
                with_failure.starts_with(i18n.cleanup_cancelled_prefix()),
                "{lang:?}: {with_failure}"
            );
            assert!(
                with_failure.contains(i18n.cleanup_failure_kind_label(FailureReason::Busy)),
                "{lang:?}: {with_failure}"
            );

            assert_ne!(
                i18n.cleanup_toast_title(OperationOutcome::Cancelled),
                i18n.cleanup_complete_title(),
                "{lang:?}: a cancelled run must not be titled as a completed cleanup"
            );
            assert_eq!(
                i18n.cleanup_toast_title(OperationOutcome::Completed),
                i18n.cleanup_complete_title()
            );
            assert_eq!(
                i18n.cleanup_toast_title(OperationOutcome::Cancelled),
                i18n.cleanup_cancelled_title()
            );
            // A run that removed nothing must not wear the completion title.
            assert_eq!(
                i18n.cleanup_toast_title(OperationOutcome::Failed),
                i18n.cleanup_failed_title()
            );
            assert_ne!(
                i18n.cleanup_toast_title(OperationOutcome::Failed),
                i18n.cleanup_complete_title(),
                "{lang:?}: a failed run must not be titled as a completed cleanup"
            );
        }
    }

    #[test]
    fn coverage_line_stays_silent_unless_something_was_skipped() {
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            assert!(i18n.scan_coverage_line(&ScanCoverage::default()).is_none());
            // User exclusions are a choice: reported alongside a real gap, not
            // as a reason to add a footer line of their own.
            let excluded_only = ScanCoverage {
                excluded: 4,
                ..Default::default()
            };
            assert!(
                i18n.scan_coverage_line(&excluded_only).is_none(),
                "{lang:?}"
            );
        }
    }

    #[test]
    fn coverage_line_lists_counts_and_flags_a_capped_error_list() {
        let coverage = ScanCoverage {
            permission_denied: 3,
            read_errors: 2,
            excluded: 1,
            sizes_truncated: true,
            ..Default::default()
        };
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            let line = i18n.scan_coverage_line(&coverage).unwrap();
            assert!(line.contains('3') && line.contains('2'), "{lang:?}: {line}");
            // Every language joins the same three-to-four parts.
            assert_eq!(line.matches('·').count(), 3, "{lang:?}: {line}");
            assert!(!line.contains("至少") || lang == Language::Zh);
        }

        let capped = ScanCoverage {
            permission_denied: 200,
            errors_capped: true,
            ..Default::default()
        };
        let zh = I18n { lang: Language::Zh }
            .scan_coverage_line(&capped)
            .unwrap();
        assert!(zh.contains("至少"), "{zh}");
        let en = I18n { lang: Language::En }
            .scan_coverage_line(&capped)
            .unwrap();
        assert!(en.starts_with("At least"), "{en}");
    }

    /// `font_meta` is 12px; at the 1024px minimum width the footer has roughly
    /// 760px, i.e. ~122 half-widths. The worst case must stay on one line, so
    /// the compress path (tail counts merged, three flags joined) is locked in.
    #[test]
    fn worst_case_coverage_line_fits_one_line() {
        let worst = ScanCoverage {
            permission_denied: 120,
            read_errors: 12,
            other_errors: 8,
            excluded: 44,
            cancelled: true,
            budget_exceeded: true,
            sizes_truncated: true,
            errors_capped: true,
            ..Default::default()
        };
        let display_width =
            |s: &str| -> usize { s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum() };
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            let line = i18n.scan_coverage_line(&worst).unwrap();
            let width = display_width(&line);
            assert!(
                width <= 122,
                "{lang:?}: {width} half-widths exceeds the 1024px one-line budget: {line}"
            );
            // Compression must not lose the counts themselves.
            for n in ["120", "12", "52"] {
                assert!(line.contains(n), "{lang:?}: {line} lost {n}");
            }
            // Four count segments would mean the four labels never merged.
            assert_eq!(
                line.matches('·').count(),
                3,
                "{lang:?}: expected 3 separators after compression: {line}"
            );
        }
    }

    /// A negative free-space delta is legitimate (the recovery area still holds
    /// the bytes, or another process wrote during the run). It must read as a
    /// direction in words, not as a signed number that looks like an error.
    #[test]
    fn free_space_delta_reads_as_a_direction() {
        let cases = [
            (Some(8 * 1024), ["增加", "up by", "増加"]),
            (Some(-8 * 1024), ["减少", "down by", "減少"]),
            (Some(0), ["无变化", "no change", "変化なし"]),
            (None, ["未测得", "not measured", "測定不可"]),
        ];
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            for (delta, expected) in cases {
                let text = i18n.disk_free_delta_text(delta);
                let want = match lang {
                    Language::Zh => expected[0],
                    Language::En => expected[1],
                    Language::Ja => expected[2],
                };
                assert!(
                    text.contains(want),
                    "{lang:?}: delta {delta:?} -> {text:?} must contain {want:?}"
                );
                // The size stays visible, and a negative delta never renders a
                // bare minus sign at the start.
                if let Some(value) = delta.filter(|v| *v != 0) {
                    assert!(
                        text.contains(&format_bytes(value.unsigned_abs())),
                        "{lang:?}: {text:?} must show the size"
                    );
                    assert!(!text.starts_with('-'), "{lang:?}: {text:?} starts with '-'");
                }
            }
        }
    }

    /// "1 item(s)" is the one place our text visibly reads like a form letter:
    /// English has to inflect, and every count we print goes through the same
    /// helper so a single item never says "items".
    #[test]
    fn english_counts_inflect_for_one_item() {
        let en = I18n { lang: Language::En };
        assert_eq!(en.cleanup_protected_section(1), "1 item skipped");
        assert_eq!(en.cleanup_protected_section(4), "4 items skipped");
        assert_eq!(
            en.analysis_confirm_body(1, "1.0 MB", true),
            "1 item, about 1.0 MB — moved to the recovery area, restorable from Home."
        );
        assert_eq!(
            en.analysis_confirm_body(4, "9.0 MB", false),
            "4 items, about 9.0 MB. Permanently deleted and cannot be restored."
        );
        // Every counted noun in English inflects: no string may keep the "(s)"
        // placeholder, and one item never takes a plural noun.
        let counted = [
            en.more_impact_notes(1),
            en.more_impact_notes(2),
            en.history_summary("1.0 GB", None, 1),
            en.history_summary("1.0 GB", Some("2.0 MB"), 3),
            en.history_cleanups_count(1),
            en.history_cleanups_count(4),
            en.agent_projects_total(1),
            en.agent_projects_total(4),
            en.agent_empty_after_scan_hint(1),
            en.agent_empty_after_scan_hint(5),
            en.scan_summary("12:00", 1, "3s", 2),
            en.scan_complete_with_errors(1),
            en.scan_complete_with_errors(3),
            en.cleanup_protected_suffix(FailureReason::Protected, 1),
            en.cleanup_protected_suffix(FailureReason::Protected, 3),
            en.large_files_selected(1),
            en.large_files_selected(5),
            en.confirm_delete_files_body(1),
            en.confirm_delete_files_body(5),
            en.analysis_hidden_children(1),
            en.analysis_hidden_children(9),
            en.analysis_graphic_capped(64, 1),
            en.analysis_graphic_capped(64, 6),
            en.cleanup_protected_section(1),
            en.cleanup_protected_section(2),
            en.analysis_confirm_body(1, "1.0 MB", true),
            en.analysis_confirm_body(2, "2.0 MB", false),
            en.cleanup_complete_notification(&report(1, Vec::new()), true, None),
            en.cleanup_complete_notification(&report(2, Vec::new()), false, None),
        ];
        for text in counted {
            assert!(!text.contains("(s)"), "{text:?} still says (s)");
        }
        assert_eq!(en.more_impact_notes(1), "1 more impact note");
        assert_eq!(en.more_impact_notes(2), "2 more impact notes");
        assert_eq!(
            en.history_summary("1.0 GB", None, 1),
            "Cleaned 1.0 GB in the last 7 days, 1 run"
        );
        assert_eq!(en.history_cleanups_count(1), "1 cleanup");
        assert_eq!(en.agent_projects_total(1), "1 agent project");
        assert_eq!(
            en.agent_empty_after_scan_hint(1),
            "Scanned 1 root; none idle"
        );
        assert_eq!(
            en.scan_complete_with_errors(1),
            "Scan complete, but 1 path could not be read"
        );
        assert_eq!(en.large_files_selected(1), "1 file selected");
        assert_eq!(
            en.confirm_delete_files_body(1),
            "Delete 1 file. It moves to the in-app recovery area by default and can be restored in Settings."
        );
        assert_eq!(
            en.analysis_hidden_children(1),
            "1 more subfolder not listed (already in the total)"
        );
        assert_eq!(
            en.analysis_graphic_capped(64, 1),
            "64 max, 1 more subfolder in the total"
        );
    }

    #[test]
    fn running_apps_hint_names_the_app_first_in_every_language() {
        let zh = I18n { lang: Language::Zh };
        let en = I18n { lang: Language::En };
        let ja = I18n { lang: Language::Ja };

        assert_eq!(
            zh.cleanup_running_apps_hint("Edge", 1),
            "Edge 正在运行，被占用的文件会保留"
        );
        assert_eq!(
            zh.cleanup_running_apps_hint("Edge", 2),
            "Edge 等 2 个应用正在运行，被占用的文件会保留"
        );
        assert_eq!(
            en.cleanup_running_apps_hint("Edge", 1),
            "Edge is running; files it holds will be kept"
        );
        assert_eq!(
            en.cleanup_running_apps_hint("Edge", 3),
            "3 apps including Edge are running; files they hold will be kept"
        );
        // One sentence, product name untranslated, same promise in Japanese.
        assert_eq!(
            ja.cleanup_running_apps_hint("Edge", 1),
            "Edge が実行中です。使用中のファイルは残ります"
        );
        assert!(
            !en.cleanup_running_apps_hint("Edge", 2)
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
            "English hint must not mix in CJK"
        );
    }

    #[test]
    fn space_delta_line_puts_the_number_first_and_never_says_zero_days() {
        let zh = I18n { lang: Language::Zh };
        let en = I18n { lang: Language::En };
        let ja = I18n { lang: Language::Ja };

        assert_eq!(
            zh.analysis_space_delta_since(Some(3), "+1.2 GB"),
            "较 3 天前 +1.2 GB"
        );
        assert_eq!(
            zh.analysis_space_delta_since(None, "+1.2 GB"),
            "较今天 +1.2 GB"
        );
        assert_eq!(
            en.analysis_space_delta_since(Some(1), "+1.2 GB"),
            "+1.2 GB vs 1 day ago"
        );
        assert_eq!(
            en.analysis_space_delta_since(Some(3), "+1.2 GB"),
            "+1.2 GB vs 3 days ago"
        );
        assert_eq!(
            en.analysis_space_delta_since(None, "-2 MB"),
            "-2 MB vs earlier today"
        );
        assert_eq!(
            ja.analysis_space_delta_since(Some(3), "+1.2 GB"),
            "3 日前より +1.2 GB"
        );
        assert_eq!(zh.analysis_space_delta_about(), "约");
        assert_eq!(en.analysis_space_delta_about(), "about");
        assert_eq!(ja.analysis_space_delta_about(), "約");
        assert_eq!(
            zh.analysis_space_delta_child("node_modules", "+820 MB"),
            "node_modules +820 MB"
        );
        for text in [
            zh.analysis_space_delta_since(Some(3), "+1.2 GB"),
            zh.analysis_space_delta_since(None, "+1.2 GB"),
            en.analysis_space_delta_since(Some(1), "+1.2 GB"),
            en.analysis_space_delta_since(None, "-2 MB"),
            ja.analysis_space_delta_since(Some(3), "+1.2 GB"),
        ] {
            assert!(!text.contains("0 天前"), "{text:?} names zero days");
        }
        assert!(
            !en.analysis_space_delta_since(Some(3), "+1.2 GB")
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
            "English delta line must not mix in CJK"
        );
    }

    #[test]
    fn mark_copy_says_mark_in_every_language_and_stays_short() {
        let zh = I18n { lang: Language::Zh };
        let en = I18n { lang: Language::En };
        let ja = I18n { lang: Language::Ja };
        // One wording for the whole batch: the menu, the bar and the dialog all
        // say 标记, never 选中 / selected.
        assert_eq!(zh.analysis_selected(3, "1.2 GB"), "已标记 3 项 · 约 1.2 GB");
        assert_eq!(en.analysis_selected(3, "1.2 GB"), "3 marked · about 1.2 GB");
        assert_eq!(
            ja.analysis_selected(3, "1.2 GB"),
            "3 件をマーク · 約 1.2 GB"
        );
        assert_eq!(zh.analysis_delete_marked(), "删除已标记");
        assert_eq!(zh.analysis_clear_marks(), "清除标记");
        assert_eq!(zh.analysis_menu_mark(), "标记删除");
        assert_eq!(zh.analysis_menu_unmark(), "取消标记");
        assert_eq!(zh.analysis_confirm_title(), "删除已标记的内容？");
        assert_eq!(zh.analysis_confirm_delete(), "删除");
        assert_eq!(en.analysis_confirm_delete(), "Delete");
        assert_eq!(ja.analysis_confirm_delete(), "削除");
        assert_eq!(zh.analysis_open_folder(), "打开当前文件夹");
        for lang in [Language::Zh, Language::En, Language::Ja] {
            let i18n = I18n { lang };
            for text in [
                i18n.analysis_open_folder(),
                i18n.analysis_menu_mark(),
                i18n.analysis_menu_unmark(),
                i18n.analysis_clear_marks(),
                i18n.analysis_delete_marked(),
                i18n.analysis_confirm_title(),
                i18n.analysis_confirm_delete(),
            ] {
                assert!(
                    text.chars().count() <= 30,
                    "{lang:?} label is longer than 30 characters: {text:?}"
                );
                // No explanation line: a label is a label.
                assert!(
                    !text.contains('。'),
                    "{lang:?} label ends a sentence: {text:?}"
                );
            }
            assert!(!i18n.analysis_selected(1, "1.0 MB").contains('。'));
        }
        for text in [
            en.analysis_open_folder(),
            en.analysis_menu_mark(),
            en.analysis_menu_unmark(),
            en.analysis_clear_marks(),
            en.analysis_delete_marked(),
            en.analysis_confirm_title(),
            en.analysis_confirm_delete(),
            &en.analysis_selected(2, "2.0 MB"),
        ] {
            assert!(
                !text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "English mark copy must not mix in CJK: {text:?}"
            );
        }
    }
}

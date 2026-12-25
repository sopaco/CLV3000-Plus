---
type: agent_context
project: clv3000-plus
title: Agent Architecture Context
source: .
---

## 项目概览

CLV3000 Plus 是 **Rust 原生桌面磁盘清理工具**（GPUI 渲染，非 Electron），面向近一两年频繁使用 Claude Code、Codex、Cursor 等 AI 编码工具的个人用户：这些工具在用户主目录留下大量「试验项目 + 缓存 + 会话记录」，占据几十 GB 空间。

产品把「凭感觉翻文件夹」变成「一张可解释的清单」：每条命中都必须回答**它是什么、为何被识别、删除是否安全**。核心承诺是 `扫描 → 解释 → 勾选 → 安全移除 → 可恢复` 的闭环，且清理走**应用自管、按卷分布的回收区**（同卷 rename，绝不跨卷复制）而非直接删除。

关键约束：风险分级为一等公民（`Safe`/`Caution`/`Protected`）；领域层不硬编码展示文案（类型化 `RuleDescription` + 三语表）；macOS 与 Windows 差异只允许出现在 `clv-platform`。

## 架构设计

**容器划分**：单 Cargo workspace，三个 crate，依赖方向严格单向。

| 容器 | 角色 | 允许依赖 |
|------|------|----------|
| `clv-app` | 二进制 `clv3000-plus`：GPUI 窗口、视图、状态存储、托盘、i18n、主题 | `clv-platform`、`clv-core` |
| `clv-platform` | OS 能力适配：磁盘、进程、启动项、提权、文件选择、Windows 注册表/MSI、每卷回收区定位 | `clv-core` |
| `clv-core` | 纯领域逻辑：扫描、规则、清理、回收区语义、应用/Agent/系统级发现 | 仅通用 crate（无 UI） |

**分层与横切约定**

- 领域层可离屏单测：`clv-core` 不依赖 GPUI，测试用临时目录 + `isolated_settings` 注入。
- 平台差异收敛：`clv-core` 通过 `Scanner::with_windows_inputs(..)`、`with_installer_verifier(..)` 注入平台数据，通过 `CleanupExecutor::with_trash_locator(..)` 注入卷判定（`TrashLocator` trait）；非桌面调用方不注入即回落为「系统卷按用户回收区」，行为不变。
- 风险贯穿三层：扫描产出 `RiskLevel` → 视图默认只勾 `Safe` → 执行器 `validate_item` 拒绝 `Protected` 与 `SystemAdvisor`。
- 文案与分类解耦：`ScanItem.description` 是 `RuleDescription` 枚举，UI 层按 `Language` 解析；`CleanupCategory` 驱动 `CleanupBucket` 分桶与过滤器，禁止用中文字符串做业务判断。
- **单一策略来源**：孤儿残留的槽位表、缓存/日志白名单与 containment 校验只在 `orphan_policy.rs` 定义，清理扫描（`orphans*`）与 apps 视图（`apps.rs`）同时调用，避免两侧口径漂移。
- **运行时模型**：单主窗口 + 全局 `AppStore`（`Entity`）；扫描/清理/应用扫描跑在 `std::thread`，用 `mpsc::sync_channel` 回传 `Progress/Done`，`AppStore` 用 `cx.spawn` 异步轮询队列并 `cx.notify()`；进度刷新只通知独立 `ProgressHud`，避免整棵树 5 Hz 重建。

## 模块地图

| 模块 | 职责 | 主要路径 |
|------|------|----------|
| 领域模型与分类 | `ScanItem`/`ScanReport`/`RiskLevel`/`TechStack`/`CleanupBucket`/`CleanupCategory`，默认勾选集合、分桶启发式 | `crates/clv-core/src/models.rs`、`category.rs` |
| 扫描引擎 | 多阶段扫描上下文、时间预算、目录尺寸复用缓存（15 min TTL）、活跃项目降级、去重与嵌套剪枝、进度节流 | `crates/clv-core/src/scanner.rs` |
| 规则表与设置 | 项目/全局固定规则、规则受保护子目录（`exclude_subpaths`）、markers、自定义 glob 规则、schema 迁移、持久化路径 | `crates/clv-core/src/settings/`、`paths.rs` |
| 清理执行器与回收区 | 路径/规则二次复核、allowed roots、dry-run、同卷移入回收区、按卷用量与过期清除、历史与还原 | `crates/clv-core/src/cleanup.rs` |
| 应用卸载域 | 枚举已装/游离/注册表应用，按槽位策略展开残留（`MatchQuality`），合并失效 CLI 链接与 `.lnk`/注册表残留输入，复用清理管线 | `crates/clv-core/src/apps.rs` |
| Agent 项目识别 | 已知会话/缓存目标、按 `project_root` 聚合、`AgentReasonPart` 结构化原因、僵尸与 Git 活跃判定 | `crates/clv-core/src/agent.rs`、`agent_sessions.rs`、`messages/agent_reason.rs` |
| 系统级发现 | 逐应用缓存、浏览器白名单缓存、孤儿残留（共用槽位策略表）、临时目录逐子项热点、卷级诊断项 | `system_caches.rs`、`orphans.rs`、`orphans_windows.rs`、`orphan_policy.rs`、`temp_hotspots.rs`、`volume_advisor.rs` |
| Windows 安装包缓存 | `C:\Windows\Installer` 孤儿/被取代 `.msi`/`.msp` 判定（证据驱动） | `installer_cache.rs`、`clv-platform/src/windows_installer.rs` |
| 平台适配层 | 磁盘卷、进程枚举/结束、启动项、提权重启、系统对话框、Windows 应用与注册表、每卷回收区定位 | `crates/clv-platform/src/*`、`trash.rs` |
| 应用外壳与状态 | `ClvApp`/`AppStore`/`AppShell`、导航 action、托盘、单例窗口、进度 HUD | `crates/clv-app/src/app/`、`main.rs`、`tray.rs`、`actions.rs` |
| 视图与共享 UI | 9 个页面（含 Onboarding）、虚拟列表行高常量、风险徽章、搜索输入、安全提示、分区信息弹窗 | `crates/clv-app/src/views/`、`ui/` |
| 文案、主题与构建 | zh/en/ja 文案、6 种主题偏好、设计 token、规则三语生成脚本、双平台打包 | `i18n/`、`theme.rs`、`scripts/` |

## 核心流程

**1. 扫描（Scan）**

1. `AppStore::start_scan` 先过全局忙门（扫描/清理/应用扫描互斥），重置进度字段并创建 `Arc<AtomicBool>` 取消令牌。
2. `spawn_scan` 起工作线程：先取平台输入（注册表/AppData/快捷方式/安装包普查），构造 `Scanner::new(settings).with_windows_inputs(..)`。
3. `scan_cancellable` 按阶段推进：准备 → 路径发现 → 项目扫描 → Agent 会话 → 系统缓存 → 孤儿 → 安装包 → 卷诊断；受 `deadline`/`max_depth` 约束，超预算置 `budget_exceeded`；回收区（`.clv-trash`）在所有遍历中被跳过。
4. 进度经节流通道推送；`Done(ScanReport)` 写回 `AppStore`，`save_last_scan` 落盘，默认勾选 = 全部 `Safe` 项。
5. 结束态区分四种文案：已取消 / 预算耗尽 / 有错误 / 完成；预算耗尽与有错误绝不显示为「干净完成」。

**2. 清理与撤销（Clean / Undo）**

1. `run_cleanup` 只取**当前视图可见**的勾选项（另有 `run_cleanup_all` 显式全量，两者都排除 `Protected`）。
2. `spawn_cleanup` 将 `RegistryLeftover` 与文件项分流；快照 `dry_run`，计算 `cleanup_allowed_roots`，注入提权状态、每卷回收区定位器与安装包二次校验器。
3. `CleanupExecutor::validate_item` 逐项复核绝对路径/组件、系统路径、回收区组件名、allowed roots、`exclude_paths`（含反向嵌套）、规则受保护子目录、链接与 reparse point；落盘前再复核一次。
4. 文件项**移入自身所在卷**的回收区（系统卷为按用户回收区，其他本地卷为 `<卷根>/.clv-trash`）；卷无法建立回收区（只读、ACL 拒绝、网络共享）时逐项拒绝且原文件不动，摘要按卷标签说明。
5. 注册表项走 `reg export` 备份后删除（`kind = RegistryKey`），提权缺失时置 `elevation_required`，UI 转为「以管理员身份重启」动作。
6. 撤销与清空：`restore_trashed` 把文件移回原路径；未挂载卷的条目保留在历史与还原列表中并标「卷未挂载」；`purge_old_trash`/`purge_all_trash` 逐卷执行，未挂载卷单独报告而不冒充成功。

**3. 应用卸载（Apps）**

1. `scan_apps` 产出 `AppScanReport`：`AppEntry` = 本体 + `related_items`；`AppSource` 区分标准/用户/游离/孤儿/注册表来源。
2. 残留匹配按 `MatchQuality`（BundleId > Name > Fuzzy）定级；只有精确匹配且 `Safe` 才预勾，Fuzzy 永不预勾；残留按槽位策略展开，只列缓存/日志子目录。
3. 确认后本体与勾选残留一并进入同一回收管线；Windows 可先调 `run_uninstaller` 执行官方卸载串，再清理残留；`HKCU` 键先备份再删，`HKLM` 视为 `Protected`。

**4. Agent 项目与系统巡检**

1. `detect_agent_projects` 按 `project_root` 聚合扫描项，合并已知 Agent 根目录，计算栈、体量、最后修改与不活跃天数。
2. 触发规则：名称命中（被 Git reflog 活跃否决）、marker 命中（14 天不活跃门）、僵尸项目（全部条目 >30 天）——对应 `AgentReasonPart` 结构化原因，UI 按语言格式化。
3. 启动项/进程/大文件/磁盘为只读巡检视图；卷级消费者（休眠文件、页面文件、WinSxS）标 `SystemAdvisor`，仅供诊断。

## 技术选型

- **语言/构建**：Rust，edition 2024，workspace 版本 `1.3.1`；release `lto=fat`、`codegen-units=1`、`panic=abort`、`opt-level=z`、`strip`。
- **UI**：`gpui-kit 0.12`（Longbridge 工具箱，仅此一个 UI 依赖）、GPUI 渲染；自定义 `TitleBar`、`uniform_list` 虚拟列表、`InputState`/`Textarea`、内置按钮变体与 `AlertDialog` 确认框。
- **系统集成**：`tray-icon` + `muda`（托盘/菜单）、`rfd`（文件夹选择）、`sysinfo`（进程/内存/磁盘）、`directories`（`ProjectDirs` 路径）、`walkdir`（遍历）、`uuid`（条目 ID）、`chrono`（时间）。
- **平台 crate**：Windows `winreg` + `windows-sys`（MSI API、Shell、COM、提权、`GetVolumePathNameW`/卷序列号）；macOS `objc` + `plist`（外观/LaunchAgent）；Unix `libc`（`st_dev` 卷判定）。
- **序列化/配置**：`serde` + `serde_json`，设置 `SETTINGS_SCHEMA_VERSION = 3`（v2→v3 迁移把软删除默认翻转为可恢复）显式迁移，报告文件均为 JSON。
- **可观测性**：`tracing` + `tracing-subscriber`（env-filter），日志/崩溃/诊断导出统一落 `diagnostics_dir()`。
- **构建与打包**：`build.rs`（图标同步 + Windows 资源嵌入，按 `CARGO_CFG_TARGET_OS` 判定）、`embed-resource`、`rust-embed` 资源、`scripts/bundle-macos.sh`、`scripts/bundle-windows.ps1`。
- **规则本地化流水线**：`scripts/rule-description-translations.json` → `scripts/generate-rule-descriptions.py` 生成 `RuleDescription` 枚举（禁止手改）。

## 系统边界

| 边界 | 内容 | 信任/安全策略 |
|------|------|----------------|
| 用户文件系统 | 配置的扫描根、项目构建产物、包管理器缓存、`$TEMP` 子项、大文件 | 最小条目阈值 1 MiB；跳过符号链接；不猜测尺寸；嵌套项剪枝；整目录规则若含受保护子目录（huggingface/torch 等）则整条不提供 |
| macOS 用户域 | `~/Library`（Caches/Containers/Group Containers/Saved State/WebKit）、`/Applications`、launchd 标签 | 孤儿判定要求合法反向域名 bundle id + 90 天未改；混合槽位只列缓存/日志子目录；沙箱容器可能被 OS 拒绝，单列 `protected` |
| Windows 注册表 | `HKLM`/`HKCU` 卸载键、`Software\<vendor>` 残留、启动项 Run 键 | `HKCU` 先 `reg export` 备份后删；`HKLM` 需提权且默认 `Protected`；注册表只作孤儿证据，不产出可删路径 |
| Windows Installer | `C:\Windows\Installer` 的 `.msi`/`.msp`；MSI 产品/补丁清单 | 双清单交叉验证；不可读即保留；普查不完整则整源跳过；删除前逐项二次校验；需管理员令牌 |
| 进程与启动项 | 运行中进程、可执行路径、登录启动项 | 仅枚举与开关；结束进程需显式操作 |
| 权限边界 | 普通令牌 vs 提权令牌 | `relaunch_elevated` 传递 `--scan`；失败原因映射为可操作提示，不静默 |
| 回收区 | 应用自管且按卷分布：系统卷 `data_local_dir()/trash`，其他本地卷 `<卷根>/.clv-trash`（Windows 隐藏属性） | 同卷 rename，不跨卷复制；卷身份由平台判定（Unix `st_dev`、Windows `GetVolumePathNameW`+卷序列号）；网络共享/不可解析卷拒绝；`validate_item` 按路径组件名拒绝回收区内路径；溯源索引存于回收区内部；未挂载卷保留记录并单独报告 |
| 网络 | 仅「打开产品站点」外链；无遥测、无云端同步 | 清理判断完全本地完成 |

**持久化位置**（`ProjectDirs("com","clv3000","plus")`）：`settings.json`、`ui_session.json`、`last_scan.json`、`last_app_scan.json`、`cleanup_history.json`（config 目录）；`trash/`（系统卷回收区）、`diagnostics/`（data_local 目录）；其他卷的 `.clv-trash` 与溯源索引留在各自卷上。

## 代码映射索引

| 概念 | 位置 | 备注 |
|------|------|------|
| 工作区与依赖版本 | `Cargo.toml` | members 三 crate；`gpui-kit = "0.12"` |
| 领域类型、风险与分桶 | `crates/clv-core/src/models.rs`、`category.rs` | `ScanItem`、`RiskLevel`、`CleanupBucket`、`CleanupCategory::cleanup_bucket` |
| 扫描引擎 | `crates/clv-core/src/scanner.rs` | 阶段推进、预算、复用缓存、活跃项目降级、回收区跳过 |
| 固定规则表与三语生成 | `crates/clv-core/src/settings/{project_rules,global_rules,rule}.rs`、`scripts/` | `exclude_subpaths` 声明受保护子目录；新增规则需同步三语表并跑生成脚本 |
| 设置与持久化 | `crates/clv-core/src/settings/mod.rs`、`paths.rs` | `AppSettings`、`trash_dir`、`save_last_scan`、`TRASH_DIR_NAME`/`path_has_trash_component` |
| 清理与回收区 | `crates/clv-core/src/cleanup.rs` | `CleanupExecutor`、`TrashLocator`、`trash_usage`、`purge_old_trash`、`restore_trashed` |
| 每卷回收区定位 | `crates/clv-platform/src/trash.rs` | `TrashVolumes` 实现 `TrashLocator`；写探针、卷可用性判定 |
| 孤儿残留策略 | `crates/clv-core/src/orphan_policy.rs`、`orphans.rs`、`orphans_windows.rs` | 槽位表 + 缓存/日志白名单，扫描与 apps 共用 |
| 应用卸载域 | `crates/clv-core/src/apps.rs` | `AppEntry`、`MatchQuality`、`scan_apps`、`WindowsScanInputs` |
| Agent 识别 | `crates/clv-core/src/agent.rs`、`agent_sessions.rs` | 原因组合与僵尸判定 |
| 平台能力 | `crates/clv-platform/src/` | `disk.rs`、`process.rs`、`startup.rs`、`elevation.rs`、`trash.rs`、`windows_apps.rs`、`windows_installer.rs` |
| 应用状态与流程 | `crates/clv-app/src/app/state.rs` | `AppStore`、`AppPage`、`CleanupScope`、`pending_trash_roots` |
| 服务桥接 | `crates/clv-app/src/services/{scan,cleanup,apps}.rs` | 线程 + mpsc + poll 模式 |
| 视图与 UI 组件 | `crates/clv-app/src/views/`、`crates/clv-app/src/ui/` | 9 页面；`security.rs` 风险提示；dashboard 分区弹窗 |
| 启动、托盘、主题、文案 | `crates/clv-app/src/main.rs`、`tray.rs`、`theme.rs`、`i18n/` | `--minimized`/`--scan` 参数、5 套皮肤 |
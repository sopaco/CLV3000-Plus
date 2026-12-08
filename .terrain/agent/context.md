---
type: agent_context
project: clv3000-plus
title: Agent Architecture Context
source: .
---

## 项目概览
CLV3000 Plus 是 **Rust 原生桌面磁盘清理工具**（GPUI 渲染，非 Electron），面向近一两年频繁使用 Claude Code、Codex、Cursor 等 AI 编码工具的个人用户：这些工具在用户主目录留下大量「试验项目 + 缓存 + 会话记录」，占据几十 GB 空间。

产品把「凭感觉翻文件夹」变成「一张可解释的清单」：每条命中都必须回答**它是什么、为何被识别、删除是否安全**。核心承诺是 `扫描 → 解释 → 勾选 → 安全移除 → 可恢复` 的闭环，且清理走**应用自管回收区**而非直接删除。

关键约束：风险分级为一等公民（`Safe`/`Caution`/`Protected`）；领域层不硬编码展示文案（类型化 `RuleDescription` + 三语表）；**平台差异（macOS / Windows / Linux）只允许出现在 `clv-platform`，以及少量显式的能力门控**。Linux 版覆盖 Wayland 或 X11 桌面会话，产物为 FHS 布局的 tar.gz 与可选 `.deb`。
## 架构设计
**容器划分**：单 Cargo workspace，三个 crate，依赖方向严格单向。

| 容器 | 角色 | 允许依赖 |
|------|------|----------|
| `clv-app` | 二进制 `clv3000-plus`：GPUI 窗口、视图、状态存储、托盘、i18n、主题 | `clv-platform`、`clv-core` |
| `clv-platform` | OS 能力适配：磁盘、进程、启动项、提权、文件选择，Windows 注册表/MSI | `clv-core` |
| `clv-core` | 纯领域逻辑：扫描、规则、清理、回收区、应用/Agent/系统级发现，分平台路径与规则表 | 仅通用 crate（无 UI） |

**分层与横切约定**

- 领域层可离屏单测：`clv-core` 不依赖 GPUI，测试用临时目录 + `isolated_settings` 注入。
- 平台差异收敛：`clv-core` 通过 `Scanner::with_windows_inputs(..)`、`with_installer_verifier(..)` 注入平台数据，非 Windows 主机注入空值即降级为 no-op；路径保护/破坏性闸门、缓存根、规则表均按 `#[cfg(target_os)]` 投影（macOS / Windows / Unix 三套）。
- **能力门控（UI 层）**：Linux 尚无托盘、开机自启、应用卸载与启动项后端，侧边栏「应用清理」「启动项」、首页「启动项」磁贴、设置页「开机自启」与「Windows Installer 缓存」开关统一以 `cfg!(any(target_os = "macos", target_os = "windows"))` / `cfg!(target_os = "windows")` 隐藏，而不是暴露必然失败的开关；`--minimized` 在 Linux 上被忽略（无托盘时隐藏窗口等于没有入口）。
- 风险贯穿三层：扫描产出 `RiskLevel` → 视图默认只勾 `Safe` → 执行器 `validate_item` 拒绝 `Protected` 与 `SystemAdvisor`。
- 文案与分类解耦：`ScanItem.description` 是 `RuleDescription` 枚举，UI 层按 `Language` 解析；`CleanupCategory` 驱动 `CleanupBucket` 分桶与过滤器，禁止用中文字符串做业务判断。
- **运行时模型**：单主窗口 + 全局 `AppStore`（`Entity`）；扫描/清理/应用扫描跑在 `std:

…
## 模块地图
| 模块 | 职责 | 主要路径 |
|------|------|----------|
| 领域模型与分类 | `ScanItem`/`ScanReport`/`RiskLevel`/`TechStack`/`CleanupBucket`/`CleanupCategory`，默认勾选集合、分桶启发式 | `crates/clv-core/src/models.rs`、`category.rs` |
| 扫描引擎 | 多阶段扫描上下文、时间预算、目录尺寸复用缓存（15 min TTL）、活跃项目降级、去重与嵌套剪枝、进度节流 | `crates/clv-core/src/scanner.rs` |
| 规则表与设置 | 项目/全局固定规则（含 Linux XDG 专用规则表）、markers、自定义 glob 规则、schema 迁移、设置与报告的持久化路径 | `crates/clv-core/src/settings/`、`paths.rs` |
| 清理执行器与回收区 | 路径校验、allowed roots、dry-run、移入回收区、历史记录、恢复、清空与用量统计、跨卷字节 | `crates/clv-core/src/cleanup.rs` |
| 应用卸载域 | 枚举已装/游离应用，匹配 `~/Library` 残留（`MatchQuality`），合并失效 CLI 链接，复用清理管线 | `crates/clv-core/src/apps.rs` |
| Agent 项目识别 | 已知会话/缓存目标、按 `project_root` 聚合、`AgentReasonPart` 结构化原因、僵尸与 Git 活跃判定 | `crates/clv-core/src/agent.rs`、`agent_sessions.rs`、`messages/agent_reason.rs` |
| 系统级发现 | 逐应用缓存、浏览器白名单缓存（macOS `~/Library/Caches`、Linux `$XDG_CACHE_HOME`/`~/.cache`）、孤儿残留、临时目录逐子项热点、卷级诊断项 | `system_caches.rs`、`orphans.rs`、`orphans_windows.rs`、`temp_hotspots.rs`、`volume_advisor.rs` |
| Windows 安装包缓存 | `C:\Windows\Installer` 孤儿/被取代 `.msi`/`.msp` 判定（证据驱动） | `installer_cache.rs`、`clv-platform/src/windows_installer.rs` |
| 平台适配层 | 磁盘

…
## 核心流程
**1. 扫描（Scan）**

1. `AppStore::start_scan` 先过全局忙门（扫描/清理/应用扫描互斥），重置进度字段并创建 `Arc<AtomicBool>` 取消令牌。
2. `spawn_scan` 起工作线程：先取平台输入（注册表/AppData；开启开关时追加安装包普查），构造 `Scanner::new(settings).with_windows_inputs(..)`。
3. `scan_cancellable` 按阶段推进：准备 → 路径发现 → 项目扫描 → Agent 会话 → 系统缓存 → 孤儿 → 安装包 → 卷诊断；受 `deadline`/`max_depth` 约束，超预算置 `budget_exceeded`。系统临时目录根（`$TEMP`/`TMPDIR`/`/tmp`）不作为整树条目，改为逐子项热点。
4. 进度经节流通道推送；`Done(ScanReport)` 写回 `AppStore`，`save_last_scan` 落盘，默认勾选 = 全部 `Safe` 项。
5. 结束态区分四种文案：已取消 / 预算耗尽 / 有错误 / 完成；预算耗尽与有错误绝不显示为「干净完成」。

**2. 清理与撤销（Clean / Undo）**

1. `run_cleanup` 只取**当前视图可见**的勾选项（另有 `run_cleanup_all` 显式全量，两者都排除 `Protected`）。
2. `spawn_cleanup` 将 `RegistryLeftover` 与文件项分流；快照 `dry_run`，计算 `cleanup_allowed_roots`，注入提权状态与安装包二次校验器。
3. `CleanupExecutor::validate_item` 逐项复核路径组件、allowed roots、类别闸门；然后移入 `trash_dir()`，写入 provenance 清单与 `cleanup_history.json`。
4. 注册表项走 `reg export` 备份后删除（`kind = RegistryKey`），提权缺失时置 `elevation_required`，UI 转为「以管理员身份重启」动作。该提权提示**仅 Windows 成立**（`needs_elevation` 以 `cfg!(windows)` 为前提）；Unix 权限拒绝按普通失败上报并保留系统错误文案，由用户自行以 `sudo` 重试。
5. 撤销：`restore_trashed` 把文件移回原路径；历史抽屉可逐条恢复、清空回收区并刷新 `trash_usage`。

**3. 应用卸载（Apps）**

1. `

…
## 技术选型
- **语言/构建**：Rust，edition 2024，workspace 版本 `1.3.1`；release `lto=fat`、`codegen-units=1`、`panic=abort`、`opt-level=z`、`strip`。
- **UI**：`gpui-kit 0.12`（Longbridge 工具箱，仅此一个 UI 依赖）、GPUI 渲染；自定义 `TitleBar`、`uniform_list` 虚拟列表、`InputState`/`Textarea`、内置按钮变体与 `AlertDialog` 确认框。
- **系统集成**：`tray-icon` + `muda`（托盘/菜单，运行时按平台决定是否安装）、`rfd`（文件夹选择）、`sysinfo`（进程/内存）、`directories`（`ProjectDirs` 路径）、`walkdir`（遍历）、`uuid`（条目 ID）、`chrono`（时间）。
- **平台 crate**：Windows `winreg` + `windows-sys`（MSI API、Shell、COM、提权）；macOS `objc` + `plist`（外观/LaunchAgent/应用图标）；Unix `libc`（Linux 以 `geteuid() == 0` 判定 root，仅用于决定是否还有权限问题的补救空间）。
- **序列化/配置**：`serde` + `serde_json`，设置 `SETTINGS_SCHEMA_VERSION = 2` 显式迁移，报告文件均为 JSON。
- **可观测性**：`tracing` + `tracing-subscriber`（env-filter），日志/崩溃/诊断导出统一落 `diagnostics_dir()`。
- **构建与打包**：`build.rs`（图标同步 + Windows 资源嵌入，按 `CARGO_CFG_TARGET_OS` 判定）、`embed-resource`、`rust-embed` 资源、`scripts/bundle-macos.sh`、`scripts/bundle-windows.ps1`、`scripts/bundle-linux.sh`（FHS tar.gz：`usr/bin` + `usr/share/applications/*.desktop` + `hicolor` 图标；`dpkg-deb` 存在时额外产出 `.deb`，缺 `dpkg-shlibdeps` 时回退到显式 GTK/X11 依赖串）。
- **规则本地化流水线**：`scripts/rule-description-translation

…
## 系统边界
| 边界 | 内容 | 信任/安全策略 |
|------|------|----------------|
| 用户文件系统 | 配置的扫描根、项目构建产物、包管理器缓存、`$TEMP`/`TMPDIR` 子项、大文件 | 最小条目阈值 1 MiB；跳过符号链接；不猜测尺寸；嵌套项剪枝 |
| macOS 用户域 | `~/Library`（Caches/Containers/Group Containers/Saved State/WebKit）、`/Applications`、launchd 标签 | 孤儿判定要求合法反向域名 bundle id + 90 天未改；沙箱容器可能被 OS 拒绝，单列 `protected` |
| Linux 用户域 | XDG 缓存根（`$XDG_CACHE_HOME`，缺省 `~/.cache`）、白名单浏览器缓存（Chrome/Chromium/Edge/Brave/Firefox，仅缓存目录）、`~/.cargo`、`~/.npm`、Gradle/Maven/NuGet/Pub/uv/pip/Poetry/Go 等工具缓存 | 读取型保护名单：`bin`/`boot`/`dev`/`etc`/`lib*`/`proc`/`root`/`run`/`sbin`/`snap`/`sys`/`usr`/`var`；`/home`、`/opt`、`/media`、`/mnt` 保持可扫；`/tmp` 根不可重命名或删除，其子项正常清理；不触碰书签/Cookie/登录状态；不覆盖 `/var` 系统缓存与全局 Docker 数据 |
| Windows 注册表 | `HKLM`/`HKCU` 卸载键、`Software\<vendor>` 残留、启动项 Run 键 | `HKCU` 先 `reg export` 备份后删；`HKLM` 需提权且默认 `Protected` |
| Windows Installer | `C:\Windows\Installer` 的 `.msi`/`.msp`；MSI 产品/补丁清单 | 双清单交叉验证；不可读即保留；普查不完整则整源跳过；删除前逐项二次校验；需管理员令牌 |
| 进程与启动项 | 运行中进程、可执行路径、登录启动项（macOS/Windows） | 仅枚举与开关；结束进程需显式操作 |
| 权限边界 | 普通令牌 vs 提权令牌 | 图形化提权仅 Windows（`relaunch_elevated` 传递 `--scan`，失败原因映射为可操作提示，不静默）；macOS 无 UAC 门直接视为已提权；Linux 以 `geteuid() == 0` 判定，不提供图形提权，权限失败如实上报并

…
## 代码映射索引
| 概念 | 位置 | 备注 |
|------|------|------|
| 工作区与依赖版本 | `Cargo.toml` | members 三 crate；`gpui-kit = "0.12"` |
| 领域类型与风险/分桶 | `crates/clv-core/src/models.rs` | `ScanItem`、`RiskLevel`、`CleanupBucket`、`ScanReport` |
| 类型化分类 | `crates/clv-core/src/category.rs` | `CleanupCategory::cleanup_bucket` |
| 扫描引擎 | `crates/clv-core/src/scanner.rs` | 阶段推进、预算、复用缓存、活跃项目降级、临时根替换为逐子项 |
| 固定规则表 | `crates/clv-core/src/settings/project_rules.rs`、`global_rules.rs` | 按平台投影三套规则表（Windows/macOS/Linux）；新增规则需同步三语表并跑生成脚本 |
| 设置与持久化 | `crates/clv-core/src/settings/mod.rs`、`paths.rs` | `AppSettings`、`trash_dir`、`save_last_scan`；`paths.rs` 含平台扫描根、`env_temp_dir`、保护/破坏性路径闸门 |
| 清理与回收区 | `crates/clv-core/src/cleanup.rs` | `CleanupExecutor`、`restore_trashed`、`purge_all_trash`、`needs_elevation`（仅 Windows） |
| 应用卸载域 | `crates/clv-core/src/apps.rs` | `AppEntry`、`MatchQuality`、`scan_apps` |
| Agent 识别 | `crates/clv-core/src/agent.rs`、`agent_sessions.rs` | 原因组合与僵尸判定 |
| 系统缓存与临时热点 | `crates/clv-core/src/system_caches.rs`、`temp_hotspots.rs` | `cache_root`/`browser_roots` 分平台；`/tmp` 逐子项热点 |
| 规则/原因三语生成 | `scripts/generate-rule-descriptions.py`、`scripts/rule-description-translations.json` |

…
## 项目概览
CLV3000 Plus 是 **Rust 原生桌面磁盘清理工具**（GPUI 渲染，非 Electron），面向近一两年频繁使用 Claude Code、Codex、Cursor 等 AI 编码工具的个人用户：这些工具在用户主目录留下大量「试验项目 + 缓存 + 会话记录」，占据几十 GB 空间。

产品把「凭感觉翻文件夹」变成「一张可解释的清单」：每条命中都必须回答**它是什么、为何被识别、删除是否安全**。核心承诺是 `扫描 → 解释 → 勾选 → 安全移除 → 可恢复` 的闭环，且清理走**应用自管回收区**而非直接删除。

关键约束：风险分级为一等公民（`Safe`/`Caution`/`Protected`）；领域层不硬编码展示文案（类型化 `RuleDescription` + 三语表）；**平台差异（macOS / Windows / Linux）只允许出现在 `clv-platform`，以及少量显式的能力门控**。Linux 版覆盖 Wayland 或 X11 桌面会话，产物为 FHS 布局的 tar.gz 与可选 `.deb`。
## 架构设计
**容器划分**：单 Cargo workspace，三个 crate，依赖方向严格单向。

| 容器 | 角色 | 允许依赖 |
|------|------|----------|
| `clv-app` | 二进制 `clv3000-plus`：GPUI 窗口、视图、状态存储、托盘、i18n、主题 | `clv-platform`、`clv-core` |
| `clv-platform` | OS 能力适配：磁盘、进程、启动项、提权、文件选择，Windows 注册表/MSI | `clv-core` |
| `clv-core` | 纯领域逻辑：扫描、规则、清理、回收区、应用/Agent/系统级发现，分平台路径与规则表 | 仅通用 crate（无 UI） |

**分层与横切约定**

- 领域层可离屏单测：`clv-core` 不依赖 GPUI，测试用临时目录 + `isolated_settings` 注入。
- 平台差异收敛：`clv-core` 通过 `Scanner::with_windows_inputs(..)`、`with_installer_verifier(..)` 注入平台数据，非 Windows 主机注入空值即降级为 no-op；路径保护/破坏性闸门、缓存根、规则表均按 `#[cfg(target_os)]` 投影（macOS / Windows / Unix 三套）。
- **能力门控（UI 层）**：Linux 尚无托盘、开机自启、应用卸载与启动项后端，侧边栏「应用清理」「启动项」、首页「启动项」磁贴、设置页「开机自启」与「Windows Installer 缓存」开关统一以 `cfg!(any(target_os = "macos", target_os = "windows"))` / `cfg!(target_os = "windows")` 隐藏，而不是暴露必然失败的开关；`--minimized` 在 Linux 上被忽略（无托盘时隐藏窗口等于没有入口）。
- 风险贯穿三层：扫描产出 `RiskLevel` → 视图默认只勾 `Safe` → 执行器 `validate_item` 拒绝 `Protected` 与 `SystemAdvisor`。
- 文案与分类解耦：`ScanItem.description` 是 `RuleDescription` 枚举，UI 层按 `Language` 解析；`CleanupCategory` 驱动 `CleanupBucket` 分桶与过滤器，禁止用中文字符串做业务判断。
- **运行时模型**：单主窗口 + 全局 `AppStore`（`Entity`）；扫描/清理/应用扫描跑在 `std:

…
## 模块地图
| 模块 | 职责 | 主要路径 |
|------|------|----------|
| 领域模型与分类 | `ScanItem`/`ScanReport`/`RiskLevel`/`TechStack`/`CleanupBucket`/`CleanupCategory`，默认勾选集合、分桶启发式 | `crates/clv-core/src/models.rs`、`category.rs` |
| 扫描引擎 | 多阶段扫描上下文、时间预算、目录尺寸复用缓存（15 min TTL）、活跃项目降级、去重与嵌套剪枝、进度节流 | `crates/clv-core/src/scanner.rs` |
| 规则表与设置 | 项目/全局固定规则（含 Linux XDG 专用规则表）、markers、自定义 glob 规则、schema 迁移、设置与报告的持久化路径 | `crates/clv-core/src/settings/`、`paths.rs` |
| 清理执行器与回收区 | 路径校验、allowed roots、dry-run、移入回收区、历史记录、恢复、清空与用量统计、跨卷字节 | `crates/clv-core/src/cleanup.rs` |
| 应用卸载域 | 枚举已装/游离应用，匹配 `~/Library` 残留（`MatchQuality`），合并失效 CLI 链接，复用清理管线 | `crates/clv-core/src/apps.rs` |
| Agent 项目识别 | 已知会话/缓存目标、按 `project_root` 聚合、`AgentReasonPart` 结构化原因、僵尸与 Git 活跃判定 | `crates/clv-core/src/agent.rs`、`agent_sessions.rs`、`messages/agent_reason.rs` |
| 系统级发现 | 逐应用缓存、浏览器白名单缓存（macOS `~/Library/Caches`、Linux `$XDG_CACHE_HOME`/`~/.cache`）、孤儿残留、临时目录逐子项热点、卷级诊断项 | `system_caches.rs`、`orphans.rs`、`orphans_windows.rs`、`temp_hotspots.rs`、`volume_advisor.rs` |
| Windows 安装包缓存 | `C:\Windows\Installer` 孤儿/被取代 `.msi`/`.msp` 判定（证据驱动） | `installer_cache.rs`、`clv-platform/src/windows_installer.rs` |
| 平台适配层 | 磁盘

…
## 核心流程
**1. 扫描（Scan）**

1. `AppStore::start_scan` 先过全局忙门（扫描/清理/应用扫描互斥），重置进度字段并创建 `Arc<AtomicBool>` 取消令牌。
2. `spawn_scan` 起工作线程：先取平台输入（注册表/AppData；开启开关时追加安装包普查），构造 `Scanner::new(settings).with_windows_inputs(..)`。
3. `scan_cancellable` 按阶段推进：准备 → 路径发现 → 项目扫描 → Agent 会话 → 系统缓存 → 孤儿 → 安装包 → 卷诊断；受 `deadline`/`max_depth` 约束，超预算置 `budget_exceeded`。系统临时目录根（`$TEMP`/`TMPDIR`/`/tmp`）不作为整树条目，改为逐子项热点。
4. 进度经节流通道推送；`Done(ScanReport)` 写回 `AppStore`，`save_last_scan` 落盘，默认勾选 = 全部 `Safe` 项。
5. 结束态区分四种文案：已取消 / 预算耗尽 / 有错误 / 完成；预算耗尽与有错误绝不显示为「干净完成」。

**2. 清理与撤销（Clean / Undo）**

1. `run_cleanup` 只取**当前视图可见**的勾选项（另有 `run_cleanup_all` 显式全量，两者都排除 `Protected`）。
2. `spawn_cleanup` 将 `RegistryLeftover` 与文件项分流；快照 `dry_run`，计算 `cleanup_allowed_roots`，注入提权状态与安装包二次校验器。
3. `CleanupExecutor::validate_item` 逐项复核路径组件、allowed roots、类别闸门；然后移入 `trash_dir()`，写入 provenance 清单与 `cleanup_history.json`。
4. 注册表项走 `reg export` 备份后删除（`kind = RegistryKey`），提权缺失时置 `elevation_required`，UI 转为「以管理员身份重启」动作。该提权提示**仅 Windows 成立**（`needs_elevation` 以 `cfg!(windows)` 为前提）；Unix 权限拒绝按普通失败上报并保留系统错误文案，由用户自行以 `sudo` 重试。
5. 撤销：`restore_trashed` 把文件移回原路径；历史抽屉可逐条恢复、清空回收区并刷新 `trash_usage`。

**3. 应用卸载（Apps）**

1. `

…
## 技术选型
- **语言/构建**：Rust，edition 2024，workspace 版本 `1.3.1`；release `lto=fat`、`codegen-units=1`、`panic=abort`、`opt-level=z`、`strip`。
- **UI**：`gpui-kit 0.12`（Longbridge 工具箱，仅此一个 UI 依赖）、GPUI 渲染；自定义 `TitleBar`、`uniform_list` 虚拟列表、`InputState`/`Textarea`、内置按钮变体与 `AlertDialog` 确认框。
- **系统集成**：`tray-icon` + `muda`（托盘/菜单，运行时按平台决定是否安装）、`rfd`（文件夹选择）、`sysinfo`（进程/内存）、`directories`（`ProjectDirs` 路径）、`walkdir`（遍历）、`uuid`（条目 ID）、`chrono`（时间）。
- **平台 crate**：Windows `winreg` + `windows-sys`（MSI API、Shell、COM、提权）；macOS `objc` + `plist`（外观/LaunchAgent/应用图标）；Unix `libc`（Linux 以 `geteuid() == 0` 判定 root，仅用于决定是否还有权限问题的补救空间）。
- **序列化/配置**：`serde` + `serde_json`，设置 `SETTINGS_SCHEMA_VERSION = 2` 显式迁移，报告文件均为 JSON。
- **可观测性**：`tracing` + `tracing-subscriber`（env-filter），日志/崩溃/诊断导出统一落 `diagnostics_dir()`。
- **构建与打包**：`build.rs`（图标同步 + Windows 资源嵌入，按 `CARGO_CFG_TARGET_OS` 判定）、`embed-resource`、`rust-embed` 资源、`scripts/bundle-macos.sh`、`scripts/bundle-windows.ps1`、`scripts/bundle-linux.sh`（FHS tar.gz：`usr/bin` + `usr/share/applications/*.desktop` + `hicolor` 图标；`dpkg-deb` 存在时额外产出 `.deb`，缺 `dpkg-shlibdeps` 时回退到显式 GTK/X11 依赖串）。
- **规则本地化流水线**：`scripts/rule-description-translation

…
## 系统边界
| 边界 | 内容 | 信任/安全策略 |
|------|------|----------------|
| 用户文件系统 | 配置的扫描根、项目构建产物、包管理器缓存、`$TEMP`/`TMPDIR` 子项、大文件 | 最小条目阈值 1 MiB；跳过符号链接；不猜测尺寸；嵌套项剪枝 |
| macOS 用户域 | `~/Library`（Caches/Containers/Group Containers/Saved State/WebKit）、`/Applications`、launchd 标签 | 孤儿判定要求合法反向域名 bundle id + 90 天未改；沙箱容器可能被 OS 拒绝，单列 `protected` |
| Linux 用户域 | XDG 缓存根（`$XDG_CACHE_HOME`，缺省 `~/.cache`）、白名单浏览器缓存（Chrome/Chromium/Edge/Brave/Firefox，仅缓存目录）、`~/.cargo`、`~/.npm`、Gradle/Maven/NuGet/Pub/uv/pip/Poetry/Go 等工具缓存 | 读取型保护名单：`bin`/`boot`/`dev`/`etc`/`lib*`/`proc`/`root`/`run`/`sbin`/`snap`/`sys`/`usr`/`var`；`/home`、`/opt`、`/media`、`/mnt` 保持可扫；`/tmp` 根不可重命名或删除，其子项正常清理；不触碰书签/Cookie/登录状态；不覆盖 `/var` 系统缓存与全局 Docker 数据 |
| Windows 注册表 | `HKLM`/`HKCU` 卸载键、`Software\<vendor>` 残留、启动项 Run 键 | `HKCU` 先 `reg export` 备份后删；`HKLM` 需提权且默认 `Protected` |
| Windows Installer | `C:\Windows\Installer` 的 `.msi`/`.msp`；MSI 产品/补丁清单 | 双清单交叉验证；不可读即保留；普查不完整则整源跳过；删除前逐项二次校验；需管理员令牌 |
| 进程与启动项 | 运行中进程、可执行路径、登录启动项（macOS/Windows） | 仅枚举与开关；结束进程需显式操作 |
| 权限边界 | 普通令牌 vs 提权令牌 | 图形化提权仅 Windows（`relaunch_elevated` 传递 `--scan`，失败原因映射为可操作提示，不静默）；macOS 无 UAC 门直接视为已提权；Linux 以 `geteuid() == 0` 判定，不提供图形提权，权限失败如实上报并

…
## 代码映射索引
| 概念 | 位置 | 备注 |
|------|------|------|
| 工作区与依赖版本 | `Cargo.toml` | members 三 crate；`gpui-kit = "0.12"` |
| 领域类型与风险/分桶 | `crates/clv-core/src/models.rs` | `ScanItem`、`RiskLevel`、`CleanupBucket`、`ScanReport` |
| 类型化分类 | `crates/clv-core/src/category.rs` | `CleanupCategory::cleanup_bucket` |
| 扫描引擎 | `crates/clv-core/src/scanner.rs` | 阶段推进、预算、复用缓存、活跃项目降级、临时根替换为逐子项 |
| 固定规则表 | `crates/clv-core/src/settings/project_rules.rs`、`global_rules.rs` | 按平台投影三套规则表（Windows/macOS/Linux）；新增规则需同步三语表并跑生成脚本 |
| 设置与持久化 | `crates/clv-core/src/settings/mod.rs`、`paths.rs` | `AppSettings`、`trash_dir`、`save_last_scan`；`paths.rs` 含平台扫描根、`env_temp_dir`、保护/破坏性路径闸门 |
| 清理与回收区 | `crates/clv-core/src/cleanup.rs` | `CleanupExecutor`、`restore_trashed`、`purge_all_trash`、`needs_elevation`（仅 Windows） |
| 应用卸载域 | `crates/clv-core/src/apps.rs` | `AppEntry`、`MatchQuality`、`scan_apps` |
| Agent 识别 | `crates/clv-core/src/agent.rs`、`agent_sessions.rs` | 原因组合与僵尸判定 |
| 系统缓存与临时热点 | `crates/clv-core/src/system_caches.rs`、`temp_hotspots.rs` | `cache_root`/`browser_roots` 分平台；`/tmp` 逐子项热点 |
| 规则/原因三语生成 | `scripts/generate-rule-descriptions.py`、`scripts/rule-description-translations.json` |

…
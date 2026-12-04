---
type: agent_context
project: clv3000-plus
title: Agent Architecture Context
source: .
---

## 项目概览
CLV3000 Plus 是一款**本地优先的开发者磁盘清理桌面应用**：它扫描开发目录、全局工具缓存、AI 编码工具会话与孤儿残留，用类型化规则识别可清理项，并标注技术栈与风险等级；它把用户勾选的条目**移入应用自管回收区**而非直接删除，并支持撤销。核心约束：无后端、无账号、无网络请求、无遥测；全部判断与数据留在本机；删除必须可回滚；`Protected` 路径永不可选。技术形态为 Rust 原生桌面应用（非 Electron），跨 macOS 与 Windows。
## 架构设计
工作区由三个 crate 组成，**单向依赖**：`clv-app → clv-platform → clv-core`。

| 层 / 容器 | 职责 | 关键约束 |
|---|---|---|
| `clv-app`（UI + 编排） | GPUI 桌面壳、九页视图、`AppStore` 状态、后台线程服务、托盘 | 不写业务判定；所有删除都经 `clv-core` 执行器执行 |
| `clv-platform`（OS 适配） | 磁盘、进程、启动项、卸载、注册表、MSI、文件选择框、提权 | 只提供平台事实，决策上送 core；路径判定复用 `clv_core::paths` |
| `clv-core`（领域） | 规则表、扫描编排、分桶、清理与回收区、i18n 消息枚举 | 不依赖 UI；平台数据经参数注入，可在任意 OS 单测 |

**分层要点**

- **状态单一来源**：`AppStore` 持有设置、当前页、最近扫描报告、选中 ID 集合、清理历史、回收区统计、应用扫描报告；UI 只读它派生的视图统计（如 `CleanupViewStats`）。
- **并发模型**：扫描、清理、应用扫描各由 `services/*` 在独立线程执行，通过 `mpsc::sync_channel(64)` 推送进度事件；UI 侧 `poll_*` 在主线程定时消费，不阻塞渲染。
- **平台数据注入**：`Scanner::with_windows_inputs(..)` 接收注册表、AppData 以及 Installer 缓存盘点快照；`InstallerCacheCensus`、`AppScanOptions`、`WindowsScanInputs` 同理，使 core 保持平台无关。
- **删除安全链**：`cleanup_allowed_roots` 限定范围 → **双层路径闸门**：扫描期用 `is_protected_system_path` 做遍历剪枝，执行期用更窄的 `is_destructive_system_path` 拒绝操作系统安装目录，但放行 `/Applications` 用户应用包与 Windows Installer 根目录下的 `.msi`/`.msp` → `RiskLevel::Protected` 拒绝 → 提权检测 → 记录到回收区。
- **路径事实集中在 core**：`clv-platform/src/windows_installer.rs` 通过 `clv_core::paths::{windows_installer_root, is_package_in_installer_root}` 获取缓存根并校验包路

…
## 模块地图
| 模块 | 职责 | 主要路径 |
|---|---|---|
| 领域模型与分桶 | `TechStack`/`RiskLevel`/`ScanItem`/`ScanReport`/`CleanupBucket` 与路径→分桶推导 | `crates/clv-core/src/models.rs`、`category.rs` |
| 规则表 | 69 条项目规则（15 技术栈）+ 全局缓存规则 + Agent 标记文件/命名模式 | `crates/clv-core/src/settings/{project_rules,global_rules,markers,rule}.rs` |
| 扫描编排 | 多阶段扫描、去重/父子剪枝、时间预算、取消、错误与增量尺寸复用 | `crates/clv-core/src/scanner.rs`、`large_files.rs` |
| 清理与回收区 | 干跑预演、允许根校验、移入回收区、历史持久化、批量/过期清除、恢复 | `crates/clv-core/src/cleanup.rs` |
| Agent 识别 | 约 20 个编码工具的会话/缓存目录（含环境变量覆盖）；试验项目启发式判定 | `crates/clv-core/src/agent_sessions.rs`、`agent.rs`、`messages/agent_reason.rs` |
| 系统缓存与孤儿 | 逐应用缓存、浏览器白名单缓存、高重建成本缓存；macOS/Windows 孤儿残留 | `crates/clv-core/src/system_caches.rs`、`orphans.rs`、`orphans_windows.rs` |
| Windows Installer 缓存 | 产品/补丁记录比对，判定无引用或被取代的 `.msi`/`.msp` | `crates/clv-core/src/installer_cache.rs` + `clv-platform/src/windows_installer.rs` |
| 应用卸载器 | 应用本体 + Library/AppData 残留 + 失效快捷方式 + 游离 bundle/死链，按匹配置信度绑定 | `crates/clv-core/src/apps.rs` + `clv-platform/src/windows_apps.rs` |
| 设置与持久化 | `AppSettings`（schema v2）、扫描根、排除路径、禁用规则、JSON 读写、诊断目录 | `crates/clv-core/src/settings/mod.rs`、`paths.rs` |
| 路径解析与保护 | 缓存根解析

…
## 核心流程
**1. 扫描**
1. `load_settings()` 读取设置（含 schema 迁移），UI 触发 `spawn_scan`，工作线程构造 `Scanner`（必要时注入 Windows 输入；Installer 缓存采集仅在 `include_installer_cache` 开启时进行）。
2. 扫描按固定阶段推进：全局缓存规则 → 系统缓存 → 孤儿残留 → Installer 缓存 → Agent 会话 → 扫描根下项目规则遍历 → Agent 试验项目启发式 → 大文件；系统缓存/孤儿、Installer 缓存、Agent 阶段分别受 `include_system_cleanup`、`include_installer_cache`、`include_agent_heuristics` 开关控制。
3. 每个命中都先经 `seen_paths` 去重和父子剪枝，再把命中项写入 `ScanItem`（栈/风险/分类/描述/项目根/修改时间）；期间按 300ms 节流上报进度。目录遍历会跳过 `is_scan_skip_dir` 返回 true 的目录（`.git`/`.svn`/`.hg`/`.terrain`），大文件遍历还会跳过 `node_modules`/`target`。
4. 扫描受 `scan_budget_ms`、`max_scan_depth`、排除路径、`AtomicBool` 取消控制；预算耗尽、取消、权限失败都写入 `ScanReport` 标记，避免把不完整结果伪装成完整结果。
5. 报告回传 UI 并持久化为 `last_scan.json`；默认勾选仅含 `Safe` 项。

**2. 清理与回滚**
1. 用户在清理页用「来源维度 `CleanupScope`」+「风险维度 `safe_only`」+ 搜索过滤后勾选，选中 ID 存于 `AppStore`。
2. `CleanupExecutor` 先校验允许根（含 Windows 下由 `windows_installer_root()` 追加的缓存根）与执行期系统破坏性路径；`dry_run` 模式只产出预览。
3. 执行时逐项移入应用回收区（同卷 rename，跨卷复制后删除）；注册表项改为 `reg export` 备份并标记 `TrashedEntryKind`。
4. 提权不足、OS 沙箱保护、普通失败分别归入 `elevation_required` / `protected` / `failed`；结果与撤销信息写入 `cleanup_history.json`。
5. 回收区按 `soft_delete_days` 过期清理，或从最近一条历史记录整体恢复；磁盘

…
## 技术选型
- **语言/构建**：Rust 2024 edition，workspace resolver 2，`rust-toolchain.toml` 固定工具链；release 采用 `lto="fat"`、`codegen-units=1`、`opt-level="z"`、`strip`、`panic="abort"`。
- **桌面 UI**：`gpui-kit 0.12`（GPUI 门面，含组件与 Lucide 资源），只声明该单一 UI 依赖。
- **系统集成**：`tray-icon` + `muda`（托盘与菜单）、`rfd`（目录选择）、`sysinfo`（进程/内存）、`directories`（配置与数据目录）、`plist`（macOS 属性列表）。
- **Windows 专项**：`winreg`、`windows-sys`（MSI API、COM、Shell、进程令牌）。
- **数据与文本**：`serde`/`serde_json`（全部持久化格式）、`chrono`、`uuid`、`walkdir`、`sys-locale`、`rust-embed`、`image`。
- **可观测性**：`tracing` + `tracing-subscriber`（release 限制为 info 级），日志落盘到诊断目录。
- **工具链脚本**：`scripts/generate-rule-descriptions.py` 由 `rule-description-translations.json` 生成 `rule_description.rs`；`bundle-macos.sh` / `bundle-windows.ps1` 打包。
## 系统边界
| 边界 | 交互内容 | 信任策略 |
|---|---|---|
| 本地文件系统 | 用户主目录开发目录、`~/Library`、`%LOCALAPPDATA%`/`%APPDATA%`、`%TEMP%` | 只读扫描；删除前校验允许根与破坏性系统路径 |
| 应用回收区 | `ProjectDirs("com","clv3000","plus")` 下 `trash/` 目录 | 删除为移动语义；可恢复；按保留天数清除 |
| Windows Installer / 注册表 | 缓存根由 `%SystemRoot%`（退回 `windir`）解析后拼 `Installer`；`HKLM`/`HKCU` 卸载键 | 需管理员令牌；根目录解析失败即整体放弃，绝不猜测；仅根级 `.msi`/`.msp` 可清理，`{GUID}` 子目录与其它文件仍视为系统保护；任何查询失败或盘点不完整即整体放弃提供；注册表删除前先导出 `.reg` |
| 登录项 / 启动项 | LaunchAgent 与 Windows 启动项/注册表 Run | 仅枚举与启停，不推断业务 |
| 进程 | 运行中进程与可执行路径 | 结束进程需显式操作；用于判断应用是否在运行 |
| 网络 | **无**：不发请求、不上传、无遥测、无更新检查 | 天然隔离 |
| 本地持久化 | `settings.json`、`last_scan.json`、`last_app_scan.json`、`ui_session.json`、`cleanup_history.json`（均为 JSON，位于 `ProjectDirs` 的 config/data_local 目录）；`diagnostics_dir()` 下另有崩溃日志、发布日志与诊断导出 | 解析失败时备份并迁移，不静默丢弃 |
| 提权边界 | `is_elevated` / `relaunch_elevated`，以 `--scan` 参数重启 | 提权只影响能否删除，不改变判定 |
## 代码映射索引
| 概念 | 位置 | 备注 |
|---|---|---|
| 工作区与依赖版本 | `Cargo.toml` | 三成员、统一 workspace 依赖、release 档；当前版本 1.3.1 |
| 应用入口/窗口/托盘循环 | `crates/clv-app/src/main.rs`、`tray.rs` | `--minimized`、`--scan` 参数语义 |
| 全局状态与页面路由 | `crates/clv-app/src/app/state.rs` | `AppStore`、`AppPage`、`CleanupScope` |
| 三栏壳与进度 HUD | `crates/clv-app/src/app/{shell,hud}.rs` | 布局与浮层 |
| 后台服务桥接 | `crates/clv-app/src/services/{scan,cleanup,apps}.rs` | 线程 + `sync_channel` + `poll_*`；扫描服务按开关采集 Installer 缓存盘点 |
| 扫描编排 | `crates/clv-core/src/scanner.rs` | 阶段顺序、开关门控、预算、去重、剪枝 |
| 领域模型与分桶 | `crates/clv-core/src/models.rs`、`category.rs` | `ScanItem`/`RiskLevel`/`CleanupBucket` |
| 清理执行器与回收区 | `crates/clv-core/src/cleanup.rs` | 干跑、移动、历史、恢复、过期清除、允许根 |
| 路径解析与保护闸门 | `crates/clv-core/src/paths.rs` | `windows_installer_root`、`is_package_in_installer_root`、`is_protected_system_path` vs `is_destructive_system_path`、`is_scan_skip_dir`、`expand_scan_path` |
| 设置读写与诊断目录 | `crates/clv-core/src/settings/mod.rs` | `AppSettings`（`SETTINGS_SCHEMA_VERSION`）、`load/save_settings`、`diagnostics_dir`、`trash_dir` |
| 规则表与标记文件 | `crates/clv-core/src/settings/` | 项目/全局规则、Agent 标记、schema 迁移 |
| 规则描述与三语翻译 | `crates/clv-cor

…
## 项目概览
CLV3000 Plus 是一款**本地优先的开发者磁盘清理桌面应用**：它扫描开发目录、全局工具缓存、AI 编码工具会话与孤儿残留，用类型化规则识别可清理项，并标注技术栈与风险等级；它把用户勾选的条目**移入应用自管回收区**而非直接删除，并支持撤销。核心约束：无后端、无账号、无网络请求、无遥测；全部判断与数据留在本机；删除必须可回滚；`Protected` 路径永不可选。技术形态为 Rust 原生桌面应用（非 Electron），跨 macOS 与 Windows。
## 架构设计
工作区由三个 crate 组成，**单向依赖**：`clv-app → clv-platform → clv-core`。

| 层 / 容器 | 职责 | 关键约束 |
|---|---|---|
| `clv-app`（UI + 编排） | GPUI 桌面壳、九页视图、`AppStore` 状态、后台线程服务、托盘 | 不写业务判定；所有删除都经 `clv-core` 执行器执行 |
| `clv-platform`（OS 适配） | 磁盘、进程、启动项、卸载、注册表、MSI、文件选择框、提权 | 只提供平台事实，决策上送 core；路径判定复用 `clv_core::paths` |
| `clv-core`（领域） | 规则表、扫描编排、分桶、清理与回收区、i18n 消息枚举 | 不依赖 UI；平台数据经参数注入，可在任意 OS 单测 |

**分层要点**

- **状态单一来源**：`AppStore` 持有设置、当前页、最近扫描报告、选中 ID 集合、清理历史、回收区统计、应用扫描报告；UI 只读它派生的视图统计（如 `CleanupViewStats`）。
- **并发模型**：扫描、清理、应用扫描各由 `services/*` 在独立线程执行，通过 `mpsc::sync_channel(64)` 推送进度事件；UI 侧 `poll_*` 在主线程定时消费，不阻塞渲染。
- **平台数据注入**：`Scanner::with_windows_inputs(..)` 接收注册表、AppData 以及 Installer 缓存盘点快照；`InstallerCacheCensus`、`AppScanOptions`、`WindowsScanInputs` 同理，使 core 保持平台无关。
- **删除安全链**：`cleanup_allowed_roots` 限定范围 → **双层路径闸门**：扫描期用 `is_protected_system_path` 做遍历剪枝，执行期用更窄的 `is_destructive_system_path` 拒绝操作系统安装目录，但放行 `/Applications` 用户应用包与 Windows Installer 根目录下的 `.msi`/`.msp` → `RiskLevel::Protected` 拒绝 → 提权检测 → 记录到回收区。
- **路径事实集中在 core**：`clv-platform/src/windows_installer.rs` 通过 `clv_core::paths::{windows_installer_root, is_package_in_installer_root}` 获取缓存根并校验包路

…
## 模块地图
| 模块 | 职责 | 主要路径 |
|---|---|---|
| 领域模型与分桶 | `TechStack`/`RiskLevel`/`ScanItem`/`ScanReport`/`CleanupBucket` 与路径→分桶推导 | `crates/clv-core/src/models.rs`、`category.rs` |
| 规则表 | 69 条项目规则（15 技术栈）+ 全局缓存规则 + Agent 标记文件/命名模式 | `crates/clv-core/src/settings/{project_rules,global_rules,markers,rule}.rs` |
| 扫描编排 | 多阶段扫描、去重/父子剪枝、时间预算、取消、错误与增量尺寸复用 | `crates/clv-core/src/scanner.rs`、`large_files.rs` |
| 清理与回收区 | 干跑预演、允许根校验、移入回收区、历史持久化、批量/过期清除、恢复 | `crates/clv-core/src/cleanup.rs` |
| Agent 识别 | 约 20 个编码工具的会话/缓存目录（含环境变量覆盖）；试验项目启发式判定 | `crates/clv-core/src/agent_sessions.rs`、`agent.rs`、`messages/agent_reason.rs` |
| 系统缓存与孤儿 | 逐应用缓存、浏览器白名单缓存、高重建成本缓存；macOS/Windows 孤儿残留 | `crates/clv-core/src/system_caches.rs`、`orphans.rs`、`orphans_windows.rs` |
| Windows Installer 缓存 | 产品/补丁记录比对，判定无引用或被取代的 `.msi`/`.msp` | `crates/clv-core/src/installer_cache.rs` + `clv-platform/src/windows_installer.rs` |
| 应用卸载器 | 应用本体 + Library/AppData 残留 + 失效快捷方式 + 游离 bundle/死链，按匹配置信度绑定 | `crates/clv-core/src/apps.rs` + `clv-platform/src/windows_apps.rs` |
| 设置与持久化 | `AppSettings`（schema v2）、扫描根、排除路径、禁用规则、JSON 读写、诊断目录 | `crates/clv-core/src/settings/mod.rs`、`paths.rs` |
| 路径解析与保护 | 缓存根解析

…
## 核心流程
**1. 扫描**
1. `load_settings()` 读取设置（含 schema 迁移），UI 触发 `spawn_scan`，工作线程构造 `Scanner`（必要时注入 Windows 输入；Installer 缓存采集仅在 `include_installer_cache` 开启时进行）。
2. 扫描按固定阶段推进：全局缓存规则 → 系统缓存 → 孤儿残留 → Installer 缓存 → Agent 会话 → 扫描根下项目规则遍历 → Agent 试验项目启发式 → 大文件；系统缓存/孤儿、Installer 缓存、Agent 阶段分别受 `include_system_cleanup`、`include_installer_cache`、`include_agent_heuristics` 开关控制。
3. 每个命中都先经 `seen_paths` 去重和父子剪枝，再把命中项写入 `ScanItem`（栈/风险/分类/描述/项目根/修改时间）；期间按 300ms 节流上报进度。目录遍历会跳过 `is_scan_skip_dir` 返回 true 的目录（`.git`/`.svn`/`.hg`/`.terrain`），大文件遍历还会跳过 `node_modules`/`target`。
4. 扫描受 `scan_budget_ms`、`max_scan_depth`、排除路径、`AtomicBool` 取消控制；预算耗尽、取消、权限失败都写入 `ScanReport` 标记，避免把不完整结果伪装成完整结果。
5. 报告回传 UI 并持久化为 `last_scan.json`；默认勾选仅含 `Safe` 项。

**2. 清理与回滚**
1. 用户在清理页用「来源维度 `CleanupScope`」+「风险维度 `safe_only`」+ 搜索过滤后勾选，选中 ID 存于 `AppStore`。
2. `CleanupExecutor` 先校验允许根（含 Windows 下由 `windows_installer_root()` 追加的缓存根）与执行期系统破坏性路径；`dry_run` 模式只产出预览。
3. 执行时逐项移入应用回收区（同卷 rename，跨卷复制后删除）；注册表项改为 `reg export` 备份并标记 `TrashedEntryKind`。
4. 提权不足、OS 沙箱保护、普通失败分别归入 `elevation_required` / `protected` / `failed`；结果与撤销信息写入 `cleanup_history.json`。
5. 回收区按 `soft_delete_days` 过期清理，或从最近一条历史记录整体恢复；磁盘

…
## 技术选型
- **语言/构建**：Rust 2024 edition，workspace resolver 2，`rust-toolchain.toml` 固定工具链；release 采用 `lto="fat"`、`codegen-units=1`、`opt-level="z"`、`strip`、`panic="abort"`。
- **桌面 UI**：`gpui-kit 0.12`（GPUI 门面，含组件与 Lucide 资源），只声明该单一 UI 依赖。
- **系统集成**：`tray-icon` + `muda`（托盘与菜单）、`rfd`（目录选择）、`sysinfo`（进程/内存）、`directories`（配置与数据目录）、`plist`（macOS 属性列表）。
- **Windows 专项**：`winreg`、`windows-sys`（MSI API、COM、Shell、进程令牌）。
- **数据与文本**：`serde`/`serde_json`（全部持久化格式）、`chrono`、`uuid`、`walkdir`、`sys-locale`、`rust-embed`、`image`。
- **可观测性**：`tracing` + `tracing-subscriber`（release 限制为 info 级），日志落盘到诊断目录。
- **工具链脚本**：`scripts/generate-rule-descriptions.py` 由 `rule-description-translations.json` 生成 `rule_description.rs`；`bundle-macos.sh` / `bundle-windows.ps1` 打包。
## 系统边界
| 边界 | 交互内容 | 信任策略 |
|---|---|---|
| 本地文件系统 | 用户主目录开发目录、`~/Library`、`%LOCALAPPDATA%`/`%APPDATA%`、`%TEMP%` | 只读扫描；删除前校验允许根与破坏性系统路径 |
| 应用回收区 | `ProjectDirs("com","clv3000","plus")` 下 `trash/` 目录 | 删除为移动语义；可恢复；按保留天数清除 |
| Windows Installer / 注册表 | 缓存根由 `%SystemRoot%`（退回 `windir`）解析后拼 `Installer`；`HKLM`/`HKCU` 卸载键 | 需管理员令牌；根目录解析失败即整体放弃，绝不猜测；仅根级 `.msi`/`.msp` 可清理，`{GUID}` 子目录与其它文件仍视为系统保护；任何查询失败或盘点不完整即整体放弃提供；注册表删除前先导出 `.reg` |
| 登录项 / 启动项 | LaunchAgent 与 Windows 启动项/注册表 Run | 仅枚举与启停，不推断业务 |
| 进程 | 运行中进程与可执行路径 | 结束进程需显式操作；用于判断应用是否在运行 |
| 网络 | **无**：不发请求、不上传、无遥测、无更新检查 | 天然隔离 |
| 本地持久化 | `settings.json`、`last_scan.json`、`last_app_scan.json`、`ui_session.json`、`cleanup_history.json`（均为 JSON，位于 `ProjectDirs` 的 config/data_local 目录）；`diagnostics_dir()` 下另有崩溃日志、发布日志与诊断导出 | 解析失败时备份并迁移，不静默丢弃 |
| 提权边界 | `is_elevated` / `relaunch_elevated`，以 `--scan` 参数重启 | 提权只影响能否删除，不改变判定 |
## 代码映射索引
| 概念 | 位置 | 备注 |
|---|---|---|
| 工作区与依赖版本 | `Cargo.toml` | 三成员、统一 workspace 依赖、release 档；当前版本 1.3.1 |
| 应用入口/窗口/托盘循环 | `crates/clv-app/src/main.rs`、`tray.rs` | `--minimized`、`--scan` 参数语义 |
| 全局状态与页面路由 | `crates/clv-app/src/app/state.rs` | `AppStore`、`AppPage`、`CleanupScope` |
| 三栏壳与进度 HUD | `crates/clv-app/src/app/{shell,hud}.rs` | 布局与浮层 |
| 后台服务桥接 | `crates/clv-app/src/services/{scan,cleanup,apps}.rs` | 线程 + `sync_channel` + `poll_*`；扫描服务按开关采集 Installer 缓存盘点 |
| 扫描编排 | `crates/clv-core/src/scanner.rs` | 阶段顺序、开关门控、预算、去重、剪枝 |
| 领域模型与分桶 | `crates/clv-core/src/models.rs`、`category.rs` | `ScanItem`/`RiskLevel`/`CleanupBucket` |
| 清理执行器与回收区 | `crates/clv-core/src/cleanup.rs` | 干跑、移动、历史、恢复、过期清除、允许根 |
| 路径解析与保护闸门 | `crates/clv-core/src/paths.rs` | `windows_installer_root`、`is_package_in_installer_root`、`is_protected_system_path` vs `is_destructive_system_path`、`is_scan_skip_dir`、`expand_scan_path` |
| 设置读写与诊断目录 | `crates/clv-core/src/settings/mod.rs` | `AppSettings`（`SETTINGS_SCHEMA_VERSION`）、`load/save_settings`、`diagnostics_dir`、`trash_dir` |
| 规则表与标记文件 | `crates/clv-core/src/settings/` | 项目/全局规则、Agent 标记、schema 迁移 |
| 规则描述与三语翻译 | `crates/clv-cor

…
# 平台适配层

**模块路径**：`crates/clv-platform/src/{lib,disk,process,startup,elevation,dialog,windows_apps,windows_installer}.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这个 crate 是整个 workspace 里**唯一允许直接调用操作系统 API** 的地方。它的职责不是做业务判断，而是把\"文件系统之外的机器状态\"翻译成领域层能理解的结构：磁盘卷、进程、启动项、注册表、MSI 库存、UAC 提权、系统对话框。

它存在的意义可以用一句话概括：**让 `clv-core` 在任意主机上都能编译和测试**。所有 `#[cfg(windows)]` 的 Win32 调用、所有 `objc`/`sysinfo`/`libc` 的平台分支，都被关在这个 crate 里；非目标平台上，它们退化为返回空值的 stub，而不是 `unimplemented!()`。目前它服务三个目标：macOS（objc + plist）、Windows（Win32 + MSI）与 Linux（libc + XDG 约定），三者共享磁盘/进程/对话框，后两者的独有能力彼此不重叠。

## 核心功能点

1. **磁盘与挂载点**：`primary_disk_usage()` 汇总本地固定盘的使用量；`MountTable` 提供\"路径落在哪个卷\"与\"该卷可用字节\"，用于跨卷预检（`disk.rs:11`、`101-149`）。macOS 上处理 `/System/Volumes/Data` 这类嵌套挂载，Windows 上处理盘符。

2. **进程枚举与终止**：`ProcessEnumerator` 按 `ProcessSort` 排序返回 `ProcessInfo`；`kill_process` 在 Unix 上\"仅在确认是进程组 leader 时才整组终止\"，Windows 上直接 `TerminateProcess`（`process.rs:93-230`）。`running_executable_paths()` 给应用扫描判断\"应用是否在运行\"。

3. **启动项枚举与开关**：`list_startup_items` 覆盖 LaunchAgent、LoginItem、HKCU Run 等；`set_startup_enabled` 在禁用前备份原值以支持精确回滚；`set_self_startup` 管理应用自身开机自启（`startup.rs:50-110`）。Linux 没有启动项后端，`list_startup_items` 返回空集合，UI 侧直接把入口隐藏，而不是展示一个永远为空的页面。

4. **UAC 提权**：`is_elevated()` 在 Windows 上用 `OpenProcessToken` + `TokenElevation` 判断；`relaunch_elevated()` 用 `ShellExecuteW` 的 `runas` 动词重启自身并携带 `--scan`，在独立线程里跑 COM STA，失败时把 `SE_ERR_*` 映射成可读原因（`elevation.rs:20-140`）。macOS 没有提权闸门，固定返回 `true`；Linux 没有 `runas` 流程，返回真实的 `libc::geteuid() == 0`，因为"当前是不是 root"仍然决定一次权限拒绝能否重试成功（`elevation.rs:29-38`）。

5. **文件选择对话框**：`pick_folders` 用 `rfd` 弹出原生多选目录对话框（`dialog.rs`）。

6. **注册表残留与卸载（Windows）**：`collect_windows_scan_inputs` 枚举 HKLM/WOW6432Node/HKCU 的卸载键、`Software\<vendor>` 残留候选、`.lnk` 文件名、AppData/ProgramData 残留根；`clean_registry_keys` 强制先 `reg export` 备份再删除；`restore_registry_backup` 用 `reg import` 恢复；`run_uninstaller` 解析 `UninstallString` 后直接 `CreateProcess`，不经 `cmd /C`，带超时与 stderr 捕获（`windows_apps.rs:44-160`）。

7. **MSI 普查与复核（Windows）**：`collect_installer_cache_census` 与 `verify_installer_item` 封装 `MsiEnumProductsExW` 等 API，向 `clv-core` 提供只读库存（见\"Windows 安装包缓存\"模块）。

8. **跨平台编译保证**：每个文件都有 `#[cfg(not(windows))]` 或 `#[cfg(target_os = "macos")]` / `#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]` 的替代实现，返回空集合或 `Ok(())`，保证 workspace 在任意主机上 `cargo check` 通过。Linux 现在既是测试宿主也是发布目标，因此它的分支不是"降级 stub"，而是真实实现：`is_elevated` 读有效 UID，启动项与自启仍为空实现（`startup.rs:33-36`）。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `MountTable` | `crates/clv-platform/src/disk.rs:101` | 路径 → 挂载点 → 可用字节 |
| `DiskVolume` | `crates/clv-platform/src/disk.rs:76` | 卷名、挂载点、总量、可用量 |
| `primary_disk_usage` | `crates/clv-platform/src/disk.rs:11` | 主盘使用量汇总 |
| `ProcessEnumerator` | `crates/clv-platform/src/process.rs:32` | 进程枚举与排序 |
| `ProcessInfo` | `crates/clv-platform/src/process.rs:23` | 进程名、PID、CPU、内存、分类 |
| `kill_process` | `crates/clv-platform/src/process.rs:93` | 结束进程（平台分派） |
| `running_executable_paths` | `crates/clv-platform/src/process.rs:107` | 运行中可执行文件路径集合 |
| `StartupItem` | `crates/clv-platform/src/startup.rs:23` | 启动项：名称、命令、来源、影响 |
| `set_startup_enabled` | `crates/clv-platform/src/startup.rs:65` | 启用/禁用（带备份） |
| `is_elevated` | `crates/clv-platform/src/elevation.rs:20` | 当前是否具备管理员/root 权限（三平台语义不同） |
| `relaunch_elevated` | `crates/clv-platform/src/elevation.rs:30` | UAC 重启自身 |
| `pick_folders` | `crates/clv-platform/src/dialog.rs` | 原生目录选择 |
| `collect_windows_scan_inputs` | `crates/clv-platform/src/windows_apps.rs:44` | 注册表 / AppData / 快捷方式输入 |
| `clean_registry_keys` | `crates/clv-platform/src/windows_apps.rs:60` | 备份后删除注册表键 |
| `run_uninstaller` | `crates/clv-platform/src/windows_apps.rs:105` | 执行官方卸载串 |
| `collect_installer_cache_census` | `crates/clv-platform/src/windows_installer.rs` | MSI 库存普查 |

这个表的组织方式反映了 crate 的边界：`disk`/`process`/`startup` 是跨平台的（内部按 `cfg` 分派），`windows_apps`/`windows_installer` 是 Windows 专属，`elevation` 是平台语义差异最大的模块（Windows 有提权流程、Linux 读有效 UID、macOS 恒为真），`dialog` 由 `rfd` 统一。`lib.rs` 只做再导出，把 `windows_*` 也导出，是因为上层用 `cfg` 决定是否调用，而不是靠模块可见性。

## 内部数据流

```mermaid
flowchart TD
    A["clv-app / clv-core"] --> B["clv-platform 公开 API"]
    B --> C{"平台?"}
    C -->|"macOS / Linux"| D["通用实现<br/>sysinfo / objc / 文件系统"]
    C -->|"Windows"| E["Win32 实现<br/>winreg / windows-sys / MSI"]
    D --> F["DiskVolume / ProcessInfo / StartupItem"]
    E --> F
    E --> G["WindowsScanInputs<br/>注册表应用 + 残留 + 快捷方式"]
    E --> H["InstallerCacheCensus<br/>产品 + 补丁 + 文件"]
    F --> I["clv-core 领域逻辑"]
    G --> I
    H --> I
    B --> J["副作用 API<br/>kill / set_startup / clean_registry / run_uninstaller / relaunch_elevated"]
    J --> K["操作系统"]
```

**关键步骤说明**：

1. 上层只通过 `lib.rs` 的再导出调用，不直接 `use clv_platform::windows_apps`，这样平台专属 API 的可见性由 `cfg` 控制。
2. 读操作（枚举）与写操作（kill、禁用启动项、删注册表、卸载）严格分开；写操作全部返回 `anyhow::Result`，由上层决定如何呈现失败。
3. `WindowsScanInputs` 与 `InstallerCacheCensus` 是\"数据快照\"，在 `clv-core` 里做判定；平台层不持有业务规则。
4. `run_uninstaller` 的退出码被原样返回，由 `AppStore` 解释\"成功 / 需要重启 / 用户取消 / 失败\"。

## 关键接口与扩展点

- **新增平台能力**：在对应文件加 `pub fn`，在 `lib.rs` 再导出；非目标平台提供 stub。不要在 `clv-core` 里加 `cfg`。
- **新增 Windows 扫描输入**：扩展 `WindowsScanInputs`（在 `clv-core::apps` 定义），在 `collect_windows_scan_inputs` 里填充。
- **新增启动项来源**：扩展 `StartupKind` 与 `list_startup_items`，同步 UI 标签。
- **调整提权流程**：`relaunch_elevated` 目前固定附加 `--scan`；如果未来有别的\"提权后动作\"，需要参数化而不是复制函数。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| `clv-core` | 被依赖 | `WindowsScanInputs`、`InstallerCacheCensus`、`MountTable` | 纯数据注入 |
| 应用外壳 | 被调用 | 磁盘/进程/启动项/提权/对话框 | 视图与状态 |
| 清理执行器 | 被调用 | `verify_installer_item`、`clean_registry_keys`、`restore_registry_backup` | 安装包复核与注册表备份 |
| 应用卸载域 | 被调用 | `collect_windows_scan_inputs`、`run_uninstaller` | 注册表应用与卸载 |
| 视图 | 被依赖 | `ProcessInfo`、`StartupItem`、`DiskVolume` | 只读展示 |

## 跨模块协作场景

**在\"跨卷预检\"中**：`AppStore` 在清理前调用 `MountTable` 判断回收区与选中项是否在同一卷；如果跨卷且 `soft_delete` 且字节数超过目标卷可用空间，直接拒绝，避免\"复制到一半把系统盘填满\"。

**在\"提权重启\"中**：清理遇到 `elevation_required` → UI 显示按钮 → `request_elevation` → `relaunch_elevated` → 新进程带 `--scan` 启动 → 第二次扫描拿到完整 MSI 普查。这条链路只在 Windows 成立：`needs_elevation` 现在带 `cfg!(windows)` 守卫（`cleanup.rs:1004-1010`），Linux 上的权限拒绝按普通失败上报并保留系统错误信息，而不是给出一个本应用无法执行的"以管理员身份重启"。

**在\"应用卸载\"中**：`run_uninstaller` 执行官方卸载串；成功后应用重新扫描；`clean_registry_keys` 清理残留键，备份文件进入回收区，恢复时 `restore_registry_backup` 用 `reg import`。

## 性能考量

- **sysinfo 只在需要时刷新**：进程枚举与磁盘查询都是按需调用，不在后台持续采样。
- **注册表枚举一次完成**：`collect_windows_scan_inputs` 一次遍历多个 hive，结果整体交给扫描线程，避免反复打开注册表。
- **MSI API 调用偏贵**：普查只在扫描开始做一次，逐项复核只对选中项做。
- **非目标平台零成本**：stub 返回空集合，不引入运行时分支。

## 实现亮点

最值得学习的是**\"读宽写窄\"的 API 设计**。读操作（枚举磁盘、进程、启动项、注册表应用）尽量宽容，返回尽可能多的信息，让上层做判断；写操作（kill、禁用启动项、删注册表、卸载）尽量窄，每个都要求明确参数、返回可诊断错误、并在破坏性动作前备份。这种不对称让\"浏览\"很自由，而\"动手\"很谨慎。

第二个亮点是**提权失败的可诊断性**。`relaunch_elevated` 不是简单返回 `Err("failed")`，而是把 `ShellExecuteW` 的 `SE_ERR_*` 映射成\"用户取消了 UAC\"\"找不到程序\"这类可读原因。对一个需要用户配合的操作，错误信息本身就是体验的一部分。

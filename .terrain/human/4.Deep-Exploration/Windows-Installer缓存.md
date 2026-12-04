# Windows Installer 缓存

**模块路径**：`crates/clv-core/src/installer_cache.rs`、`crates/clv-platform/src/windows_installer.rs`
**生成日期**：2026-12-04

---

## 这个模块在做什么

Windows 的 `C:\Windows\Installer` 目录保存着每一个装过的 `.msi` 和 `.msp` 的缓存副本，用于后续的修复、修改和卸载。Windows 在不再引用某个包之后很久才会删掉文件，于是这个目录会无限增长，常见几十 GB。这个模块的任务是：**从 Windows 自己的产品/补丁记录里证明某个缓存包已经不再被引用，然后才提供删除建议**。

它的安全模型可以用一句话概括：**只要有任何一个环节读不出来，就当作「不能删」**。这不是过度保守，而是因为删掉一个仍被引用的 `.msi` 会导致对应软件后续无法修复或卸载，属于「清理工具造成永久损坏」的事故。模块宁可少清理，也不冒这个险。

## 核心功能点

1. **两份独立盘点**——平台层同时通过 MSI API 枚举产品和补丁，并读取注册表缓存；注册表结果只能「保留」文件，不能「提供」删除，因为注册表键一次交出整个名称列表，无法证明完整性（`crates/clv-core/src/installer_cache.rs:1-40`）。
2. **只处理根级包**——只有直接位于 `%SystemRoot%\Installer` 下的 `.msi`/`.msp` 才进入候选；`{GUID}` 子目录里的缓存组件文件仍视为系统保护（`crates/clv-core/src/paths.rs:190-224`）。
3. **两种删除理由**——`Orphaned`（没有任何已安装产品/补丁引用，且包自身声明的 ProductCode 也未安装）和 `Superseded`（Windows 记录某个更新补丁取代了它、该补丁不可卸载、没有产品仍应用它、也没有产品持有可回滚的补丁）（`installer_cache.rs:1-30`）。
4. **五道跳过门**——根目录不可用、未提权、盘点不完整、安装器忙碌、包太小（<1MB）或太新（1 小时内写入）都会跳过并给出 `InstallerCacheSkipReason`（`installer_cache.rs:131-160`、`installer_cache.rs:180-200`）。
5. **删除前实时复核**——扫描可能发生在几小时前，期间可能开始了新的安装。`still_removable` 在删除前重新问一次 Windows；没有 verifier 时执行器直接拒绝（fail-closed）（`installer_cache.rs:232-262`）。
6. **只读总量提示**——未提权时仍然报告「这个目录里有多少空间可以审查」，但不提供任何可删条目，UI 据此邀请用户「以管理员身份重启」（`installer_cache.rs:190-200`）。
7. **平台只供事实**——`collect_installer_cache_census` 与 `verify_installer_item` 是平台层仅有的两个入口；判定链全部在 core，因此可以在 macOS 上用合成 census 单测（`crates/clv-platform/src/windows_installer.rs:24-60`）。

## 关键组件

| 组件/类型 | 文件路径 | 一句话职责 |
|---------|---------|----------|
| `InstallerCacheCensus` | `crates/clv-core/src/installer_cache.rs:110` | 平台采集的全部事实 |
| `InstallerCacheFile` | `installer_cache.rs:95` | 一个缓存包及其声明身份 |
| `InstallerProductRecord` | `installer_cache.rs:86` | 已安装产品记录 |
| `InstallerPatchRecord` | `installer_cache.rs:75` | 补丁注册记录 |
| `InstallerCacheReport` | `installer_cache.rs:152` | 分类结果 |
| `InstallerCacheSkipReason` | `installer_cache.rs:131` | 跳过原因 |
| `classify` | `installer_cache.rs:166` | 分类入口 |
| `still_removable` | `installer_cache.rs:232` | 删除前复核 |
| `collect_installer_cache_census` | `crates/clv-platform/src/windows_installer.rs:24` | 平台采集 |
| `verify_installer_item` | `windows_installer.rs:37` | 平台复核 |

## 内部数据流

```mermaid
flowchart TD
    A["collect_installer_cache_census<br/>MSI API + 注册表"] --> B["InstallerCacheCensus<br/>products / patches / files"]
    B --> C{"cache_root 可用?"}
    C -->|否| D["Skip: Unavailable"]
    C -->|是| E{"已提权?"}
    E -->|否| F["Skip: NotElevated<br/>只报总量"]
    E -->|是| G{"盘点完整?"}
    G -->|否| H["Skip: CensusIncomplete"]
    G -->|是| I{"安装器忙碌?"}
    I -->|是| J["Skip: InstallerBusy"]
    I -->|否| K["逐文件 verdict"]
    K --> L{"被产品/补丁引用?"}
    L -->|是| M["Keep"]
    L -->|否| N{"被更新补丁取代?"}
    N -->|是| O["Superseded<br/>R191"]
    N -->|否| P["Orphaned<br/>R190"]
    M --> Q["InstallerCacheSummary"]
    O --> Q
    P --> Q
```

**关键步骤说明**：

1. 平台层枚举产品、补丁、缓存文件，读取每个包声明的 ProductCode / PatchCode / 目标产品，形成 `census`。
2. `classify` 先检查根目录、提权、完整性、忙碌状态；任何一项不满足就整体跳过，绝不部分提供。
3. 对每个文件，`VerdictContext` 检查产品记录、补丁记录、包自身声明和注册表认领路径；命中「被引用」就保留。
4. 未引用时再判断是否被更新补丁取代；是则标 `Superseded`，否则标 `Orphaned`。
5. 结果按路径排序，摘要记录保留/孤儿/被取代的文件数与字节数。

## 关键接口与扩展点

`classify(census, now, cancel)` 是纯函数，输入完全由 `InstallerCacheCensus` 决定；测试可以构造任意产品/补丁/文件组合。`still_removable(census, item)` 是执行前复核的接口，`CleanupExecutor::with_installer_verifier` 接收一个同签名的闭包（`cleanup.rs:421-432`）。

要支持新的删除理由，扩展 `FileVerdict` 与 `RuleDescription`；要支持新的证据来源，扩展 `InstallerCacheCensus` 字段和平台采集逻辑，但必须遵守「只能保留、不能提供删除」的约束。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---------|------|---------|------|
| 扫描引擎 | 被依赖 | `classify` → `ScanItem` | Installer 阶段 |
| 清理执行器 | 被依赖 | `still_removable` via `InstallerVerifier` | 删除前复核 |
| 平台层 | 依赖 | `collect_installer_cache_census`、`verify_installer_item` | 全部 Windows 事实 |
| 路径安全 | 依赖 | `windows_installer_root`、`is_package_in_installer_root` | 只放行根级包 |
| 提权 | 依赖 | `is_elevated` | 决定是否能提供删除 |
| 视图层 | 被依赖 | `InstallerCacheSummary`、`InstallerCacheSkipReason` | 展示跳过原因与总量 |

## 跨模块协作场景

**在「全盘扫描」中**：`services/scan.rs` 只在 `include_installer_cache` 开启时调用 `collect_installer_cache_census()`，把结果塞进 `WindowsScanInputs`；扫描器在 Installer 阶段调用 `classify`，把条目与摘要一起放进报告（`scanner.rs:390-420`）。

**在「清理」中**：Installer 条目默认是 `Caution` 且不预选；用户勾选后，执行器要求 `installer_verifier` 存在并返回 `Ok(())` 才删除。如果扫描后 Windows 开始安装新软件，复核会返回 `Err`，条目被拒绝（`cleanup.rs:512-518`）。

**在「提权重启」中**：UI 检测到 `elevation_required` 或 `NotElevated` 时提供「以管理员身份重启」；重启带 `--scan` 参数，启动后立即重新扫描，让只有管理员才能列出的包出现在列表里（`crates/clv-app/src/main.rs:105-110`）。

## 性能考量

Installer 盘点只在 Windows 且开关开启时执行，且只读元数据，不计算目录体积。`classify` 对每个文件做常数次哈希查找，复杂度与文件数线性相关。真正的开销在平台层 MSI API 枚举，因此它被放在工作线程，不阻塞 UI。

## 实现亮点

最值得学习的是「**完整性优先于召回率**」。绝大多数清理工具会尽量多列条目；这个模块反其道而行：盘点不完整就一个都不提供，未提权就只报总量，包身份读不出来就保留。这背后是一个清晰的成本判断——误删一个仍被引用的安装包，代价是用户某天无法修复/卸载软件，而漏删只是少释放几 GB。

另一个亮点是「**注册表只做保留**」。注册表键能一次读出某个产品的所有缓存包，但它无法证明「没有遗漏」，所以只能用来把文件从候选里拿掉，不能用来把文件加进候选。这个不对称设计在代码里写得很明确（`installer_cache.rs:20-26`）。

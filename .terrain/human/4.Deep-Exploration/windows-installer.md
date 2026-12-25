# Windows 安装包缓存

**模块路径**：`crates/clv-core/src/installer_cache.rs`（27.2KB）+ `crates/clv-platform/src/windows_installer.rs`（31.6KB）
**生成日期**：2026-12-06

---

## 这个模块在做什么

`C:\Windows\Installer` 是 Windows 保存每个装过的 `.msi`/`.msp` 的地方，用于日后的修复、修改和卸载。Windows 很少主动删除它们，所以这个目录会无限增长，常常占到几个 GB。但这个目录也是全系统最危险的可删区域之一：删掉一个仍被引用的包，用户之后就无法修复或卸载对应软件，而且没有明显报错，直到某天卸载失败。

这个模块的职责就是在这两者之间画一条**可证明的界线**：只提供\"Windows 自己的记录能证明已经没用了\"的包，其余全部保留。它由两半组成——`clv-core` 里的纯判定逻辑，和 `clv-platform` 里的 MSI API 普查与逐项复核。

## 核心功能点

1. **双清单交叉验证**：`InstallerCacheCensus` 同时包含 MSI API 枚举的产品/补丁/文件，和注册表声称被缓存的路径（`registry_claimed_paths`）。前者用于\"可删证明\"，后者只用于\"保留\"——注册表说是缓存包但 MSI 没列出的，一律保留（`installer_cache.rs:110-125`）。

2. **两种可删原因**：`FileVerdict` 有 `Orphaned`（没有任何已安装产品/补丁引用，且包自身的 ProductCode 也未安装）与 `Superseded`（Windows 记录它被更新的补丁取代、不可卸载、没有产品仍应用它、也没有可回滚的补丁）（`installer_cache.rs:158-162`、`208-221`）。

3. **fail-closed 的前置闸**：未提权、普查不完整、安装程序忙（有安装进行中或待重启）三种情况直接整源跳过，并在摘要里记录原因（`installer_cache.rs:185-201`）。跳过不是静默的——UI 会显示\"未提供清理，因为……\"。

4. **最小尺寸与近期写入**：`INSTALLER_CACHE_MIN_BYTES = 1MB` 过滤小文件，`INSTALLER_CACHE_RECENT_SECS = 3600` 让一小时内写过的包不参与判定，避免与正在进行的安装竞争（`installer_cache.rs:51-55`）。

5. **摘要记录\"故意没删多少\"**：`InstallerCacheSummary` 里的 `left_alone_files` / `left_alone_bytes` 是信任信号——它告诉用户这个源保守到了什么程度，而不是只报\"能删多少\"（`installer_cache.rs:141-149`）。

6. **删除前逐项复核**：`still_removable` 在真正移动文件前再次检查提权、普查完整性、安装状态，并重跑该文件的判定（`installer_cache.rs:232`）。扫描可能发生在几小时前，期间新装的软件可能已经引用了这个包。

7. **只处理根级包**：`is_root_package` 排除子目录里的文件，只对 `C:\Windows\Installer` 根下的 `.msi`/`.msp` 做判定，避免误伤结构化缓存（`installer_cache.rs:409`）。

8. **平台侧用 MSI API 而非猜**：`MsiEnumProductsExW`、`MsiGetProductInfoExW`、`MsiEnumPatchesExW`、`MsiGetPatchInfoExW`，以及读取 MSI 的 Property 表拿 ProductCode（`windows_installer.rs`）。这一层不决定\"删不删\"，只负责\"如实报告 Windows 记录了什么\"。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `InstallerCacheCensus` | `crates/clv-core/src/installer_cache.rs:110` | 一次普查的完整快照：产品、补丁、文件、注册表声称、完整性/提权/忙标志 |
| `InstallerCacheFile` | `crates/clv-core/src/installer_cache.rs:95` | 单个缓存包的路径、大小、修改时间、自身 ProductCode |
| `InstallerPatchState` | `crates/clv-core/src/installer_cache.rs:60` | Applied / Superseded / Obsoleted / Registered / Unknown |
| `InstallerCacheSkipReason` | `crates/clv-core/src/installer_cache.rs:131` | 跳过原因，UI 可解释 |
| `InstallerCacheSummary` | `crates/clv-core/src/installer_cache.rs:142` | 摘要：留下多少、孤儿多少、取代多少 |
| `classify` | `crates/clv-core/src/installer_cache.rs:166` | 纯判定入口 |
| `still_removable` | `crates/clv-core/src/installer_cache.rs:232` | 删除前复核 |
| `VerdictContext` | `crates/clv-core/src/installer_cache.rs:286` | 判定上下文，缓存产品/补丁索引 |
| `collect_installer_cache_census` | `crates/clv-platform/src/windows_installer.rs` | MSI API 普查 |
| `verify_installer_item` | `crates/clv-platform/src/windows_installer.rs` | 单条复核，供执行器注入 |

`InstallerPatchState` 的五个值不是摆设：`Applied`（仍被产品应用）、`Superseded`（被更新补丁取代）、`Obsoleted`（已废弃）、`Registered`（已注册但未应用）、`Unknown`（读不到）。判定逻辑对 `Unknown` 一律按\"保留\"处理，这是典型的 fail-closed。

## 内部数据流

```mermaid
flowchart TD
    A["扫描开始"] --> B{"include_installer_cache?"}
    B -->|"否"| C["skipped = Disabled"]
    B -->|"是"| D["collect_installer_cache_census<br/>MSI API + 注册表 + 文件枚举"]
    D --> E{"提权?"}
    E -->|"否"| F["skipped = NotElevated<br/>只报总量"]
    E -->|"是"| G{"普查完整?"}
    G -->|"否"| H["skipped = CensusIncomplete"]
    G -->|"是"| I{"安装进行中 / 待重启?"}
    I -->|"是"| J["skipped = InstallerBusy"]
    I -->|"否"| K["classify: 逐文件 verdict"]
    K --> L{"VerdictContext::verdict"}
    L -->|"无引用且自身未安装"| M["Orphaned → ScanItem"]
    L -->|"被取代且不可回滚"| N["Superseded → ScanItem"]
    L -->|"其他"| O["Keep → left_alone"]
    M --> P["InstallerCacheReport"]
    N --> P
    O --> P
    P --> Q["清理前 still_removable 复核"]
    Q -->|"拒绝"| R["protected"]
    Q -->|"通过"| S["移入回收区"]
```

**关键步骤说明**：

1. 普查在扫描线程里完成，因为它需要枚举 MSI 与注册表，成本较高但只做一次。
2. 未提权时仍然统计目录总量，这样 UI 能显示\"这里有 4.2GB，但需要管理员权限才能判定\"，而不是完全不提。
3. `VerdictContext` 预建产品 ID、补丁 ID、补丁状态的索引，避免每个文件都线性扫描全部产品。
4. 判定为 `Keep` 的文件会计入 `left_alone_files`/`left_alone_bytes`，这是\"保守度\"的度量。
5. 清理阶段，执行器通过 `with_installer_verifier` 注入 `verify_installer_item`，对每条安装包项再跑一次 `still_removable`。

## 关键接口与扩展点

- **新增可删原因**：改 `FileVerdict` 与 `VerdictContext::verdict`，并在 `classify` 里加计数。新增原因必须能回答\"Windows 的哪条记录证明它没用了\"。
- **新增补丁状态**：改 `InstallerPatchState` 与平台侧的映射；未知状态必须落到 `Unknown` 并保留。
- **新增平台普查字段**：扩展 `InstallerCacheCensus`，同时更新\"完整性\"判定。
- **调整保守度**：`INSTALLER_CACHE_MIN_BYTES`、`INSTALLER_CACHE_RECENT_SECS` 是常量；放宽任一都会增加误删风险，需要重新评估。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 平台适配层 | 依赖 | `collect_installer_cache_census`、`verify_installer_item` | MSI 普查与复核 |
| 扫描引擎 | 被调用 | `classify(census, now, cancel)` | 产出 `InstallerCacheReport` |
| 清理执行器 | 被依赖 | `still_removable`（经 `InstallerVerifier`） | fail-closed 二次校验 |
| 领域模型 | 依赖 | `ScanItem`、`RiskLevel`、`CleanupCategory::InstallerCache` | 输出结构 |
| 应用外壳 | 被依赖 | 扫描开关、提权重启 | `include_installer_cache`、`--scan` |
| 视图 | 被依赖 | `InstallerCacheSummary` | 显示\"保留了多少 / 跳过了原因\" |

## 跨模块协作场景

**在\"扫描\"中**：`services/scan.rs` 在开启开关时先收集普查，再注入 `Scanner`；扫描引擎调用 `classify`，把结果放进 `ScanReport.installer_cache` 与 `items`。

**在\"提权重启\"中**：用户看到\"需要管理员权限\"后点击重启，应用通过 `relaunch_elevated` 以 `--scan` 重新启动，第二次扫描才拿到完整普查。

**在\"清理\"中**：执行器对 `CleanupCategory::InstallerCache` 的条目调用注入的验证器；验证器内部重新问 MSI\"这个包现在还有引用吗\"，拒绝则归入 `protected`。

## 性能考量

- **普查只做一次**：MSI 枚举在产品/补丁数量多时可能耗时数百毫秒到数秒，因此只在扫描开始做一次，清理阶段只做单条复核。
- **索引化判定**：`VerdictContext` 用 `HashSet`/`HashMap` 索引产品与补丁，单文件判定接近 O(1)。
- **近期写入快速排除**：一小时内写过的包直接 Keep，不进入昂贵的引用分析。
- **取消检查**：逐文件循环每个条目检查取消令牌，长目录也能及时停止。

## 实现亮点

最值得学习的是**\"证据方向的不对称\"**。两份清单看起来应该对称使用，但作者明确规定：MSI 清单负责\"可删证明\"，注册表清单只负责\"保留\"。原因是 MSI API 能准确回答\"有没有产品引用\"，而注册表只是\"Windows 曾经缓存过\"的弱证据——用它来证明可删会引入误删，用它来否决可删则是安全的。这种\"弱证据只能用来保守、不能用来激进\"的原则，是整个模块安全性的基石。

第二个亮点是**把\"保守度\"做成可见指标**。`left_alone_files`/`left_alone_bytes` 让用户看到\"这个工具明明发现了 4GB，却只提供了 300MB\"，而不是怀疑它没扫到。这种诚实比多清理几个 GB 更能建立信任。

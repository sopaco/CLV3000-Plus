# 应用卸载域

**模块路径**：`crates/clv-core/src/apps.rs`（约 81KB）
**生成日期**：2026-12-06

---

## 这个模块在做什么

这个模块把\"清理\"从\"一堆路径\"重新组织成\"一个应用 + 它的所有残留\"。它的核心问题是：用户想卸载的不是 `~/Library/Application Support/com.foo.bar` 这个路径，而是\"Foo 这个应用以及它留在机器上的所有东西\"。所以它先枚举安装了什么，再为每个应用找出关联的残留，最后把\"本体 + 残留 + 失效链接\"打包成一个可勾选的组。

它同时覆盖两种平台语义：macOS 上是 `.app` bundle 加 `~/Library` 的固定槽位；Windows 上是注册表卸载项加 AppData/ProgramData 目录。两者共享同一套 `AppEntry` / `MatchQuality` / `ScanItem` 结构，因此清理执行器不需要知道条目来自哪个平台。

## 核心功能点

1. **枚举来源分四类**：`AppSource` 有 `Applications`（系统应用目录）、`UserApplications`（用户应用目录）、`StrayBundle`（散落在其他位置的 `.app`）、`Registry`（Windows 注册表卸载项），另有 `Orphan`（没有本体的残留组）（`apps.rs:29-43`）。

2. **匹配质量分三档**：`MatchQuality` 有 `BundleId`、`Name`、`Fuzzy`，`Ord` 顺序表达可信度（`apps.rs:45-54`）。这个枚举是\"是否预勾\"的唯一依据。

3. **只有精确匹配且 Safe 才预勾**：`RelatedItem::is_default_selected` 是 `quality != Fuzzy && risk == Safe`（`apps.rs:61-67`）。模糊匹配永远不预勾，哪怕它看起来很确定——因为误删一个同名但无关的目录，代价远高于少清理一个。

4. **Windows 残留三路匹配**：注册表候选按显示名、安装目录、发布者匹配；快捷方式按 `.lnk` 文件名反推应用；AppData/ProgramData 目录按应用名 token 匹配（`apps.rs:703-866`）。三者最终都折叠成 `MatchQuality`。

5. **macOS 按 Library 槽位匹配**：`LIBRARY_SLOTS` 描述每个槽位的匹配策略（是否用 bundle id、是否用名字、是否只在应用存在时才算残留）（`apps.rs:867-938`）。例如 `Application Support` 可以按 bundle id 或名字，而 `Caches` 通常只按 bundle id。

6. **孤儿残留需要多重佐证**：`build_orphan_entries` 要求条目 ≥10MiB、≥90 天未修改、目录名是合法反向域名、且位于\"GUI 应用专属\"槽位（`apps.rs:1055-1138`）。这四个条件同时满足才会作为孤儿应用组出现。

7. **失效 CLI 链接单列**：`scan_broken_symlinks` 扫描 bin 目录，找出指向不存在目标的符号链接，作为独立的 `ScanItem` 呈现（`apps.rs:1254`）。

8. **报告区分\"已安装\"与\"仅残留\"**：`AppScanReport::normalize_install_state` 在本体消失后把条目降级为残留组，避免卸载后仍显示\"已安装\"（`apps.rs:137`）。

9. **扫描本身可取消**：`scan_apps` 接收 `&AtomicBool`，在每个根、每个 bundle、每个候选处检查（`apps.rs:305`）。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `AppSource` | `crates/clv-core/src/apps.rs:29` | 应用被发现的位置 |
| `MatchQuality` | `crates/clv-core/src/apps.rs:45` | 残留匹配可信度，决定预勾 |
| `RelatedItem` | `crates/clv-core/src/apps.rs:56` | 关联残留项 + 匹配质量 |
| `AppEntry` | `crates/clv-core/src/apps.rs:71` | 一个应用：本体信息 + 关联项 + 风险 + 安装态 |
| `AppScanReport` | `crates/clv-core/src/apps.rs:128` | 应用扫描完整产物 |
| `AppScanOptions` | `crates/clv-core/src/apps.rs:194` | 注入应用根、bin 目录、扫描参数 |
| `WindowsScanInputs` | `crates/clv-core/src/apps.rs:279` | 注册表应用/残留/快捷方式/残留根 |
| `scan_apps` | `crates/clv-core/src/apps.rs:305` | 主入口 |
| `build_app_entry` | `crates/clv-core/src/apps.rs:616` | 从 bundle 构造应用条目 |
| `match_windows_residue` | `crates/clv-core/src/apps.rs:703` | Windows 残留匹配 |
| `LIBRARY_SLOTS` | `crates/clv-core/src/apps.rs:875` | macOS Library 槽位表 |
| `match_library_residue` | `crates/clv-core/src/apps.rs:956` | macOS 残留匹配 |
| `build_orphan_entries` | `crates/clv-core/src/apps.rs:1062` | 孤儿应用组构造 |
| `bundle_risk` | `crates/clv-core/src/apps.rs:652` | Apple 系统 bundle → Protected |

`AppScanOptions` 的存在是这个模块能跨平台测试的关键。它把\"标准应用目录在哪、bin 目录在哪、Library 槽位怎么映射\"全部变成注入参数，所以测试可以在临时目录里伪造一整套 `Applications` + `Library` 结构，在 Linux CI 上验证 macOS 语义。

## 内部数据流

```mermaid
flowchart TD
    A["scan_apps(options, cancel)"] --> B["标准根 + 用户根枚举 .app"]
    B --> C["scan_stray_bundles<br/>深度 3 / 8 万条目上限"]
    C --> D["build_app_entry<br/>bundle id / 版本 / 运行态 / 风险"]
    D --> E["Windows: 注册表应用 → build_registry_app_entry"]
    E --> F["match_windows_residue<br/>显示名 / 安装目录 / 发布者"]
    D --> G["match_library_residue<br/>LIBRARY_SLOTS"]
    F --> H["孤儿候选收集"]
    G --> H
    H --> I["build_orphan_entries<br/>≥10MiB + ≥90 天 + 反向域名 + GUI 槽位"]
    I --> J["scan_broken_symlinks"]
    J --> K["AppScanReport"]
    K --> L["每个 RelatedItem 决定 is_default_selected"]
```

**关键步骤说明**：

1. 应用枚举按\"标准根 → 用户根 → 游离 bundle\"的顺序，游离扫描有深度与条目上限，避免把整个 home 当成应用目录遍历。
2. `build_app_entry` 读取 `Info.plist`（macOS）或注册表字段（Windows），同时用 `running_executable_paths()` 判断应用是否正在运行——运行中的应用应提示用户先退出。
3. `bundle_risk` 把 Apple 自带应用、系统路径下的 bundle 标为 Protected，防止用户卸载系统组件。
4. 残留匹配是\"应用 × 候选\"的双向过程：macOS 侧遍历槽位，Windows 侧遍历注册表与目录候选。
5. 孤儿组只在\"没有对应本体\"时生成，且必须通过四重佐证，避免把正常应用的共享数据误判为孤儿。
6. 报告产出后，UI 用 `is_default_selected` 决定哪些残留预勾；本体通常单独由\"卸载\"动作处理。

## 关键接口与扩展点

- **新增应用根**：改 `default_app_roots`（`apps.rs:442`）或通过 `AppScanOptions` 注入。
- **新增 Library 槽位**：在 `LIBRARY_SLOTS` 加一行，声明匹配策略与是否需要本体存在。
- **新增 Windows 残留来源**：扩展 `WindowsScanInputs` 字段，并在 `clv-platform::windows_apps` 里采集。
- **调整孤儿门槛**：`ORPHAN_MIN_BYTES`、`ORPHAN_STALE_DAYS` 是常量，改动需同步文档与测试。
- **新增匹配质量档位**：改 `MatchQuality` 会波及 `is_default_selected` 与 UI 徽章，需谨慎。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 领域模型 | 依赖 | `ScanItem`、`RiskLevel`、`CleanupCategory` | 残留项复用统一结构 |
| 平台适配层 | 被依赖 | `running_executable_paths`、`collect_windows_scan_inputs`、`run_uninstaller` | 运行态、注册表输入、官方卸载 |
| 清理执行器 | 下游 | `ScanItem` | 本体与残留走同一回收管线 |
| 应用外壳 | 被调用 | `start_app_scan`、`run_app_uninstaller`、`uninstall_and_clean_app` | 线程桥接与卸载编排 |
| 视图 | 被依赖 | `AppScanReport`、`AppEntry` | 应用页展示 |
| 规则表与设置 | 依赖 | `resolve_global_path`、markers | 残留根与项目标记 |

## 跨模块协作场景

**在\"应用扫描\"中**：`AppStore::start_app_scan` 起线程，调用 `scan_apps`，把进度与最终报告回传；UI 侧 `AppsView` 展示应用列表与详情。

**在\"一键卸载\"中**：`run_app_uninstaller` 先调用 `clv_platform::run_uninstaller` 执行官方卸载串，成功后重新扫描对齐安装态，再把勾选的残留交给 `uninstall_and_clean_app` → `CleanupExecutor`。这三步的顺序很重要：先卸载再清理，避免卸载器失败时残留已被删掉。

**在\"孤儿检测\"中**：`build_orphan_entries` 与 `orphans.rs` 的孤儿残留检测有重叠但语义不同——前者是\"应用维度的孤儿组\"（用于应用页），后者是\"路径维度的孤儿目录\"（用于清理页）。两者都要求 90 天，但证据链独立，避免一个模块的误报影响另一个。

## 性能考量

- **游离扫描有硬上限**：深度 3、8 万条目，超过就停止，避免在巨大的 home 上失控。
- **运行态只取一次**：`running_executable_paths()` 在扫描开始时调用一次，而不是每个 bundle 调一次。
- **残留匹配用索引**：`best_windows_app` 与 `best_match_for` 先在应用列表里找最佳匹配，再决定质量，避免 O(应用 × 候选 × 槽位) 的朴素组合。
- **孤儿候选先过滤再构造**：大小与年龄检查在构造 `AppEntry` 之前完成，避免为不可能入选的目录读取元数据。

## 实现亮点

最值得学习的是**\"匹配质量显式化\"**。很多卸载工具用一个布尔值\"是否关联\"，然后靠 UI 文案提醒用户小心；这里把\"为什么认为是关联\"编码成 `MatchQuality`，并让预勾逻辑直接消费它。这带来两个好处：UI 可以按质量分级展示（BundleId 显示为\"精确匹配\"，Fuzzy 显示为\"可能相关\"），执行器也可以在未来按质量做不同的确认策略。

第二个亮点是**孤儿检测的\"四重佐证\"**。孤儿残留是最容易误报的类别——一个正常应用的共享数据目录可能恰好没有对应的 `.app`（比如命令行工具）。这里要求大小、年龄、命名合法性、槽位语义四条同时成立，把误报压到很低。代价是漏报，但在\"删错\"与\"少删\"之间，这个项目始终选择后者。

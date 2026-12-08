# 系统级发现

**模块路径**：`crates/clv-core/src/system_caches.rs`、`orphans.rs`、`orphans_windows.rs`、`temp_hotspots.rs`、`volume_advisor.rs`、`large_files.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这六个文件是扫描引擎伸向操作系统的六根\"探针\"。它们各自回答一个具体问题：用户缓存根下每个应用留下了多少缓存？浏览器缓存该不该清理？哪些应用的残留已经没有主人？临时目录里是谁在占空间？系统级的大块头（休眠文件、页面文件、WinSxS）占了多少？用户主目录里有哪些孤立的大文件？

它们不共享代码，但共享三个设计约束：**输出统一为 `Vec<ScanItem>`**、**每条都有可解释的分类**、**最坏情况有硬上限**。这让扫描引擎可以用一个统一的 `add_discovered_items` 合并它们，而不需要为每个源写适配代码。

## 核心功能点

### 逐应用与浏览器缓存（`system_caches.rs`）

1. **一级子目录即一个缓存条目**：用户缓存根下的一级子目录（排除 Apple 自有名称与规则表已占用的名称）各算一条，对应\"每个应用一份缓存\"（`system_caches.rs:333-370`）。缓存根本身是平台化的：macOS 固定 `~/Library/Caches`，Linux 优先 `$XDG_CACHE_HOME`、否则 `~/.cache`（`system_caches.rs:374-397`），并且只有锚定在**当前**根上的规则才能\"认领\"一级名字，否则自定义 XDG 根会静默丢条目。
2. **浏览器只认白名单**：`CHROMIUM_CACHE_NAMES` 与 `FIREFOX_CACHE_NAMES` 是允许清理的缓存目录名；`Cookies`、`Local Storage`、`Extensions`、`places.sqlite` 永远不列（`system_caches.rs:44-61`）。Linux 上浏览器缓存根也在 XDG 缓存根下（`google-chrome`、`chromium`、`microsoft-edge`、`BraveSoftware/Brave-Browser`、`mozilla/firefox`），这些名字会先从\"整目录应用缓存\"里排除，避免同一路径出现两次。
3. **昂贵缓存单独提级**：IDE 索引、语言服务器、Playwright 浏览器等重建代价高的缓存放入 `EXPENSIVE_CACHE_NAMES`，风险为 Caution、类别为 `ExpensiveCache`，而不是混在 Safe 缓存里（`system_caches.rs:63-79`）。
4. **最近写入降级**：7 天内被写过的缓存不按\"可直接清理\"处理，避免删掉正在使用的缓存（`system_caches.rs:81`、`323-331`）。
5. **预算硬上限**：20 秒、500 条目、变化探测深度 3/2000 条目（`system_caches.rs:82-87`）。

### 孤儿残留（`orphans.rs` / `orphans_windows.rs`）

6. **macOS：owners wide in, evidence strict out**：先枚举所有可能的\"主人\"（应用 bundle、输入法、偏好面板、launchd 标签），再判断候选有没有主人；候选必须大小 ≥1MiB、≥90 天未改、目录名是合法反向域名、且位于 GUI 应用专属槽位（`orphans.rs:53-124`、`143`）。
7. **回收站里的应用不算主人**：\"把应用拖进废纸篓再扫孤儿\"是最常见用法，所以 `is_in_trash` 显式排除（`orphans.rs:359`）。
8. **Windows：注册表卸载键 + 目录 token**：从卸载键、AppData/ProgramData 目录提取所有者 token；没有对应卸载键、且 token 匹配\"已死厂商\"的目录才作为候选；HKLM 下的残留标记为 Protected（`orphans_windows.rs:56-305`）。

### 临时目录热点（`temp_hotspots.rs`）

9. **不把整个 Temp 算一条**：`discover_temp_hotspots` 把临时目录拆成逐子项，用户能看到\"哪个子目录占了 8GB\"，而不是一个笼统的\"Temp 12GB\"（`temp_hotspots.rs:46`）。临时目录由 `paths::env_temp_dir` 解析：Windows 走 `TEMP`/`TMP`，其他平台走 `TMPDIR` 并回退 `/tmp`（`paths.rs:130-148`）。
10. **归档测试残留识别**：`is_archive_test_residue` 识别解压测试留下的目录命名模式（`temp_hotspots.rs:35`）。

### 卷诊断（`volume_advisor.rs`）

11. **只诊断不删除**：`hiberfil.sys`、`pagefile.sys`、`WinSxS` 被标记为 `CleanupCategory::SystemAdvisor` + `RiskLevel::Protected`（`volume_advisor.rs:33-51`、`66-103`）。它们需要 `powercfg`/DISM 这类系统工具处理，文件删除既不安全也无效。这三项是 Windows 专属的；\"散落大文件\"那一段是三平台通用的。
12. **顺带发现散落大文件**：在 home 下有界遍历（2 万条目），把不在任何项目内的大文件作为诊断项（`volume_advisor.rs:106-130`）。

### 大文件（`large_files.rs`）

13. **阈值与数量上限**：默认 100MiB、最多 80 个、深度 6（`large_files.rs:8-13`）。
14. **排序截断**：`finalize_large_files` 按大小降序后截断到上限，保证结果里是最值得看的那些（`large_files.rs:67`）。
15. **可配置**：`LargeFileConfig` 让设置页的阈值与数量生效；`consider_large_file_with` 是扫描引擎调用的入口（`large_files.rs:19-119`）。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `discover_system_caches` | `crates/clv-core/src/system_caches.rs:97` | 逐应用缓存 + 浏览器白名单 + 昂贵缓存 |
| `claimed_cache_children` | `crates/clv-core/src/system_caches.rs:333` | 排除规则表已占用的缓存名 |
| `discover_orphan_residue` | `crates/clv-core/src/orphans.rs:143` | macOS 孤儿残留 |
| `collect_owners` | `crates/clv-core/src/orphans.rs:267` | 枚举应用与 bundle 主人 |
| `discover_windows_orphan_residue` | `crates/clv-core/src/orphans_windows.rs:100` | Windows 孤儿残留 |
| `owner_tokens` / `dead_vendor_tokens` | `crates/clv-core/src/orphans_windows.rs:206`、`240` | 所有者与死厂商 token |
| `discover_temp_hotspots` | `crates/clv-core/src/temp_hotspots.rs:46` | Temp 逐子项热点 |
| `is_temp_root_rule_path` | `crates/clv-core/src/temp_hotspots.rs:107` | 判断规则路径是否是 Temp 根 |
| `discover_volume_advisories` | `crates/clv-core/src/volume_advisor.rs:56` | 卷诊断项 |
| `advisory` | `crates/clv-core/src/volume_advisor.rs:33` | 构造 Protected 诊断项 |
| `LargeFileConfig` / `LargeFileEntry` | `crates/clv-core/src/large_files.rs:19`、`36` | 大文件配置与条目 |
| `finalize_large_files` | `crates/clv-core/src/large_files.rs:67` | 排序与截断 |
| `consider_large_file_with` | `crates/clv-core/src/large_files.rs:86` | 扫描期收集入口 |

这六个源的\"形状\"不同：系统缓存与孤儿是独立遍历，Temp 热点是规则的特例，卷诊断与大量文件是扫描过程中的旁路收集。它们的共同点是都返回 `ScanItem`，并且都在构造时就把风险、类别、描述定好，扫描引擎只负责去重与合并。

## 内部数据流

```mermaid
flowchart TD
    A["扫描引擎"] --> B["discover_system_caches<br/>用户缓存根"]
    A --> C{"平台?"}
    C -->|"macOS"| D["discover_orphan_residue<br/>应用主人 + GUI 槽位"]
    C -->|"Windows"| E["discover_windows_orphan_residue<br/>卸载键 + token"]
    A --> F["global_cache_rules 遇到 TEMP 根"]
    F --> G["discover_temp_hotspots<br/>逐子项"]
    A --> H["discover_volume_advisories<br/>hiberfil/pagefile/WinSxS"]
    A --> I["scan_tree 遇到大文件"]
    I --> J["consider_large_file_with<br/>阈值 + 数量上限"]
    B --> K["add_discovered_items<br/>保护路径 + 去重"]
    D --> K
    E --> K
    G --> K
    H --> K
    J --> L["finalize_large_files<br/>排序截断"]
    L --> K
    K --> M["ScanReport.items"]
```

**关键步骤说明**：

1. 系统缓存先于用户根执行，因此规则表已认领的缓存名会被 `claimed_cache_children` 排除，避免同一路径出现两次。
2. 孤儿源在系统缓存之后、安装包之前执行；它们都使用 `MIN_SCAN_ITEM_BYTES` 作为最小尺寸，避免噪音。
3. Temp 热点不是独立阶段，而是全局规则的一个分支：规则路径是 Temp 根时，不生成整体条目，改调 `discover_temp_hotspots`。
4. 卷诊断项故意绕过保护路径检查（`SystemAdvisor` 例外），因为它们指向的正是 OS 路径；但它们在执行期是永久拒绝的。
5. 大文件在遍历时旁路收集，最后统一 `finalize_large_files`，避免边扫边排序。

## 关键接口与扩展点

- **新增全局缓存规则**：优先改 `global_rules.rs`，不要新增发现源；只有\"一个条目对多个子项\"或\"只清理某几个子目录\"这类规则表表达不了的需求才需要新模块。
- **新增浏览器**：在 `CHROMIUM_CACHE_NAMES` / `FIREFOX_CACHE_NAMES` 加名字，或在 `browser_roots` 加根。
- **新增昂贵缓存**：在 `EXPENSIVE_CACHE_NAMES` 加名字，自动落入 Caution。
- **新增孤儿槽位**：macOS 改 `ORPHAN_SLOTS`；Windows 改 token 提取与 `SHARED_NAMES` 排除表。
- **新增大文件策略**：改 `LargeFileConfig` 默认值或在设置页暴露。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 扫描引擎 | 被调用 | 返回 `Vec<ScanItem>`，经 `add_discovered_items` 合并 | 统一入口 |
| 领域模型 | 依赖 | `ScanItem`、`RiskLevel`、`CleanupCategory` | 输出结构 |
| 规则表与设置 | 依赖 | `claimed_cache_children`、`resolve_global_path`、`LargeFileConfig` | 去重与配置 |
| 平台适配层 | 依赖 | `WindowsScanInputs`（注册表应用/残留根） | Windows 孤儿输入 |
| 清理执行器 | 下游 | `ScanItem` | `SystemAdvisor` 被永久拒绝 |
| 应用外壳 | 被依赖 | 报告中的 `large_files`、诊断项 | 大文件页与仪表盘 |

## 跨模块协作场景

**在\"一次扫描\"中**：这六个源按固定顺序被调用，结果统一进 `ScanReport.items`；`large_files` 另有一份 `report.large_files`，供大文件页单独展示。

**在\"清理\"中**：`SystemAdvisor` 与 `Protected` 项在执行器里被拒绝；孤儿与系统缓存走普通回收管线；Temp 热点如果是一个目录，会走 `sweep_dir` 降级。

**在\"设置\"中**：用户调整大文件阈值后，下一次扫描生效；系统缓存的 7 天降级与 20 秒预算不可配置，因为它们是安全与性能底线。

## 性能考量

- **每个源都有独立预算**：系统缓存与孤儿各 20 秒，Temp 500 子项，卷诊断 2 万条目，大文件 80 个/深度 6。这些预算互不叠加，避免一个慢源拖垮整次扫描。
- **共享有界遍历工具**：`latest_change_bounded`、`dir_size`、`is_symlink_or_unreadable` 都来自扫描引擎，保证\"探测变化\"的成本可控。
- **先过滤后构造**：大小、年龄、命名检查都在构造 `ScanItem` 之前完成，减少无效分配。

## 实现亮点

最值得学习的是**\"诊断与清理分离\"**。卷诊断项明明占了几个 GB，却标成 Protected 且不可删除——因为删休眠文件应该用 `powercfg /h off`，删 WinSxS 组件应该用 DISM。把它们呈现为\"可清理项\"会误导用户，呈现为\"诊断项\"则既解释了空间去向，又不给出错误操作。这种\"只解释不行动\"的类别，是清理工具成熟度的标志。

第二个亮点是**孤儿检测的双平台不对称**。macOS 靠 bundle id 与 GUI 槽位，Windows 靠注册表卸载键与厂商 token；两者都不追求覆盖率，而是追求\"每条命中都能说清为什么没有主人\"。这种\"按平台证据能力设计规则\"的做法，比强行统一成一个抽象更可靠。

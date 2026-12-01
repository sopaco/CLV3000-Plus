# Windows Installer 缓存领域

**模块路径**：`crates/clv-core/src/installer_cache.rs`
**生成日期**：2026-12-01

---

## 这个模块在做什么

`C:\Windows\Installer` 是 Windows 上最神秘、也最容易被"优化工具"搞坏的一个目录。里面堆着大量 `.msi` / `.msp` 文件，每个都可能被某个已安装程序的"修复"或"卸载"流程依赖。删错了，用户会遇到"无法卸载""无法修复""安装新版本时报错 1612"。

这个模块的工作是：**在下结论之前，先把 Windows 自己的账本读一遍**——哪些 MSI 产品还装在本机、哪些补丁还注册着、哪些文件被注册表声明为"我在用"。只有当一件缓存包在所有账本里都找不到引用时，才把它标为可清理。

它不自己读 MSI API，而是消费平台层采集好的 `InstallerCacheCensus`。这个分工让整个判定链可以在 macOS/Linux 上跑单测。

---

## 概述

模块的核心是一个三段式判定：**先确认普查可信，再判断单个文件，最后在删除前再问一次。**

这三段对应三个函数：`classify`（166）、`VerdictContext::verdict`（332）、`still_removable`（232）。它们共享同一个前提：**Windows Installer 的状态可能在扫描之后变化**——用户可能在扫描和清理之间装了一个程序，把某个"孤儿包"变回"在用包"。所以"删除前再问一次"不是冗余，而是必需的。

---

## 核心功能点

1. **可信度前置门控**：`classify`（166）在判定任何文件之前检查三件事——是否提权（`elevated`）、普查是否完整（`complete`）、Installer 是否正忙（`installer_busy`）。任一不满足就**一件都不提供**，只报告目录总量。
2. **两级判定：Orphaned / Superseded**：`.msi` 走 `msi_verdict`（354），`.msp` 走 `msp_verdict`（368）。前者判"产品已不存在"，后者判"补丁已被更新版本取代"。
3. **注册表声明优先**：`claimed_paths` 同时收集产品的 `local_package`、补丁的 `local_package` 与平台层单独提供的 `registry_claimed_paths`。任何被声明的路径直接 `Keep`。
4. **身份不可读就保留**：读不到 `declared_product` 或 `declared_patch` 的包一律 `Keep`。这是整个模块最核心的保守规则。
5. **体积与时间下限**：`INSTALLER_CACHE_MIN_BYTES = 1 MiB`（51）、`INSTALLER_CACHE_RECENT_SECS = 3600`（55）。太小的文件不值得冒破坏修复链的风险；1 小时内写过的文件可能属于正在进行的安装。
6. **删除前复核**：`still_removable`（232）重新检查提权、完整性、Installer 忙状态，并重新判定该文件的 verdict。
7. **摘要而非列表**：`InstallerCacheSummary`（142）记录"保留了多少、孤儿多少、被取代多少、跳过的原因"，让 UI 即使在没有可清理项时也能解释"为什么没有"。
8. **根目录限定**：`is_root_package`（409）只接受缓存根**第一层**的 `.msi`/`.msp`，不进入 `{GUID}` 子目录——那些是活跃安装的工作区。

---

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---------|---------|---------|
| `InstallerCacheCensus` | `crates/clv-core/src/installer_cache.rs:110` | 平台层采集的全部事实（根、产品、补丁、文件、声明路径、完整标志） |
| `InstallerCacheFile` | `crates/clv-core/src/installer_cache.rs:95` | 一个缓存包：路径、大小、时间、声明的产品/补丁身份 |
| `InstallerCacheSummary` | `crates/clv-core/src/installer_cache.rs:142` | 保留/孤儿/被取代/跳过原因的统计 |
| `InstallerCacheSkipReason` | `crates/clv-core/src/installer_cache.rs:131` | 四种跳过原因：未提权、普查不完整、Installer 忙、根不可用 |
| `FileVerdict` | `crates/clv-core/src/installer_cache.rs:158` | 三态：Keep / Orphaned / Superseded |
| `VerdictContext` | `crates/clv-core/src/installer_cache.rs:286` | 预先归一化的判定上下文（installed 集合、claimed 路径、补丁索引） |
| `classify` | `crates/clv-core/src/installer_cache.rs:166` | 总入口：门控 + 逐文件判定 |
| `still_removable` | `crates/clv-core/src/installer_cache.rs:232` | 删除前复核 |
| `INSTALLER_CACHE_MIN_BYTES` | `crates/clv-core/src/installer_cache.rs:51` | 1 MiB 体积下限 |
| `INSTALLER_CACHE_RECENT_SECS` | `crates/clv-core/src/installer_cache.rs:55` | 3600 秒"刚写过"窗口 |

`VerdictContext` 的存在是一个性能与可读性的折中。朴素写法是每个文件都去 `census.products` 里线性查找产品码、去 `census.patches` 里找补丁记录——文件可能有几千个，查找会变成 O(n×m)。`VerdictContext::new` 一次性把所有产品码、声明路径、补丁索引归一化成 `HashSet` 与 `HashMap`，之后每个文件的判定都是 O(1)。

---

## 内部数据流

```mermaid
flowchart TD
    A["InstallerCacheCensus<br/>来自 clv-platform"] --> B{"cache_root 存在?"}
    B -->|否| C["skip = Unavailable<br/>返回空"]
    B -->|是| D["筛选根目录一级 .msi/.msp<br/>is_root_package"]
    D --> E{"elevated?"}
    E -->|否| F["skip = NotElevated<br/>只报总量"]
    E -->|是| G{"complete?"}
    G -->|否| H["skip = CensusIncomplete<br/>只报总量"]
    G -->|是| I{"installer_busy?"}
    I -->|是| J["skip = InstallerBusy<br/>只报总量"]
    I -->|否| K["VerdictContext::new<br/>归一化产品/补丁/声明路径"]
    K --> L["逐文件 verdict"]
    L --> M{"is_recent 或 &lt; 1 MiB?"}
    M -->|是| N["Keep"]
    M -->|否| O{"扩展名"}
    O -->|msi| P["msi_verdict"]
    O -->|msp| Q["msp_verdict"]
    P --> R{"claimed 路径?"}
    R -->|是| N
    R -->|否| S{"产品已不在 installed?"}
    S -->|是| T["Orphaned → R190"]
    S -->|否| N
    Q --> U{"有 patch 身份?"}
    U -->|否| N
    U -->|是| V{"补丁记录全为 Superseded<br/>且无产品可回滚?"}
    V -->|是| W["Superseded → R191"]
    V -->|否| N
```

**关键步骤说明**：

1. **`is_root_package` 的过滤（178-182 行）**：只取缓存根第一层的文件。`{GUID}` 子目录里的是"当前正在使用的安装包"，即使它们看起来没有被引用，也不在候选范围内。
2. **门控的三连（187-201 行）**：`!elevated` → `!complete` → `installer_busy`，顺序固定。三者都会把 `left_alone_files` / `left_alone_bytes` 填上，这样 UI 能显示"这个目录有 3.2 GB，但我们没有提供任何一项"，而不是让用户以为"这里没东西"。
3. **`msi_verdict` 的两种情况（354-366 行）**：`claimed` → Keep；否则看 `declared_product`——如果它指向一个 Windows 不再安装的产品码，判 `Orphaned`；其余（产品还在、或身份读不到）一律 Keep。注意 `_ => Keep` 这个分支，它同时兜住了"身份为 `None`"与"产品仍在"两种情况。
4. **`msp_verdict` 的补丁链（368-400 行）**：先要求补丁身份可读；再查 Windows 的补丁记录——如果记录里任何一条不是 `Superseded`，说明补丁还活着，Keep；即使全是 `Superseded`，只要所属产品还有一个"可卸载补丁"，也要 Keep（因为回滚可能落在这个文件上）。
5. **`still_removable`（232-260 行）**：`classify` 的镜像，但针对单个 item。它在删除前重新检查三件事，并重新跑一次 `verdict`。

---

## 关键接口与扩展点

**扩展点一：新增一种判定状态。** `FileVerdict` 加变体，`classify` 的 `match` 补分支。但要谨慎——每加一种"可清理"状态，就多一条误删路径。

**扩展点二：新增一个"声明路径"来源。** 平台层在 `collect_installer_cache_census` 里把路径塞进 `registry_claimed_paths`，核心层不需要改。这是 `InstallerCacheCensus` 设计的用意：**把"事实采集"与"规则判定"分开**。

**扩展点三：调整保守程度。** `INSTALLER_CACHE_MIN_BYTES`、`INSTALLER_CACHE_RECENT_SECS` 是两个主要旋钮。当前值（1 MiB / 1 小时）偏保守。

**扩展点四：注入式复核。** `CleanupExecutor::with_installer_verifier` 接收一个闭包，生产环境由 `clv-platform::verify_installer_item` 提供，测试环境可以是"总是拒绝"。核心层因此不需要依赖 `windows-sys`。

---

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---------|------|---------|------|
| 扫描引擎 | 被依赖 | `classify(&census, now, cancel)` | 作为扫描阶段 4 的一个发现源 |
| 清理执行与回收区 | 被依赖 | `still_removable` 经闭包注入 | 删除前复核 |
| 平台抽象层 | 依赖 | `InstallerCacheCensus`（由平台层填充） | 事实来源 |
| 领域模型与路径安全 | 依赖 | `ScanItem`、`RuleDescription` | 产物结构 |
| 视图层与共享 UI | 被依赖 | `InstallerCacheSummary` + `InstallerCacheSkipReason` | 分组统计与"为什么没提供"的提示 |

---

## 跨模块协作场景

**在全量扫描中**：`scan_cancellable` 阶段 4 调用 `installer_cache_report`，后者在 Windows 上转给 `classify`，在其它平台直接返回 `InstallerCacheReport::default()`。`classify` 产出的 `items` 经 `add_discovered_items` 汇入主列表，`summary` 则直接写进 `ScanReport.installer_cache`——这就是为什么用户没勾选任何一项也能在清理页看到"保留 42 个 / 孤儿 3 个"。

**在选择性清理中**：`services::cleanup::spawn_cleanup` 构造 `CleanupExecutor` 时注入 `with_installer_verifier(verify_installer_item)`。执行器在移动每个 Installer 项前调用 `installer_refusal`，后者调到这个闭包。如果扫描是几小时前的，`still_removable` 会重新读一次 MSI 状态，把"扫描时是孤儿、现在被引用"的项拦下来。

**在提权流程中**：`classify` 发现 `!census.elevated` 时返回 `NotElevated` 摘要。UI 据此显示"以管理员身份重启"入口；用户点击后走 `request_elevation` → `relaunch_elevated` → 新进程带 `--scan` 重启。这条链路的起点就是本模块的一个枚举值。

---

## 性能考量

Install 缓存扫描的成本主要来自 MSI API 调用，而不是文件遍历。因此本模块的性能设计集中在**减少 API 调用**：

- **普查一次，判定多次**：`InstallerCacheCensus` 把所有需要的 MSI 查询一次性做完，`classify` 只在内存里做集合查找。
- **`VerdictContext` 预归一化**：产品码、补丁码、路径全部 `to_ascii_uppercase` 或 `normalized_path` 后存进 `HashSet`/`HashMap`，避免逐个文件做字符串比较与路径规范化。
- **`is_root_package` 早过滤**：只对根目录第一层的文件做判定，`{GUID}` 子目录里的几千个文件直接被排除。
- **取消检查**：每个文件判定前检查 `cancel`，让用户可以在"几千个包"的机器上中途取消。

**被刻意放弃的优化**：并行调用 MSI API。Windows Installer 有全局互斥锁，并发查询只会互相阻塞；串行反而更快，也更容易检测 `installer_busy`。

---

## 实现亮点

**亮点一：普查不可信就一件都不提供。** 这是整个项目里最严格的 fail-closed。其他模块在信息不足时会"少报"，而这里在**普查不可信**时连"少报"都不做——因为 MSI 的引用关系是全局的，漏读一条记录就可能导致删掉一个仍被引用的包。

**亮点二：`Superseded` 与 `Orphaned` 分开。** 两者都是"可清理"，但语义完全不同：`Orphaned` 是"产品没了"，`Superseded` 是"补丁被更新版本取代"。分开的原因不只是 UI 文案——`Superseded` 有额外的回滚保护（所属产品若还有可卸载补丁就不删），而 `Orphaned` 没有这条约束。

**亮点三：`still_removable` 是 `classify` 的镜像，而不是它的子集。** 它重新检查了提权、完整性、忙碌状态，而不只是重新跑 verdict。原因很实际：扫描时提权了，清理时可能没有（用户用普通权限重启了应用）。

**亮点四：注释里写明了"不做什么"。** `msp_verdict` 的注释写着 "Obsoleted patches are deliberately never offered (InstallerClean removed them in 3.0.0 as unobserved and untestable)"。这条注释把一次历史决策固化下来，防止后人"顺手加回去"。

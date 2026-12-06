# 扫描引擎领域

**模块路径**：`crates/clv-core/src/scanner.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

扫描引擎是 CLV3000 Plus 的"安检线"——它决定磁盘上哪些东西进入待处理清单、每一件的风险等级是什么、以及这份清单是否完整。它不负责删除，也不负责展示，只负责在有限的时间内、以可控的误报率，把文件系统翻译成一组结构化的 `ScanItem`。

它是整个代码库里最复杂的单文件（约 60.8KB），但复杂度不在算法，而在**约束的叠加**：时间预算、深度上限、错误预算、路径保护、去重、嵌套剪枝、活跃项目降级、尺寸复用、进度节流。每一个约束单独看都简单，叠加起来就要求一条非常清晰的阶段流水线。

## 核心功能点

1. **多阶段扫描流水线**：`scan_cancellable` 依次执行全局缓存规则 → 系统缓存 → 卷诊断 → 孤儿残留 → Windows 安装包 → Agent 会话 → 用户扫描根，最后做去重、剪枝与 Agent 聚合（`scanner.rs:211-501`）。阶段顺序经过设计：先跑的源"抢占"路径，后跑的源通过 `seen_paths` 让位。

2. **预算与取消**：`ScanContext` 持有 `deadline`、`max_depth`、`errors`、`budget_exceeded`。`past_deadline()` 一旦触发就锁存，后续阶段全部短路（`scanner.rs:120-136`）。取消通过 `&AtomicBool` 在每个条目边界检查，已收集结果照常返回。

3. **项目级规则匹配**：`scan_tree` 用 `walkdir` 遍历（`follow_links(false)`、`min_depth(1)`、`max_depth(max_depth)`），对每个条目依次检查 `rule_matches_dir_name`、`rule_matches_parent`、`rule_matches_marker`（`scanner.rs:634-765`）。marker 检查会向上找项目根，确认"这是真的项目"而不是同名目录。

4. **活跃项目降级**：如果项目根最近 3 天被修改过，其下所有 Safe 规则降为 Caution（`scanner.rs:861-867`）。判定本身是有界深扫（3 层、2000 条目），且每个项目根只算一次（`active_projects` 缓存）。

5. **尺寸复用**：`build_reuse_cache` 只在扫描根集合与上次完全一致时构建；`reuse_previous_size` 对 15 分钟内的目录尺寸直接复用，避免重复遍历（`scanner.rs:1042-1078`）。

6. **进度节流**：`ProgressThrottle` 用 300ms 时间门 + 每 32 条目计数门，保证浅目录也能看到进度更新（`scanner.rs:54-75`）。

7. **去重与剪枝**：`seen_paths` 防止同一路径被多个源重复收录；`prune_roots` 在命中目录后阻止继续下钻；`drop_nested_items` 在最后兜底删除被父项覆盖的子项（`scanner.rs:1146-1160`）。

8. **Agent 信号采集**：遍历时顺手记录已知 Agent 根（`maybe_record_agent_root`），并在报告组装后调用 `detect_agent_projects` 与 `tag_agent_items`。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `Scanner` | `crates/clv-core/src/scanner.rs:177` | 不可变配置：`AppSettings` + 注入的 `WindowsScanInputs` |
| `ScanContext` | `crates/clv-core/src/scanner.rs:87` | 跨阶段可变状态：预算、错误、排除、复用、活跃项目缓存 |
| `ProgressThrottle` | `crates/clv-core/src/scanner.rs:54` | 进度节流器，时间门 + 计数门 |
| `ReuseCache` | `crates/clv-core/src/scanner.rs:80` | 上次扫描的目录尺寸快照 |
| `scan_tree` | `crates/clv-core/src/scanner.rs:606` | 用户扫描根的遍历与规则匹配 |
| `try_add_rule_path` | `crates/clv-core/src/scanner.rs:830` | 单条规则的完整判定与入库 |
| `add_discovered_items` | `crates/clv-core/src/scanner.rs:553` | 合并系统级发现源，做保护路径与去重过滤 |
| `drop_nested_items` | `crates/clv-core/src/scanner.rs:1146` | 删除被父项覆盖的嵌套条目 |
| `active_at` / `is_likely_active_project` | `crates/clv-core/src/scanner.rs:1306`、`1318` | 项目活跃度判定 |
| `git_last_activity` | `crates/clv-core/src/scanner.rs:1286` | 读取 Git reflog 的最新活动时间 |

这张表里最值得关注的是 `ScanContext` 与 `Scanner` 的拆分。按直觉，把预算、错误、缓存都塞进 `Scanner` 更省事，但那样 `Scanner` 就变成可变的，公开 API 也就不再是"配置一次、调用多次"的纯函数式接口。作者的注释写得很直白：保持公开 API 不可变，让报告字段在一个地方汇总（`scanner.rs:85-87`）。

## 内部数据流

```mermaid
flowchart TD
    A["AppSettings + WindowsScanInputs"] --> B["Scanner::scan_cancellable"]
    B --> C["构造 ScanContext<br/>deadline / max_depth / reuse / disabled_rules"]
    C --> D["全局缓存规则<br/>global_cache_rules + resolve_global_path"]
    D --> E{"是 TEMP 根?"}
    E -->|"是"| F["discover_temp_hotspots<br/>逐子项热点"]
    E -->|"否"| G["try_add_rule_path"]
    F --> H["系统缓存 / 卷诊断 / 孤儿 / 安装包"]
    G --> H
    H --> I["add_discovered_items<br/>保护路径 + 去重 + 预算检查"]
    I --> J["Agent 会话目标遍历"]
    J --> K["用户扫描根 scan_tree"]
    K --> L["规则匹配 + 活跃项目降级<br/>+ 大文件收集"]
    L --> M["drop_nested_items<br/>父项剪枝"]
    M --> N["ScanReport 组装"]
    N --> O["detect_agent_projects<br/>+ tag_agent_items"]
    O --> P["最终 ScanReport"]
```

**关键步骤说明**：

1. `scan_cancellable` 首先解析语言（用于进度文案）、构造节流器、计算 deadline 与 max_depth，并只在根集合一致时构建复用缓存（`scanner.rs:215-254`）。
2. 全局规则阶段有一个特殊分支：`$TEMP` / `%LOCALAPPDATA%\Temp` 不作为一个整体条目，而是替换为逐子项热点，这样用户能看到"哪个子目录占了 8GB"（`scanner.rs:284-320`）。
3. `add_discovered_items` 是系统级源的统一入口，它允许 `SystemAdvisor` 绕过保护路径检查（因为这些条目故意指向 OS 路径用于诊断），其余条目一律过滤（`scanner.rs:565-587`）。
4. `scan_tree` 内的 `filter_entry` 同时应用排除路径、跳过目录（`.git`/`.svn`/`.hg`/`.terrain`）和已剪枝根，避免无效下钻。
5. 报告组装后，如果开启了 Agent 启发式，会用已知根目录补充 `agent_projects`，并把命中项目下的条目 `stack` 改为 `TechStack::Agent`。

## 关键接口与扩展点

扫描引擎的扩展点主要有四个：

- **新增固定规则**：不需要改 `scanner.rs`，在 `settings/project_rules.rs` 或 `global_rules.rs` 里加 `CleanupRule`，再走三语生成流水线。这是最常用的扩展方式。
- **新增系统级发现源**：实现一个返回 `Vec<ScanItem>` 的函数，然后在 `scan_cancellable` 里调用 `add_discovered_items`。系统缓存、孤儿、安装包都遵循这个模式。
- **新增平台输入**：给 `Scanner` 加一个 builder 方法（如 `with_windows_inputs`），在 `ScanContext` 或字段里保存，由 `clv-platform` 注入。
- **新增 Agent 会话目录**：改 `agent_sessions.rs` 的目标表，不需要动扫描引擎。

公开函数 `rule_matches_dir_name` / `rule_matches_parent` / `rule_matches_marker` 是 `pub` 的，因为 `lib.rs` 的测试需要直接验证规则语义；`agent_path_signals` / `detect_project_stacks` 也被 `agent.rs` 复用。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 规则表与设置 | 依赖 | `project_rules()`、`global_cache_rules()`、`AppSettings` | 规则来源、禁用规则集、排除路径、预算参数 |
| 领域模型 | 输出 | `ScanItem`、`ScanReport`、`ScanProgress` | 扫描产物 |
| 系统级发现 | 依赖 | `discover_system_caches`、`discover_orphan_residue`、`discover_volume_advisories` | 返回 `Vec<ScanItem>` 由扫描引擎合并 |
| Windows 安装包 | 依赖 | `classify(census, now, cancel)` | 返回 `InstallerCacheReport` |
| Agent 识别 | 依赖/被依赖 | `detect_agent_projects`；扫描引擎提供 `agent_path_signals` | 双向：扫描提供信号函数，报告组装后调用聚合 |
| 平台适配层 | 被依赖 | `WindowsScanInputs` 注入 | 扫描引擎不直接调 Win32 |
| 清理执行器 | 下游 | `ScanItem` | 执行器只消费，不反向依赖扫描 |
| 应用外壳 | 被调用 | `spawn_scan` → `scan_cancellable` | 线程桥接 |

## 跨模块协作场景

**在"一次完整扫描"中**：扫描引擎是绝对主角。它先向规则表要规则（`project_rules`/`global_cache_rules`），再向系统级发现源要候选，向安装包模块要可删包，向 Agent 模块要会话目标；遍历用户根时又反过来为 Agent 模块记录信号。最终它组装 `ScanReport`，由 `AppStore` 落盘并计算默认勾选。

**在"清理后的一致性维护"中**：扫描引擎不是直接参与者，但它提供的 `detect_agent_projects` 会被 `AppStore` 在清理完成后再次调用，用剩余条目重算 Agent 项目列表（`state.rs:1684-1685`）。这意味着 Agent 视图不会在清理后显示已经不存在的项目。

**在"应用卸载"中**：扫描引擎基本不参与——应用扫描走 `apps::scan_apps` 独立链路。这是刻意的隔离，避免应用的 Library 残留被主扫描的规则重复收录，导致同一路径在两个视图里出现不同的风险等级。

## 性能考量

- **最坏情况可控**：深度 8（上限 32）、单目录 10 万条目、错误 200 条、大文件 80 个/深度 6、系统缓存 20 秒/500 条目。这些上限让"扫描一个巨大的 home"不会无限运行。
- **少做一次遍历**：15 分钟尺寸复用、活跃项目判定缓存、`prune_roots` 阻止下钻，三者共同减少重复工作。
- **避免阻塞调用**：遍历时刻意不 `canonicalize`，因为 macOS 的 iCloud/网络路径可能长时间阻塞；只在执行期对少量选中项解析。
- **进度不拖慢扫描**：节流器把进度回调压到 300ms 一次，且 UI 侧用 `try_send` 丢弃背压。

## 实现亮点

最值得学习的是**"宽进严出"的路径保护分工**。扫描期用 `is_protected_system_path` 做宽保护（`/Library`、`/Applications`、`C:\Windows`、`Program Files` 全挡），目的是减少遍历与误报；执行期用更窄的 `is_destructive_system_path`，放行用户可删的应用 bundle 与 Installer 根级包，但仍拒绝 OS 安装目录。这个分工让"应用卸载"和"安装包清理"能复用同一个执行器，而不需要为它们开后门。

第二个亮点是**尺寸缓存的 TTL 决策**。旧实现用目录 mtime 判断缓存是否有效，但深层新增文件只更新直接父目录的 mtime，导致祖先目录的尺寸"冻结"数天。改成 15 分钟 TTL 是一个诚实的妥协：它承认 mtime 不是可靠信号，用时间上界换正确性（`scanner.rs:26-34`）。

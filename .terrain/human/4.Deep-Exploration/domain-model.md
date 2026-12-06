# 领域模型与分类

**模块路径**：`crates/clv-core/src/models.rs`、`crates/clv-core/src/category.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这个模块定义了整个应用的"词汇表"：什么是一条可清理项、它的风险有多高、它属于哪个技术栈、它应该出现在哪个清理桶里、一份扫描报告包含哪些字段。它不执行任何 IO，也不包含任何展示文案，是纯数据与纯映射。

把它单独作为一个模块来读，是因为**后面所有模块的语义都由这里决定**。清理执行器为什么拒绝某些类别、UI 为什么默认只勾选一部分、过滤器为什么有 8 个桶，答案都能在这两个文件里找到。如果领域模型设计错了，后面再多的校验也只是补丁。

## 核心功能点

1. **风险分级是一等公民**：`RiskLevel` 有三个值 `Safe = 0`、`Caution = 1`、`Protected = 2`，并且派生了 `Ord`。这个顺序不是装饰——比较运算直接表达"风险更高"，让"取最大值""过滤低于某档"这类逻辑不需要额外映射（`models.rs:33-38`）。

2. **条目的字段是"可解释性"的最小集合**：`ScanItem` 包含 `id`、`path`、`name`、`size_bytes`、`stack`、`risk`、`category`、`description`、`project_root`、`last_modified`（`models.rs:114-126`）。其中 `description` 是 `RuleDescription` 枚举而不是字符串，这是"领域层不硬编码文案"约束的落点。

3. **报告自带完整性标志**：`ScanReport` 除了条目列表，还携带 `cancelled`、`sizes_truncated`、`budget_exceeded`、`errors`、`installer_cache` 摘要（`models.rs:163-187`）。这让"这份报告是否可信"成为数据的一部分，而不是 UI 的猜测。

4. **统计口径把 Protected 排除在外**：`total_reclaimable` 只累加非 Protected 项；`safe_reclaimable` 与 `caution_reclaimable` 分别对应两档风险（`models.rs:189-233`）。这样"可回收 XX GB"不会把永远不能删的诊断项算进去。

5. **清理桶是"用户心智模型"，分类是"规则语义"**：`CleanupBucket` 有 8 个值，对应清理页的 8 个过滤器；`CleanupCategory` 有 44 个值，对应规则的细粒度语义。两者通过 `cleanup_bucket()` 单点映射（`category.rs:73-127`）。

6. **分桶启发式有优先级**：`item_cleanup_bucket` 先看类别是否属于"系统源独占桶"，再看技术栈是否 Agent，再看路径是否包含 AI 工具标记，最后回落到类别映射（`models.rs:64-103`）。优先级顺序保证系统缓存/孤儿/安装包的桶计数不会被路径里的 `.claude` 之类标记干扰。

7. **默认勾选只取 Safe**：`default_selected_item_ids` 是一行过滤（`models.rs:106-112`），但它是"安全默认值"承诺的技术实现——用户打开应用时，预选的就是可以放心删除的部分。

8. **序列化向后兼容**：新增字段一律 `#[serde(default)]`，并有单测 `legacy_scan_report_deserializes_with_new_field_defaults` 锁住旧 `last_scan.json` 的可读性。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `TechStack` | `crates/clv-core/src/models.rs:10` | 20 种技术栈标签，驱动 UI 过滤与展示 |
| `RiskLevel` | `crates/clv-core/src/models.rs:34` | 三档风险，`Ord` 表达高低 |
| `CleanupBucket` | `crates/clv-core/src/models.rs:41` | 8 个用户可见的清理桶 |
| `ScanItem` | `crates/clv-core/src/models.rs:115` | 单条可清理项 |
| `AgentProject` | `crates/clv-core/src/models.rs:135` | 按项目根聚合的 Agent 候选 |
| `ScanError` | `crates/clv-core/src/models.rs:156` | 被跳过路径及原因（含 OS 错误码） |
| `ScanReport` | `crates/clv-core/src/models.rs:164` | 一次扫描的完整产物 |
| `ScanProgress` | `crates/clv-core/src/models.rs:237` | 进度快照 |
| `CleanupCategory` | `crates/clv-core/src/category.rs:7` | 44 种规则语义分类 |
| `CleanupCategory::cleanup_bucket` | `crates/clv-core/src/category.rs:73` | 分类到桶的唯一映射 |
| `item_cleanup_bucket` | `crates/clv-core/src/models.rs:64` | 带优先级的条目分桶 |
| `format_bytes` | `crates/clv-core/src/models.rs:249` | 人类可读字节数 |

表格里有两个"重复"值得解释：`CleanupBucket` 与 `CleanupCategory` 看起来都是分类，为什么要分成两层？因为它们的消费者不同。`CleanupCategory` 服务于规则与执行器（"这是编译缓存还是工具链？"），需要细粒度；`CleanupBucket` 服务于用户（"我想清理项目构建缓存还是 AI 垃圾？"），需要粗粒度且稳定。如果直接把 44 个分类暴露成过滤器，UI 会变得不可用；如果只保留 8 个桶，规则又无法表达"工具链要 Protected 但依赖是 Caution"。两层映射是这两股力量的平衡点。

## 内部数据流

```mermaid
flowchart TD
    A["规则命中<br/>CleanupRule"] --> B["构造 ScanItem"]
    B --> C{"类别属于系统源独占桶?"}
    C -->|"是"| D["item.category.cleanup_bucket()"]
    C -->|"否"| E{"stack == Agent?"}
    E -->|"是"| F["AiGenerated"]
    E -->|"否"| G{"路径含 AI 工具标记?"}
    G -->|"是"| F
    G -->|"否"| D
    D --> H["CleanupBucket"]
    F --> H
    H --> I["清理页过滤器计数"]
    B --> J["ScanReport"]
    J --> K["safe_reclaimable / caution_reclaimable"]
    J --> L["default_selected_item_ids"]
    L --> M["AppStore.selected_item_ids"]
```

**关键步骤说明**：

1. 规则命中后，扫描引擎用 `CleanupRule` 的字段填充 `ScanItem`，其中 `description` 直接来自规则的 `RuleDescription`。
2. 分桶时先判断"系统源独占桶"（`SystemAppCache`、`BrowserCache`、`ExpensiveCache`、`OrphanResidue`、`InstallerCache`、`SystemAdvisor`），这些类别由系统级发现源产出，桶归属必须稳定，不能被路径启发式改写。
3. 如果不是独占桶，再看 `stack == TechStack::Agent`，这覆盖了 Agent 会话目录与 Agent 项目下的条目。
4. 最后才看路径标记（`.claude`、`.agents`、`.cursor`、`.codex` 等 10 个），这是对"规则表没覆盖但明显属于 AI 工具"的兜底。
5. 报告统计时，`total_reclaimable` 排除 Protected，`safe_reclaimable` 只算 Safe，两者之差就是需要用户确认的部分。

## 关键接口与扩展点

- **新增技术栈**：在 `TechStack` 加变体，同时在 `i18n/labels.rs::tech_stack_label` 补三语（技术栈名大多是专有名词，直接返回常量即可）。
- **新增分类**：在 `CleanupCategory` 加变体，并在 `cleanup_bucket()` 里明确归属。**必须**处理新变体，否则 match 不穷尽会编译失败——这是刻意的设计，防止新分类悄悄落进错误的桶。
- **新增桶**：改 `CleanupBucket`、`CleanupScope`（app 层）、`scope_count_index`、i18n 标签。成本较高，通常优先复用现有 8 个桶。
- **新增报告字段**：加字段 + `#[serde(default)]` + 在兼容性测试里补一条旧 JSON。不要改已有字段的含义，`SETTINGS_SCHEMA_VERSION` 只覆盖设置，不覆盖报告。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 扫描引擎 | 被依赖 | `ScanItem`、`ScanReport`、`ScanProgress` | 扫描引擎是主要生产者 |
| 清理执行器 | 被依赖 | `RiskLevel`、`CleanupCategory`、`ScanItem` | 执行器按风险与类别做闸门 |
| 规则表与设置 | 被依赖 | `CleanupCategory`、`RiskLevel`、`TechStack` | 规则定义引用这些枚举 |
| 应用卸载域 | 被依赖 | `ScanItem`、`RiskLevel` | 残留项复用同一结构 |
| 系统级发现 | 被依赖 | `ScanItem`、`CleanupCategory` | 各发现源产出统一结构 |
| 应用外壳 | 被依赖 | `CleanupBucket`、`default_selected_item_ids` | 过滤器与默认勾选 |
| 视图与共享 UI | 被依赖 | 全部枚举 + `format_bytes` | 展示与过滤 |

## 跨模块协作场景

**在"扫描"中**：扫描引擎是唯一的 `ScanItem` 生产者（系统级模块也生产，但经扫描引擎合并）。模型层提供构造函数所需的全部字段语义。

**在"清理"中**：执行器用 `risk` 决定是否跳过（非专家模式排除 Protected），用 `category` 拒绝 `SystemAdvisor`，用 `id` 做去重与回收索引。模型层不提供"能否删除"的方法——这是刻意的，删除决策属于执行器，模型只描述事实。

**在"UI 过滤"中**：`AppStore::cleanup_scope_counts` 返回 `[usize; 8]`，正好对应 8 个桶；`filtered_indices` 同时应用范围、`safe_only`、搜索词。模型层的桶枚举顺序就是 UI 过滤器的顺序，两者必须同步。

## 性能考量

模型层几乎没有运行时开销：枚举都是 `Copy`，`ScanItem` 的克隆在扫描/清理路径上出现，但单条数据很小（路径 + 几个枚举 + 一个时间戳）。真正需要注意的是 `ScanReport` 的序列化体积——它包含全部条目，大扫描可能达到数 MB。这也是 `last_scan.json` 用非格式化 JSON 写入、而设置文件用 `to_string_pretty` 的原因。

## 实现亮点

最值得称道的是**用编译期穷尽性替代运行时校验**。`cleanup_bucket()` 对 `CleanupCategory` 做穷尽 match，新增分类时如果忘了归属，代码根本编译不过。相比之下，如果分类是字符串，就必须靠测试或人工审查来发现遗漏。这个模式在 `resolve_theme`、`page_title` 等处反复出现，是这个代码库的一致风格。

第二个亮点是**统计口径的显式分层**。`total_reclaimable`、`safe_reclaimable`、`caution_reclaimable` 三个方法各自有清晰语义，注释还专门说明"Protected 被刻意排除在两部分之外，因为它在专家模式外根本不提供清理"（`models.rs:217-219`）。这种把"为什么这样算"写进类型附近的做法，比写在 PRD 里更能防止后续改动破坏口径。

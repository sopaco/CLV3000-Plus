# Agent 项目识别

**模块路径**：`crates/clv-core/src/agent.rs`、`crates/clv-core/src/agent_sessions.rs`、`crates/clv-core/src/messages/agent_reason.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这个模块负责产品最核心的差异化能力：把\"一堆散落的缓存目录\"重新解释为\"一个你几个月没打开过的 AI 试验项目\"。它不做磁盘遍历——遍历由扫描引擎完成——它只消费扫描结果，按项目根目录聚合，然后判断\"这个项目值不值得提醒用户\"，以及\"凭什么这样判断\"。

它由三部分组成：`agent.rs` 做聚合与判定；`agent_sessions.rs` 维护\"哪些目录是 AI 工具自己的家\"；`agent_reason.rs` 把判定结果表达成结构化的原因，供 UI 按语言渲染。

## 核心功能点

1. **按项目根聚合**：`detect_agent_projects` 把 `ScanItem.project_root` 相同的条目归为一组，再把\"已知 Agent 根目录\"中尚未出现在条目里的根补进来（`agent.rs:12-26`）。补进来的根可能没有任何可清理项，但仍有诊断价值——它告诉用户\"这个项目存在但很干净\"。

2. **三类证据**：名称命中（目录名包含 claude/cursor/codex 等）、marker 命中（存在 `.cursor`、`.agents` 等标记文件）、僵尸项目（组内全部条目超过 30 天未修改）（`agent.rs:31-38`）。

3. **Git 活跃可否决弱信号**：如果项目根的 Git reflog 显示 14 天内有活动，纯名称命中会被否决（`agent.rs:50-57`）。这条规则专门针对 `claude-gateway`、`agent-platform` 这类\"名字里有工具名但其实是真实产品\"的误报。

4. **展示条件是一个纯函数**：`should_surface_agent_project(name_signal, marker_hit, long_inactive, is_zombie)` 返回 `name_signal || (marker_hit && (long_inactive || is_zombie))`（`agent.rs:119-126`）。把它抽成纯函数是为了能在不碰文件系统的情况下测\"名称/Git/marker 三者的权衡\"。

5. **原因列表是结构化的**：`AgentReasonPart` 有 `NameContainsPattern`、`HasAgentMarker`、`LongUnusedProject`、`InactiveOver30Days` 四个变体，`format_agent_reason` 按语言拼接成一句话（`agent_reason.rs:5-54`）。这保证\"为什么是垃圾\"这句文案不会在领域层硬编码。

6. **原因随证据动态修剪**：Git 活跃时移除名称原因；没有名称也没有 marker 时退化为\"长期未使用\"；僵尸或长期不活跃但原因列表里没有对应项时补一条（`agent.rs:62-81`）。最终展示的原因一定与实际证据一致。

7. **Agent 会话目录表驱动**：`agent_sessions.rs` 维护 `AgentSessionTarget` 列表，覆盖 Claude、Codex、Cursor、Windsurf、WorkBuddy、Trae、opencode 等工具，支持 `$CODEX_HOME` 这类环境变量覆盖（`agent_sessions.rs:17-26`、`410-423`）。

8. **栈推断**：`detect_project_stacks` 读项目标志文件（`Cargo.toml`、`package.json`、`go.mod`、`pyproject.toml` 等）推断技术栈；推断不出时回落到条目自身的 `stack`，再不行标记为 `Agent`（`agent.rs:88-99`）。

9. **按空间排序**：结果按 `total_bytes` 降序，让用户先看到最占空间的候选（`agent.rs:113`）。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `detect_agent_projects` | `crates/clv-core/src/agent.rs:12` | 聚合与判定主入口 |
| `should_surface_agent_project` | `crates/clv-core/src/agent.rs:119` | 纯函数展示条件 |
| `last_modified_dir` | `crates/clv-core/src/agent.rs:128` | 条目缺失时回落到目录 mtime |
| `AgentReasonPart` | `crates/clv-core/src/messages/agent_reason.rs:5` | 结构化识别原因 |
| `format_agent_reason` | `crates/clv-core/src/messages/agent_reason.rs:41` | 按语言拼接原因 |
| `agent_reason_matches_query` | `crates/clv-core/src/messages/agent_reason.rs:56` | 搜索命中 |
| `AgentSessionTarget` | `crates/clv-core/src/agent_sessions.rs:8` | 一个 Agent 工具的会话目录定义 |
| `discover_agent_session_targets` | `crates/clv-core/src/agent_sessions.rs:17` | 平台化枚举入口 |
| `agent_path_signals` | `crates/clv-core/src/scanner.rs` | 返回 `(name_hit, marker_hit, reasons)` |
| `detect_project_stacks` | `crates/clv-core/src/scanner.rs` | 项目技术栈推断 |
| `git_last_activity` | `crates/clv-core/src/scanner.rs` | 读取 Git reflog 最新活动时间 |

`agent.rs` 依赖 `scanner.rs` 的三个函数，这看起来是分层倒置（聚合层反向依赖遍历层），但实际上是刻意的：这三个函数都只做\"读少量文件\"的轻量判断，放在扫描引擎里是因为扫描期间已经需要它们。把它们设为 `pub` 而不是复制一份，避免了\"扫描时一套判断、聚合时另一套判断\"的不一致。

## 内部数据流

```mermaid
flowchart TD
    A["ScanReport.items"] --> B["按 project_root 分组"]
    C["已知 Agent 根目录"] --> B
    B --> D["agent_path_signals(root)<br/>name_hit / marker_hit / reasons"]
    B --> E["detect_project_stacks(root)"]
    B --> F["计算 total_bytes / last_modified / days_inactive"]
    F --> G{"is_zombie?<br/>全部条目 > 30 天"}
    G --> H["git_last_activity(root)"]
    H --> I{"14 天内有活动?"}
    I -->|"是"| J["name_signal = false"]
    I -->|"否"| K["name_signal = name_hit"]
    J --> L["should_surface_agent_project"]
    K --> L
    G --> L
    L -->|"否"| M["丢弃"]
    L -->|"是"| N["修剪 / 补充 reason_parts"]
    N --> O["AgentProject"]
    O --> P["按 total_bytes 降序"]
```

**关键步骤说明**：

1. 分组只依赖 `project_root` 字段，这意味着规则表必须为每条项目内条目正确设置 `project_root`——这是扫描引擎的职责。
2. `agent_path_signals` 在扫描期也被调用（用于 `tag_agent_items`），所以它的判断逻辑必须足够轻量，不能在这里做深扫。
3. `is_zombie` 的判定是\"组内全部条目都老\"，只要有一条新文件，项目就不算僵尸。这比\"平均年龄\"更保守，也更符合直觉：一个还在被写入的项目不是垃圾。
4. Git 判定只读 reflog，不解析提交内容，成本低且足够表达\"最近有没有人动过\"。
5. 原因修剪保证 UI 不会显示\"因为名字像 AI 工具\"同时又\"因为 Git 很活跃\"这种自相矛盾的组合。

## 关键接口与扩展点

- **新增 Agent 会话目录**：在 `agent_sessions.rs` 的 `agent_session_targets_for_home` 里加目标，支持环境变量覆盖。
- **新增名称模式**：改 `settings/markers.rs` 的 `agent_name_patterns`。
- **新增 marker 文件**：改 `settings/markers.rs` 的 `agent_marker_files`。
- **新增原因类型**：在 `AgentReasonPart` 加变体，在 `format_agent_reason` 补三语，并检查 `agent_reason_matches_query`。
- **调整展示门槛**：`MARKER_INACTIVE_DAYS`（14）与僵尸阈值（30）是常量，改动需同步文档与测试 `name_hit_is_vetoed_by_active_git`。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 扫描引擎 | 依赖/被依赖 | `agent_path_signals`、`detect_project_stacks`、`git_last_activity`；扫描期记录 agent roots | 双向协作 |
| 领域模型 | 依赖 | `AgentProject`、`ScanItem`、`TechStack` | 聚合结果结构 |
| 规则表与设置 | 依赖 | `agent_marker_files`、`agent_name_patterns` | 识别信号来源 |
| 应用外壳 | 被调用 | `detect_agent_projects` | 扫描收尾与清理后重算 |
| 视图 | 被依赖 | `AgentProject`、`AgentReasonPart` | Agent 页展示与搜索 |
| 国际化 | 被依赖 | `Language` | 原因文案渲染 |

## 跨模块协作场景

**在\"扫描收尾\"中**：扫描引擎组装完 `ScanReport` 后调用 `detect_agent_projects(items, known_agent_roots)`，把结果放进 `report.agent_projects`，再调用 `tag_agent_items` 把命中项目下的条目 `stack` 改为 `TechStack::Agent`，从而让清理页的 AI 桶正确计数。

**在\"清理之后\"中**：`AppStore` 从 `last_report.items` 移除已清理项，然后用剩余条目重新调用 `detect_agent_projects`（`state.rs:1684`）。这一步保证 Agent 页不会继续显示一个已经被清空的项目。

**在\"搜索\"中**：`AgentView` 用 `agent_reason_matches_query` 让用户能搜\"僵尸\"\"名称\"这类原因文本，而不只是搜项目名。

## 性能考量

- **不做磁盘遍历**：这是本模块最重要的性能约束。所有判断都基于已有条目与少量元数据读取。
- **Git 判定有界**：只读 reflog 最后几条，不遍历提交历史。
- **栈推断轻量**：只检查固定文件名是否存在，不解析文件内容。
- **聚合是 O(n)**：一次分组 + 一次遍历，没有嵌套循环。

## 实现亮点

最值得学习的是**\"弱信号可以被强信号否决\"的证据模型**。名称命中是一个弱信号（`claude-gateway` 会被误伤），Git 活跃是一个强信号（有人在维护），所以强信号能否决弱信号；marker 命中是中等信号，需要叠加时间条件；僵尸判定是强信号，可以独立成立。这个\"信号强度分层\"比\"满足任一条件就上报\"要精细得多，也是这个功能敢默认展示的原因。

第二个亮点是**原因即数据**。`AgentReasonPart` 不是日志字符串，而是可以被 UI 格式化、被搜索匹配、被测试断言的结构。这让\"为什么这个项目被列出来\"成为一个可验证的命题，而不是一句写死的中文。

# Agent 识别领域

**模块路径**：`crates/clv-core/src/agent.rs`、`crates/clv-core/src/agent_sessions.rs`、`crates/clv-core/src/messages/agent_reason.rs`
**生成日期**：2026-12-01

---

## 这个模块在做什么

CLV3000 Plus 有一个很特别的目标用户群：**用 AI 编码工具一次性起项目、然后忘掉它们的人**。这个模块就是专门为这群人设计的——它要回答两个问题：

1. **"哪些目录是 AI 工具自己的会话/缓存？"**（`agent_sessions.rs` 负责）
2. **"哪些项目看起来像是 AI 生成的试验品，而且已经被遗忘了？"**（`agent.rs` 负责）

第一个问题的答案是硬编码的路径表；第二个问题的答案是启发式判断。两者都刻意保持"可解释"——因为用户需要看到"为什么你说这是垃圾"，而不是一个黑盒分数。

---

## 概述

模块里有一个非常重要的设计分歧：**会话目录可以直接删，项目目录不能直接删**。

Agent 工具自己的会话缓存（`~/.codex/sessions`、`~/.claude/projects`）是纯缓存，删了最多丢对话记录；而"Agent 试验项目"是一个完整目录，里面可能有用户没提交的代码。因此：

- `agent_sessions.rs` 产出的是普通 `ScanItem`，`RiskLevel` 通常是 `Safe` 或 `Caution`；
- `agent.rs` 产出的是 `AgentProject`（聚合视图），只是**建议**用户去看，绝不自动勾选。

这个分歧贯穿了整个模块的设计。

---

## 核心功能点

1. **约 20 个编码工具的会话/缓存路径表**：`discover_agent_session_targets`（`agent_sessions.rs:17`）覆盖 Codex、Claude Code、Cursor、Windsurf、Trae、TraeX、OpenCode、WorkBuddy、CodeBuddy 等工具，每项带技术栈、风险、分类与规则描述。
2. **环境变量覆盖**：`parse_env_paths`（`agent_sessions.rs:410`）支持 `CODEX_HOME`、`CLAUDE_CONFIG_DIR`、`CODEBUDDY_HOME`、`TRAE_DIR`、`TRAEX_SESSIONS_DIR`、`OPENCODE_DIR` 六个变量，且支持系统路径分隔符写多个路径。
3. **项目聚合**：`detect_agent_projects`（`agent.rs:12`）按 `project_root` 把条目分组，合并已知 Agent 根目录，产出 `AgentProject` 列表。
4. **名称命中 vs 标记命中的不对称判定**：名称命中（目录名含 `claude`/`codex`/`cursor`……）**永远**计入；标记命中（有 `AGENTS.md`/`.cursor` 等）必须**同时**满足"不活跃"或"僵尸项目"才计入（`agent.rs:53`）。
5. **结构化原因**：`AgentReasonPart`（`agent_reason.rs:5`）有四个变体——`NameContainsPattern`、`HasAgentMarker`、`LongUnusedProject`、`InactiveOver30Days`。UI 按语言格式化，领域层不存字符串。
6. **技术栈推断**：`detect_project_stacks`（`scanner.rs:1224`）读标记文件判断项目栈；推断不出时回落到条目自带的栈，再回落到 `TechStack::Agent`。
7. **项目根回溯**：`find_project_root`（`scanner.rs:1160`）从命中路径向上最多找 6 层，遇到标记文件就认定为项目根。

---

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---------|---------|---------|
| `AgentSessionTarget` | `crates/clv-core/src/agent_sessions.rs:8` | 一个会话目录：路径、栈、风险、分类、描述 |
| `discover_agent_session_targets` | `crates/clv-core/src/agent_sessions.rs:17` | 入口：解析 home 后构建路径表 |
| `agent_session_targets_for_home` | `crates/clv-core/src/agent_sessions.rs:26` | 可测试的纯函数版本（注入 home） |
| `parse_env_paths` | `crates/clv-core/src/agent_sessions.rs:410` | 环境变量 → 多路径解析 |
| `detect_agent_projects` | `crates/clv-core/src/agent.rs:12` | 聚合与判定：名称/标记/不活跃 |
| `AgentReasonPart` | `crates/clv-core/src/messages/agent_reason.rs:5` | 结构化识别原因（可翻译） |
| `format_agent_reason` | `crates/clv-core/src/messages/agent_reason.rs:41` | 把原因列表格式化成一句话 |
| `agent_path_signals` | `crates/clv-core/src/scanner.rs:1191` | 返回 `(name_hit, marker_hit, reasons)` |
| `find_project_root` | `crates/clv-core/src/scanner.rs:1160` | 从命中点向上回溯项目根 |

`agent_session_targets_for_home` 的存在是一个值得注意的工程细节：把"从环境变量发现 home"与"根据 home 构建路径表"拆开，让整个路径表可以在临时目录上单测，不需要真的在 CI 机器上创建 `~/.codex/sessions`。这个模式在项目里反复出现——**把环境发现与逻辑计算分离**。

---

## 内部数据流

```mermaid
flowchart TD
    A["scan_tree 命中目录<br/>project_root 已填充"] --> B["detect_agent_projects<br/>按 root 分组"]
    C["agent_roots<br/>会话目录推断出的项目根"] --> B
    B --> D["agent_path_signals<br/>名称命中 / 标记命中"]
    D --> E{"name_hit?"}
    E -->|是| F["直接计入<br/>AgentProject"]
    E -->|否| G{"marker_hit 且<br/>不活跃 ≥14 天?"}
    G -->|是| F
    G -->|否| H["跳过"]
    F --> I["补充 InactiveOver30Days<br/>或 LongUnusedProject"]
    I --> J["按 total_bytes 降序排序"]
```

**关键步骤说明**：

1. **分组（16-26 行）**：先按 `item.project_root` 分组，再把 `known_agent_roots`（来自会话目录扫描）作为空组加入。后者很重要——一个项目可能只有会话目录、没有任何可清理的构建产物，但它仍然是一个"Agent 项目"。
2. **三路信号（31 行）**：`agent_path_signals` 同时返回名称命中、标记命中与原因。注意它只取**第一个**命中的名称模式与**第一个**命中的标记文件，然后 `break`——这是为了避免一个目录名同时含 `claude` 和 `cursor` 时产生两条重复原因。
3. **僵尸判定（33-38 行）**：`is_zombie` 要求"该项目的所有条目都超过 30 天未修改"。`unwrap_or(true)` 的处理很关键：拿不到修改时间的条目被视为"陈旧"，这与"宁可漏报"的整体取向一致（拿不到时间就不该积极推荐）。
4. **不对称门槛（50-55 行）**：名称命中无条件通过；标记命中需要 `long_inactive || is_zombie`。注释解释了原因：真正采纳了 Agent 工具的正经仓库也会有 `AGENTS.md`，如果仅凭标记就判定为"试验品"，会把用户正在维护的项目列成垃圾。
5. **兜底原因（57-73 行）**：如果一个项目既没有名称命中也没有标记命中（只因为父级分组才进来），补 `LongUnusedProject`；如果是因为僵尸/长期不活跃才入选，补对应的原因。这让每一条 `AgentProject` 都至少有一个可展示的理由。

---

## 关键接口与扩展点

**扩展点一：新增一个 Agent 工具。** 在 `agent_session_targets_for_home` 里加一段 `push_dir(...)` 调用，指定路径、栈、风险、分类与 `RuleDescription`。如果该工具支持自定义目录，再加一个 `parse_env_paths("TOOL_HOME")` 分支。

**扩展点二：新增一个名称模式或标记文件。** 在 `markers.rs` 的 `agent_name_patterns()` 或 `agent_marker_files()` 数组里加一行即可。扫描与 UI 都从这里读。

**扩展点三：新增一种识别原因。** 在 `AgentReasonPart` 加变体，然后在 `agent_reason_part_text` 补三语文案。这比在领域层塞字符串更麻烦，但它保证了"同一份扫描结果切换语言"是纯 UI 行为。

---

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---------|------|---------|------|
| 扫描引擎 | 被依赖 | `agent_path_signals`、`detect_project_stacks`、`find_project_root` | 扫描期调用这些函数做判定 |
| 扫描引擎 | 依赖 | `ScanItem`、`scan_tree` 填充的 `project_root` | 聚合的输入 |
| 规则与设置 | 依赖 | `markers.rs` 的名称/标记表 | 识别知识来源 |
| 国际化与规则描述 | 依赖 | `AgentReasonPart` + `tr()` | 原因文本解析 |
| 领域模型与路径安全 | 依赖 | `AgentProject`、`TechStack` | 聚合结果类型 |
| 视图层与共享 UI | 被依赖 | `AgentProject` 列表 + `format_agent_reason` | Agent 页展示 |

---

## 跨模块协作场景

**在全量扫描中**：`scan_tree` 每命中一个可清理目录，都会用 `find_project_root` 向上回溯项目根并填进 `ScanItem.project_root`。扫描收尾时 `detect_agent_projects` 用这些 `project_root` 分组，产出 `AgentProject` 列表；随后 `tag_agent_items`（`scanner.rs:493`）把命中项目的条目栈改为 `TechStack::Agent`。这两步的顺序不能颠倒——先聚合才知道哪些条目标记为 Agent。

**在 Agent 页中**：`AgentView` 直接消费 `ScanReport.agent_projects`，用 `format_agent_reason(lang, &project.reason_parts)` 展示"为什么它被列出来"。搜索框调用 `agent_reason_matches_query`，因此用户搜"长期未使用"也能命中——因为搜索是在格式化后的文本上做的，而不是在枚举值上。

**在清理流程中**：本模块不参与删除。`AgentProject.items` 里的条目是普通 `ScanItem`，用户勾选后走 `CleanupExecutor` 的标准管线。这是刻意的边界——Agent 识别只负责"建议看什么"，不负责"决定删什么"。

---

## 性能考量

Agent 识别的成本几乎可以忽略：

- **不遍历磁盘**：`detect_agent_projects` 的注释明确写了 "Does not walk the disk"。它只对已经收集到的条目分组，外加对少量项目根做 `last_modified_dir` 统计。
- **路径表是静态的**：`agent_session_targets_for_home` 只做路径拼接与 `exists()` 检查，不做递归。
- **`find_project_root` 有硬上限**：向上最多 6 层。这个上限避免了从深层 `node_modules/...` 一路回溯到 `/`。
- **名称/标记匹配用 `contains` + 提前 `break`**：单个目录最多 15 次字符串包含判断。

**被刻意放弃的优化**：缓存项目根判定结果。同一个根在扫描中可能被多个条目反复查询，理论上可以缓存。但没有这么做——因为 `is_project_root` 的每次调用最多 22 次 `exists()`，而缓存会引入"扫描过程中目录被创建/删除"的一致性问题。

---

## 实现亮点

**亮点一：名称命中与标记命中的不对称。** 这是整个模块最聪明的判断。名称命中（`my-claude-test`）几乎不可能是正经项目；标记命中（`AGENTS.md`）却恰恰是正经项目采纳 Agent 工具的标志。用同一个门槛处理两者会同时造成误报和漏报，所以代码给了它们不同的规则。

**亮点二：原因结构化而非字符串化。** `AgentReasonPart::NameContainsPattern(String)` 保留了"命中了哪个模式"这个信息，让 UI 可以显示"目录名包含「cursor」"而不是笼统的"名称匹配"。代价是多了一层格式化，收益是翻译与搜索都能正常工作。

**亮点三：环境变量覆盖的完整实现。** 六个 Agent 工具的目录都支持自定义。这个细节体现了一个态度：**清理工具必须尊重被清理工具自己的配置**。如果 Claude Code 被配置到 D 盘而清理工具只认 `~/.claude`，用户会以为"没扫到就是没有"，从而永远清不掉。

**亮点四：`is_zombie` 的 `unwrap_or(true)`。** 拿不到修改时间时判定为陈旧——这个默认值方向可能看起来反直觉（不是应该保守地不算吗？），但在这个场景下是正确的：没有修改时间的目录通常意味着它被挂载、被权限保护、或者来自某个古老的备份，这几种情况都更可能是"僵尸"而非"活跃项目"。

# Agent 识别

**模块路径**：`crates/clv-core/src/agent.rs`、`crates/clv-core/src/agent_sessions.rs`、`crates/clv-core/src/messages/agent_reason.rs`
**生成日期**：2026-12-04

---

## 这个模块在做什么

这个模块是 CLV3000 Plus 区别于普通清理工具的地方。它不只找「构建缓存」，还要找「你用 AI 编码工具做了一半、后来再也没打开的项目」。这类项目的难点在于：它们没有统一的名字，可能叫 `claude-experiment`、`my-app-v2`、`test-agent`，也可能只是某个目录里多了个 `.cursor` 文件夹。模块要做的，是在「宁可漏报」的前提下，把「明显是 Agent 试验品」的项目挑出来，并给用户一个有说服力的理由。

模块分成两半：`agent_sessions.rs` 负责「工具自己留下的会话/缓存目录」（例如 `~/.claude/projects`、`~/.codex/sessions`），`agent.rs` 负责「项目级启发式」（目录名、标记文件、闲置天数）。前者是确定性的路径列表，后者是需要权衡的判定逻辑。

## 核心功能点

1. **约 20 个工具的会话/缓存路径**——`discover_agent_session_targets()` 以 home 为根，构造 Codex、Claude、Cursor、Windsurf、WorkBuddy、Trae、opencode 等工具的目录列表（`crates/clv-core/src/agent_sessions.rs:17-25`）。每个目标带风险与分类：会话类通常是 `Caution`（可能包含用户想保留的对话），缓存类通常是 `Safe`（删了会重建）。
2. **环境变量覆盖**——`CODEX_HOME` 等变量可以改变工具根目录；`parse_env_paths` 支持分号/冒号分隔的多路径（`agent_sessions.rs:410-422`）。这让使用自定义安装位置的高级用户也能被正确识别。
3. **项目信号三来源**——`agent_path_signals` 返回 `(name_hit, marker_hit, reason_parts)`：目录名含 `claude`/`cursor`/`codex` 等模式；目录内存在 `.cursor`/`.claude`/`AGENTS.md`/`CLAUDE.md` 等标记；以及后续的闲置天数（`crates/clv-core/src/agent.rs:33-45`）。
4. **活跃 Git 否决 name-only 命中**——一个叫 `claude-gateway` 的真实产品不应该因为名字被列成「Agent 试验项目」。如果目录的 Git reflog 最近有活动（14 天内），仅靠名字命中的项目会被否决（`agent.rs:55-66`）。
5. **标记命中需要闲置**——只有标记文件、没有名字命中的项目，必须至少 14 天没改动才会上浮（`MARKER_INACTIVE_DAYS = 14`，`agent.rs:8`）。这避免把「今天刚用 Cursor 打开的正经项目」误判。
6. **僵尸项目单列**——如果一个项目的所有清理项都超过 30 天没改动，`is_zombie` 为真，原因里会加 `InactiveOver30Days`（`agent.rs:46-50`）。
7. **结构化原因**——`AgentReasonPart` 是枚举（`NameContainsPattern`、`HasAgentMarker`、`LongUnusedProject`、`InactiveOver30Days`），不是硬编码中文字符串；UI 按当前语言格式化成「目录名包含「claude」；超过 30 天未修改」这样的句子（`crates/clv-core/src/messages/agent_reason.rs:4-30`）。
8. **体积与排序**——`AgentProject` 汇总项目下所有 `ScanItem` 的体积，按体积降序排列，让用户先看到最占空间的项目（`agent.rs:100-115`）。

## 关键组件

| 组件/类型 | 文件路径 | 一句话职责 |
|---------|---------|----------|
| `AgentSessionTarget` | `crates/clv-core/src/agent_sessions.rs:8` | 一个工具会话/缓存目录及其风险分类 |
| `discover_agent_session_targets` | `agent_sessions.rs:17` | 构造当前用户的工具目录列表 |
| `AgentProject` | `crates/clv-core/src/models.rs:132` | 一个 Agent 试验项目的聚合视图 |
| `detect_agent_projects` | `crates/clv-core/src/agent.rs:12` | 按项目根聚合条目并判定是否上浮 |
| `AgentReasonPart` | `crates/clv-core/src/messages/agent_reason.rs:4` | 结构化的识别原因 |
| `agent_path_signals` | `crates/clv-core/src/scanner.rs`（供 `agent.rs` 调用） | 名字/标记信号 |
| `git_last_activity` | `scanner.rs` | 读取 Git reflog 判断项目是否活跃 |

## 内部数据流

```mermaid
flowchart TD
    A["全部 ScanItem<br/>+ 已知 Agent 根"] --> B["按 project_root 分组"]
    B --> C["agent_path_signals<br/>name_hit / marker_hit"]
    B --> D["detect_project_stacks<br/>技术栈"]
    B --> E["is_zombie<br/>全部 >30 天?"]
    C --> F["git_last_activity<br/>14 天内活跃?"]
    F -->|活跃| G["否决 name-only"]
    F -->|不活跃| H["保留 name 信号"]
    G --> I["should_surface_agent_project"]
    H --> I
    E --> I
    I -->|上浮| J["补全 reason_parts"]
    J --> K["AgentProject<br/>体积 / 栈 / 闲置天数"]
    K --> L["按体积降序"]
    L --> M["Agent 页展示"]
```

**关键步骤说明**：

1. `detect_agent_projects` 先把所有带 `project_root` 的条目按根分组，再把已知 Agent 根（名字/标记命中的目录）作为空组加入（`agent.rs:14-28`）。
2. 对每个根，`agent_path_signals` 给出名字/标记命中与初步原因；`detect_project_stacks` 用标记文件推断技术栈。
3. `is_zombie` 检查该根下所有条目是否都超过 30 天未改；`git_last_activity` 读取 `.git/logs/HEAD` 的最后修改时间。
4. `should_surface_agent_project` 的规则是：名字命中（且 Git 不活跃）总是上浮；标记命中需要「长期未用或僵尸」；两者都没有就不上浮（`agent.rs:118-126`）。
5. 上浮后补齐原因：如果既不是名字也不是标记，就标为 `LongUnusedProject`；如果僵尸或长期未用，再加对应原因。
6. 最终按体积降序返回，UI 直接展示。

## 关键接口与扩展点

新增一个编码工具的会话目录，只需要在 `agent_session_targets_for_home` 里加一段 `push_dir(...)`，指定路径、风险、分类和 `RuleDescription`（`agent_sessions.rs:26-390`）。如果要支持自定义根，可以参照 `codex_home_paths` / `claude_config_paths` 的写法，读取环境变量并回退默认。

项目级启发式的扩展点是 `agent_name_patterns()` 与 `agent_marker_files()`（`settings/markers.rs:3-34`）。加一个工具名或标记文件，不需要改 `agent.rs` 的判定逻辑。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---------|------|---------|------|
| 扫描引擎 | 被依赖 | `discover_agent_session_targets`、`detect_agent_projects` | 扫描阶段调用 |
| 规则与分类 | 依赖 | `RuleDescription`、`CleanupCategory::{AgentSession,AgentCache}` | 会话/缓存的描述与分类 |
| 国际化 | 依赖 | `AgentReasonPart` + `tr` | 三语原因格式化 |
| 视图层 | 被依赖 | `AgentProject`、`format_agent_reason` | Agent 页展示 |
| 清理执行器 | 被依赖 | `ScanItem` | 会话/缓存条目进入普通清理管道 |

## 跨模块协作场景

**在「全盘扫描」中**：扫描器先遍历 `discover_agent_session_targets()`，把存在的会话/缓存目录转成 `ScanItem`；扫描根遍历时 `maybe_record_agent_root` 会把名字/标记命中的目录记进 `agent_roots`；最后 `detect_agent_projects(&items, &agent_roots)` 生成项目列表（`scanner.rs:390-430`）。

**在「清理」中**：Agent 项目本身不是删除单位；用户展开项目后勾选的是具体的 `ScanItem`（会话目录或缓存目录），仍然走 `CleanupExecutor` 的安全链。这让「删项目」不会变成「递归删整个目录」的危险操作。

**在「仪表盘」中**：`AgentProject` 的数量和总体积进入首页指标卡，提示用户「还有多少 Agent 试验项目可清理」。

## 性能考量

`detect_agent_projects` 不遍历磁盘——它只处理扫描已经产出的条目和已知根。唯一的额外 IO 是 `git_last_activity`（读 `.git/logs/HEAD`）和 `last_modified_dir`（读目录 mtime），都只针对候选根，数量有限。

`agent_sessions.rs` 的路径构造是纯字符串拼接 + `exists()` 检查，不递归。真正计算会话目录体积发生在扫描器的 `try_add_agent_session` 里，受全局预算和取消控制。

## 实现亮点

最值得学习的是「**用 Git 活跃度否决名字命中**」。这是一个很小但很聪明的细节：很多真实产品名字里带 `claude` 或 `agent`，如果只看名字会大量误报；而一个活跃维护的仓库几乎一定有最近的 reflog 记录。用这个信号做否决，比维护一份「真实产品白名单」可持续得多（`agent.rs:55-66`）。

另一个亮点是「**原因结构化**」。如果 `AgentProject` 上存的是 `String`，三语切换、搜索匹配、UI 排版都会各自实现一遍；存成 `Vec<AgentReasonPart>` 后，格式化只在 `agent_reason.rs` 一处，搜索也可以通过 `agent_reason_matches_query` 复用（`agent_reason.rs:42-55`）。

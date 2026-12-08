# 规则表与设置

**模块路径**：`crates/clv-core/src/settings/`、`crates/clv-core/src/paths.rs`
**生成日期：** 2026-12-06

---

## 这个模块在做什么

这个模块负责回答两个问题：**"哪些目录算垃圾"**（规则表）和**"用户希望应用怎么工作"**（设置）。它还包括一个容易被低估的部分：**路径保护**——哪些系统路径永远不能被扫描或删除。

规则表的设计有一个很明确的分工：`project_rules.rs` 管项目内的构建产物（`target`、`node_modules`、`build`），`global_rules.rs` 管用户目录下的全局缓存（npm、Cargo、pip、Homebrew、Docker），`agent_sessions.rs` 管 AI 工具的会话目录，`markers.rs` 管"如何确认这是一个项目"。四张表合起来，构成了扫描引擎的"知识库"。

## 核心功能点

1. **规则是纯数据 + 链式构造**：`CleanupRule` 包含 `relative`、`stack`、`risk`、`category`、`description`、`global`、`requires_marker`、`relative_prefix`、`requires_parent`，并提供 `project()`、`global()`、`marker()`、`prefix()`、`parent()` 五个构造器（`settings/rule.rs:6-83`）。规则表读起来像声明式配置，而不是命令式代码。

2. **描述是生成枚举，不是字符串**：`RuleDescription` 由 `scripts/generate-rule-descriptions.py` 从 `scripts/rule-description-translations.json` 生成，`id()` 由变体在 `ALL` 中的位置推导出 `R001…`（`settings/rule.rs:85-99`）。JSON 的键顺序决定编号，所以新增条目必须追加在末尾。

3. **自定义规则只允许"名字级"匹配**：`CustomRule` 只有一个 `name` 字段，校验拒绝路径分隔符、`..`，只允许 `*`/`?` 通配（`settings/mod.rs:22-60`）。这是一个刻意的限制：如果允许写 `**/node_modules`，一个笔误就可能把删除范围扩大到整个磁盘。`custom_glob_matches` 是手写的双指针匹配，不引入正则依赖。

4. **设置 schema 显式迁移**：`SETTINGS_SCHEMA_VERSION = 2`，`migrate_settings` 会把 v1 的危险值夹紧——`soft_delete_days` 从 0 改成 1（0 会让启动清理删光回收区）、`scan_budget_ms`/`max_scan_depth` 补默认、深度上限 32、大文件阈值 1..1024MB（`settings/mod.rs:256-283`）。

5. **解析失败先备份**：`load_settings` 在 JSON 解析失败时把原文件写成 `.json.bak`，再返回默认值。这样用户报问题时原文件还在，而不是被静默重置（`settings/mod.rs:228-254`）。

6. **UI 会话与设置分离**：`UiSession` 存在 `ui_session.json`，`selected_item_ids` 是 `Option<Vec<String>>`——`None` 表示"还没保存过"，与"用户刻意清空选择"区分开（`settings/mod.rs:196-210`）。这样 UI 状态的解析失败永远不会重置扫描根或语言。

7. **路径保护有两档**：`is_protected_system_path` 是扫描期宽保护（`/Library`、`/Applications`、`C:\Windows`、`Program Files` 全挡）；`is_destructive_system_path` 是执行期窄保护（放行 `/Applications/*.app`、Installer 根级包，仍拒绝 `/usr`、`/System`）。Linux 有各自的一套顶层黑名单（`bin`/`boot`/`etc`/`usr`/`var`/`snap` 等），但 `/home` 必须保持可扫可删，`/tmp` 只拒绝根目录本身（`paths.rs:288-375`）。两者的差异在 `paths.rs:330-375` 有完整注释。

8. **全局路径支持环境变量前缀**：`resolve_global_path` 支持 `$LOCALAPPDATA/`、`$APPDATA/`、`$TEMP/`、`$USERPROFILE/`，其余相对路径按 home 解析（`paths.rs:52-85`）。这样同一张规则表可以同时描述 macOS 的 `~/.cargo` 和 Windows 的 `%LOCALAPPDATA%\npm-cache`。

9. **扫描路径支持 `~` 与 `%VAR%`**：`expand_scan_path` 展开 `~/`、`~` 和 Windows 百分号变量，并带 32 次循环保护防止自引用（`paths.rs:114-162`）。

10. **默认扫描根分平台**：Windows 覆盖 `Projects`、`source\repos`、`Documents\GitHub`、`dev`、`code`、`workspace`、`Downloads` 等 18 个常见位置；macOS 覆盖 `Projects`、`Developer`、`dev`、`code` 等 8 个；Linux 覆盖 `Projects`/`projects`、`Workspace`/`workspace`、`src`、`repos`、`git`、`dev`、`Downloads` 等 15 个候选（不存在的不产生条目）（`paths.rs:10-74`）。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `CleanupRule` | `crates/clv-core/src/settings/rule.rs:7` | 单条规则的数据结构与链式构造器 |
| `RuleDescription` | `crates/clv-core/src/messages/rule_description.rs` | 自动生成的三语描述枚举 |
| `RuleDescription::id` | `crates/clv-core/src/settings/rule.rs:92` | 由位置推导稳定 `R###` id |
| `project_rules` | `crates/clv-core/src/settings/project_rules.rs` | 项目内构建产物/依赖规则表 |
| `global_cache_rules` | `crates/clv-core/src/settings/global_rules.rs` | 全局工具缓存规则表（分平台） |
| `agent_marker_files` / `agent_name_patterns` | `crates/clv-core/src/settings/markers.rs` | Agent 项目识别信号 |
| `AppSettings` | `crates/clv-core/src/settings/mod.rs:94` | 20 个设置字段 + 默认值 |
| `migrate_settings` | `crates/clv-core/src/settings/mod.rs:256` | schema 迁移与危险值夹紧 |
| `CustomRule` / `custom_glob_matches` | `crates/clv-core/src/settings/mod.rs:27`、`65` | 受限自定义规则 |
| `UiSession` | `crates/clv-core/src/settings/mod.rs:197` | 跨重启的 UI 状态 |
| `settings_path` / `trash_dir` / `diagnostics_dir` | `crates/clv-core/src/settings/mod.rs:212`、`326`、`223` | 持久化路径 |
| `is_protected_system_path` | `crates/clv-core/src/paths.rs:225` | 扫描期宽保护 |
| `is_destructive_system_path` | `crates/clv-core/src/paths.rs:284` | 执行期窄保护 |
| `windows_installer_root` | `crates/clv-core/src/paths.rs:167` | 用环境变量定位 Installer，OnceLock 缓存 |

规则表与设置放在同一个模块，是因为它们共享一个核心概念：**"什么是合法的清理目标"**。规则表定义"默认认为什么是垃圾"，设置定义"用户额外允许/禁止什么"，路径保护定义"无论如何都不能碰什么"。三者在扫描时合成一个判定，在执行时再复核一次。

## 内部数据流

```mermaid
flowchart TD
    A["settings.json"] --> B["load_settings"]
    B --> C{"解析成功?"}
    C -->|"否"| D["备份 .json.bak<br/>返回默认值"]
    C -->|"是"| E["migrate_settings<br/>v1 → v2 夹紧"]
    E --> F["AppSettings"]
    F --> G["Scanner::new(settings)"]
    G --> H["project_rules() + global_cache_rules()"]
    H --> I["遍历匹配<br/>dir_name / parent / marker"]
    G --> J["disabled_rule_ids → HashSet<RuleDescription>"]
    G --> K["custom_rules → effective_custom_rules<br/>去重内置规则名"]
    G --> L["exclude_paths / scan_paths"]
    I --> M["ScanItem"]
    J --> M
    K --> M
    L --> M
    F --> N["cleanup_allowed_roots"]
    N --> O["CleanupExecutor"]
```

**关键步骤说明**：

1. 启动时 `load_settings` 读 JSON；失败则备份并回默认，不让一个坏文件毁掉全部偏好。
2. 迁移只做"安全性收紧"，不猜测用户意图：`soft_delete_days=0` 会被改成 1，因为 0 会让启动时的过期清理删光整个回收区。
3. 扫描引擎把 `disabled_rule_ids` 转成 `HashSet<RuleDescription>`，匹配时 O(1) 判断规则是否被禁用。
4. 自定义规则先与内置规则名做去重（`effective_custom_rules`），避免用户写 `dist` 时与内置 Node 规则重复命中同一路径。
5. 允许根由 `cleanup_allowed_roots` 计算：扫描根 + home +（macOS）`/Applications` +（Windows）Installer 根。这是执行器的最后一道范围限制。

## 关键接口与扩展点

**新增一条规则的标准流程**（`AGENTS.md` 有完整说明）：

1. 在 `project_rules.rs` 或 `global_rules.rs` 加 `CleanupRule::project/global(...)`，描述先用中文占位。
2. 在 `scripts/rule-description-translations.json` 末尾追加 `中文: [English, 日本語]`。
3. 运行 `python3 scripts/generate-rule-descriptions.py --patch`，脚本会生成枚举并把源文件里的中文字符串替换成 `RuleDescription::Rxxx`。
4. `cargo test -p clv-core`，其中 `rule_description_translations_avoid_mixed_language` 会检查英文不含 CJK。

**新增设置字段**：加字段 + `#[serde(default = "...")]` + 在 `Default` 里给值 + 在 `migrate_settings` 里给旧值兜底 + 更新 UI。如果字段改变含义，必须提升 `SETTINGS_SCHEMA_VERSION`。

**新增环境变量前缀**：在 `resolve_global_path` 加一个 `strip_env_prefix` 分支；注意同时处理 `VAR/` 与 `VAR\` 两种写法。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 扫描引擎 | 被依赖 | `project_rules`、`global_cache_rules`、`agent_marker_files`、`AppSettings` | 提供规则与参数 |
| 清理执行器 | 被依赖 | `cleanup_allowed_roots`、`trash_dir`、`is_destructive_system_path` | 范围与回收区 |
| 领域模型 | 依赖 | `CleanupCategory`、`RiskLevel`、`TechStack`、`RuleDescription` | 规则字段类型 |
| 应用卸载域 | 被依赖 | `resolve_global_path`、markers | 残留根与项目标记 |
| 应用外壳 | 被依赖 | `load_settings`、`save_settings`、`UiSession` | 启动加载与设置保存 |
| 视图与 UI | 被依赖 | `AppSettings`、`CustomRule` | 设置页表单 |
| 规则生成脚本 | 反向依赖 | `rule-description-translations.json` | 构建期生成枚举 |

## 跨模块协作场景

**在"扫描"中**：扫描引擎从规则表取全部规则，用 `disabled_rule_ids` 过滤，用 `requires_marker` 向上找项目根确认，用 `requires_parent` 处理 `vendor/bundle` 这类父子结构，用 `relative_prefix` 处理 `cmake-build-*`、`*.egg-info` 这类模式。

**在"清理"中**：执行器用 `cleanup_allowed_roots` 限制可删范围；`AppSettings.expert_mode` 决定是否放行 Protected；`dry_run` 决定是否真正落盘；`soft_delete_days` 决定回收区保留期。

**在"设置页"中**：`SettingsView` 直接编辑 `AppSettings`，通过 `AppStore::update_settings` 保存并触发重扫/主题/语言切换。`parse_custom_rules` 在保存前做校验，非法的行被静默丢弃（而不是报错阻塞保存），这是"不让用户卡住"的取舍。

**在"规则生成"中**：脚本是唯一的写入者，`rule_description.rs` 文件头标注 AUTO-GENERATED。人工只维护 JSON 翻译表，避免手写翻译与代码不同步。

## 性能考量

- **规则匹配是热路径**：`scan_tree` 对每个目录条目遍历全部规则，所以 `rule_matches_dir_name` 先做廉价的字符串比较，`requires_marker` 只在名字命中后才检查文件系统。
- **禁用规则用 HashSet**：避免每条规则都线性扫描 `disabled_rule_ids`。
- **`OnceLock` 缓存 Installer 根**：路径保护检查在每个目录条目上运行，`%SystemRoot%` 在进程生命周期内不变，缓存是安全的（`paths.rs:174`）。
- **自定义 glob 手写匹配**：不引入 `regex`，避免编译体积与回溯风险；双指针算法是 O(n)。

## 实现亮点

最值得称道的是**"规则即数据"与"文案即生成"的组合**。规则表本身是声明式的，新增一条 Rust 规则只需要一行；描述文案则完全交给脚本生成，人工只碰 JSON。这样既保证了规则的可读性，又保证了三种语言的一致性。测试 `every_rule_uses_a_localized_generated_description` 会遍历所有规则，检查中英文都非空且不相等——漏翻会直接失败。

第二个亮点是**两档路径保护的命名**。"protected" 与 "destructive" 看起来像同义词，但注释明确解释了它们的用途差异：前者服务于遍历剪枝（宽），后者服务于删除闸门（窄）。这种"用命名承载语义差异"的做法，比写两个 `is_system_path_1/2` 要清晰得多。

# 国际化、主题与构建

**模块路径**：`crates/clv-app/src/i18n/{mod,labels}.rs`、`crates/clv-app/src/theme.rs`、`crates/clv-core/src/locale.rs`、`scripts/`、`crates/clv-app/build.rs`、`crates/clv-app/src/assets.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这个模块处理三件容易被当成\"附属品\"、但实际上决定产品质感的事：**说哪种语言**、**长什么样**、**怎么打包出去**。

国际化的难点不在于翻译，而在于\"领域层不能存文案\"。项目用两套机制解决：领域枚举 + UI 投影（`RuleDescription`、`CleanupCategory`、`AgentReasonPart`），以及一套三语 `tr(zh, en, ja)` 辅助函数。主题的难点不在于配色，而在于\"内置按钮变体必须跟随调色板\"——gpui-kit 的按钮颜色来自 `theme.tokens`，而这个 token 是一次性派生的，改完 `theme.colors` 必须显式重算。构建的难点在于各平台的图标、资源嵌入方式与发布产物都不一样：macOS/Windows 把图标嵌进二进制或 bundle，Linux 则把 PNG 与 `.desktop` 文件按 FHS 布局打进压缩包。

## 核心功能点

1. **三语支持**：简体中文、English、日本語。`Language` 与 `LanguagePreference`（含 `System`）在 `locale.rs`；`resolve_language` 在 `System` 时读系统 locale，匹配不到回退英文。

2. **`tr` 是唯一的翻译辅助**：`tr(lang, zh, en, ja)` 返回 `&'static str`，三个字面量在编译期确定，零分配（`crates/clv-core/src/locale.rs`）。

3. **领域层不存展示文案**：`RuleDescription` 的文本由 `RuleDescription::text(lang)` 或 `i18n::labels::rule_description_label` 提供；`CleanupCategory` 的标签在 `labels.rs`；`AgentReasonPart` 由 `format_agent_reason` 拼接。领域层只存枚举。

4. **规则描述由脚本生成**：`scripts/rule-description-translations.json` 是人工维护的\"中文 → [英文, 日文]\"表；`scripts/generate-rule-descriptions.py` 生成 `messages/rule_description.rs`，并用 `--patch` 把规则源文件里的中文占位替换成 `RuleDescription::Rxxx`。

5. **混排测试兜底**：`rule_description_translations_avoid_mixed_language` 检查英文翻译不含 CJK 字符，防止漏翻或复制粘贴错误。

6. **5 套皮肤 + 跟随系统**：`ThemePalette` 有 Defender、Blossom、Neon、Aurora、Fluent 五套，外加 `ThemePreference::System`（`theme.rs:59-320`）。每套定义 40+ 颜色 token 与圆角/字号。

7. **主题应用必须重算 tokens**：`apply_theme` 先写 `theme.colors`，再 `theme.tokens = ThemeTokens::from(&colors)`，并显式设置 `button`、`button_primary` 等字段（`theme.rs:662-692`）。不这么做，内置按钮会回落到 gpui-kit 默认色。

8. **按钮静态态必须是实色**：回归测试 `button_tokens_follow_the_active_palette` 同时锁住\"token 跟随调色板\"与\"静态填充 alpha = 1\"（`theme.rs:802` 附近）。这是对\"自定义按钮底色会被混合 20% 透明\"那个坑的防御。

9. **跟随系统外观**：`observe_window_appearance` 在仅 `System` 偏好时重新解析明暗，其他皮肤不受系统切换影响（`theme.rs:699`）。

10. **构建按目标 OS 分支**：`build.rs` 读 `CARGO_CFG_TARGET_OS`，macOS 嵌 `.icns`，Windows 嵌 `.ico` 与版本资源；`assets.rs` 注册图标与字体资源。Linux 不嵌平台图标，改由打包脚本把 `icon_app.png` 放进 `hicolor` 主题目录。

11. **三平台打包脚本**：`scripts/bundle-macos.sh` 生成 `.app` 与 DMG；`scripts/bundle-windows.ps1` 生成便携版/安装包并支持可选签名；`scripts/bundle-linux.sh` 生成 FHS 布局的 tar.gz（`usr/bin/clv3000-plus`、`usr/share/applications/clv3000-plus.desktop`、`usr/share/icons/hicolor/512x512/apps/clv3000-plus.png`），`dpkg-deb` 可用时再产出一个 `.deb`。`.desktop` 文件名与应用窗口的 `app_id` 必须一致，否则任务栏会把同一个进程显示成两个图标。

12. **release 体积优化**：workspace 的 release profile 用 `lto = "fat"`、`panic = "abort"`、`opt-level = "z"`、`strip = true`（`Cargo.toml:33-38`）。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `Language` / `LanguagePreference` | `crates/clv-core/src/locale.rs` | 语言枚举与\"跟随系统\" |
| `resolve_language` / `resolve_theme` | `crates/clv-core/src/locale.rs` | 偏好在 `System` 时的解析 |
| `tr` | `crates/clv-core/src/locale.rs` | 三语字面量选择 |
| `I18n` | `crates/clv-app/src/i18n/mod.rs:12` | UI 文案门面 |
| `risk_label` / `tech_stack_label` | `crates/clv-app/src/i18n/labels.rs:19`、`27` | 枚举 → 文案 |
| `scan_category_label` | `crates/clv-app/src/i18n/labels.rs:87` | 分类标签 |
| `rule_description_label` | `crates/clv-app/src/i18n/labels.rs:175` | 规则描述 |
| `cleanup_bucket_label` / `cleanup_scope_hint` | `crates/clv-app/src/i18n/labels.rs:179`、`209` | 桶标签与提示 |
| `ThemePalette` | `crates/clv-app/src/theme.rs:13` | 颜色 token 集合 |
| `ThemePalette::defender` 等 | `crates/clv-app/src/theme.rs:59-320` | 五套皮肤 |
| `build_gpui_palette` | `crates/clv-app/src/theme.rs:551` | 映射到 gpui-kit `ThemeColor` |
| `apply_theme` | `crates/clv-app/src/theme.rs:662` | 应用主题并重算 tokens |
| `apply_clv_theme` | `crates/clv-app/src/theme.rs:693` | 快捷入口 |
| `rule-description-translations.json` | `scripts/` | 人工维护的翻译表 |
| `generate-rule-descriptions.py` | `scripts/` | 生成枚举并 patch 源文件 |
| `bundle-linux.sh` | `scripts/` | FHS tar.gz 与可选 `.deb` 打包 |
| `build.rs` | `crates/clv-app/build.rs` | 平台资源嵌入 |

`theme.rs` 的结构值得注意：`ThemePalette` 是纯数据，`build_gpui_palette` 是纯映射，`apply_theme` 是唯一有副作用的函数。这种拆分让\"新增一套皮肤\"只需要加一个 `const fn`，不需要碰应用逻辑。

## 内部数据流

```mermaid
flowchart TD
    A["AppSettings.language / theme"] --> B{"值是 System?"}
    B -->|"是"| C["resolve_language / resolve_theme<br/>读系统 locale 与外观"]
    B -->|"否"| D["直接用枚举值"]
    C --> E["Language / ThemePreference"]
    D --> E
    E --> F["apply_theme(preference, cx)"]
    F --> G["build_gpui_palette(palette)"]
    G --> H["theme.colors = colors"]
    H --> I["theme.tokens = ThemeTokens::from(&colors)"]
    I --> J["显式设置 button / button_primary 等"]
    J --> K["全局重渲染"]
    E --> L["I18n::new(lang)"]
    L --> M["视图调用 i18n.xxx() / labels::*"]
    N["rule-description-translations.json"] --> O["generate-rule-descriptions.py"]
    O --> P["messages/rule_description.rs"]
    P --> Q["RuleDescription::text(lang)"]
    Q --> M
```

**关键步骤说明**：

1. 启动时 `AppStore::new` 读设置，解析语言与主题；如果是 `System`，读系统值。
2. `apply_theme` 是唯一写全局主题的地方；它必须在写 `theme.colors` 之后立刻重算 `theme.tokens`，否则内置按钮会短暂或永久显示默认色。
3. 语言切换不需要重启：`I18n` 是值类型，store 更新后所有视图重渲染即生效。
4. 规则描述的生成链是单向的：JSON → 脚本 → 枚举 → UI；人工永远不直接编辑 `rule_description.rs`。

## 关键接口与扩展点

**新增一条文案**：在 `I18n` 加方法，内部用 `tr(self.lang, "中文", "English", "日本語")`。不要在视图里硬编码任何语言。

**新增一套主题**：在 `theme.rs` 加 `fn mytheme() -> Self`，在 `ThemePreference` 加变体，在 `resolve_theme` 与设置页加一项，确保 `build_gpui_palette` 覆盖新增字段。

**修改规则描述**：改 JSON 里对应中文键的 en/ja，运行 `python3 scripts/generate-rule-descriptions.py`（无需 `--patch`），再 `cargo test -p clv-core`。

**新增语言**：改动面很大——`Language` 枚举、`ALL_LANGUAGES`、`tr` 的三参数签名、所有 `I18n` 方法、`RuleDescription` 翻译表结构。当前设计假设\"中英日\"三种，新增第四种需要重构 `tr`。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 领域模型 | 被依赖 | `RuleDescription`、`CleanupCategory`、`AgentReasonPart` | 枚举 → 文案 |
| 应用外壳 | 被依赖 | `AppSettings.language/theme`、`apply_theme` | 启动与切换 |
| 视图 | 被依赖 | `I18n`、`labels::*`、`theme::colors` | 全部展示 |
| 规则表 | 反向依赖 | 规则源文件被脚本 patch | 生成链 |
| 构建 | 内部 | `build.rs`、`assets.rs` | 资源嵌入 |
| 打包脚本 | 内部 | `bundle-macos.sh`、`bundle-windows.ps1`、`bundle-linux.sh` | 产物 |

## 跨模块协作场景

**在\"启动\"中**：`main` 读设置 → `apply_theme` → 构建 `I18n` → 创建 `ClvApp`。如果 `--minimized`，主题仍要应用，因为托盘菜单文案依赖语言。

**在\"设置页切换语言\"中**：`update_settings` 改 `language` → store 重建 `I18n` 并 `notify` → 所有视图下次渲染用新语言。规则描述不需要重新生成，因为枚举文本是运行时按语言取的。

**在\"规则生成\"中**：开发者加规则 → 中文占位 → 翻译表追加 → 脚本 `--patch` → 枚举更新 → 测试通过。CI 不会自动生成，生成物必须提交。

**在\"打包\"中**：`build.rs` 按目标 OS 嵌图标；打包脚本把二进制、图标、许可证、可选签名组合成 `.app`/安装包。

## 性能考量

- **文案是 `&'static str`**：`tr` 返回静态引用，不分配字符串。
- **主题切换是一次性全局操作**：不涉及逐视图计算，重渲染由 GPUI 统一调度。
- **规则描述文本运行时取**：不预生成三份报告，节省内存。
- **release 体积**：`opt-level = "z"` + `lto = "fat"` + `strip`，代价是编译更慢，收益是下载与启动更快。

## 实现亮点

最值得学习的是**\"生成而非手写\"的翻译链**。三语规则描述如果手写，必然出现\"加了规则忘了翻译\"\"英文里混了中文\"这类问题。项目用 JSON 作为唯一事实来源、脚本生成枚举、测试检查混排，把一致性变成流水线的产物而不是人的自觉。

第二个亮点是**主题 token 的显式重算**。这是一个非常容易踩的坑：gpui-kit 的 `ThemeTokens` 是从 `ThemeColor` 派生的，改了颜色不重算 token，内置按钮就还是旧色。项目不仅修了，还写了回归测试锁住\"token 跟随调色板 + 静态 alpha = 1\"，并在 `AGENTS.md` 里记录原因。这种\"把框架陷阱变成测试\"的做法，比写注释更可靠。

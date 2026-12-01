# 视图层与共享 UI 领域

**模块路径**：`crates/clv-app/src/views/`、`crates/clv-app/src/ui/`、`crates/clv-app/src/theme.rs`
**生成日期**：2026-12-01

---

## 这个模块在做什么

这是用户唯一能看见的部分。九个页面、一套共享的视觉原语、五套主题，全部在这里。

它要同时满足两个矛盾的要求：**对非技术用户要简单到"点一下就行"**，**对开发者要精确到"我看到完整路径和规则编号"**。这个模块处理这个矛盾的方式不是做两套界面，而是让同一套界面随 `expert_mode` 改变信息密度与可操作范围。

---

## 概述

三个层次，职责分明：

- `views/`：九个页面，每个是一个实现 `Render` 的实体，观察 `AppStore` 并发出动作；
- `ui/`：跨页面复用的视觉与交互原语（列表、搜索框、风险徽章、渐变、卡片、空态、进度条）；
- `theme.rs`：五套静态调色板，以及把它们翻译成 gpui-kit `ThemeTokens` 的 `apply_theme`。

这个分层的关键在于 `ui/`：它让"列表长什么样""风险徽章什么颜色""路径怎么截断"这些决定只写一次。如果每个页面自己实现列表，那么"安全项用绿色、警告项用橙色"很快就会在九个页面里出现九种略微不同的绿。

---

## 核心功能点

1. **九个页面**：`DashboardView`（首页/体检）、`CleanupView`（清理）、`AgentView`（Agent 项目）、`StartupView`（启动项）、`ProcessView`（进程）、`LargeFilesView`（大文件）、`AppsView`（应用）、`SettingsView`（设置）、`OnboardingView`（首次引导）。
2. **三列清理布局**：`CleanupView::render`（`views/cleanup.rs:274`）左栏分桶、中栏列表、右栏摘要与 CTA。
3. **虚拟列表**：`uniform_list_pane`（`ui/list.rs:94`）配合 `.track_scroll(&handle)`，只渲染可见行；清理页用固定行高常量 `CLEANUP_ROW_H = 124.` 保证复用正确。
4. **风险徽章与分桶配色**：`RiskLevel` → 颜色/文案的映射集中在 `ui/security.rs`，`compute_health`（88）把扫描结果折算成健康分。
5. **路径中间截断**：`truncate_middle`（`ui/text.rs:10`）与 `split_path_near_middle`（28）保留路径首尾，中间用省略号——因为路径的"开头盘符"和"结尾目录名"才是用户判断的关键。
6. **五套调色板**：`ThemePalette`（`theme.rs:13`）提供 `defender`（深色安全软件风）、`blossom`（玫瑰薰衣草浅色）、`neon`（青紫霓虹）、`aurora`（薄荷天蓝）、`fluent`（Win11 中性灰 + 系统蓝）。
7. **主题令牌回算**：`apply_theme`（`theme.rs:662`）在写 `theme.colors` 之后显式重算 `theme.tokens = ThemeTokens::from(&colors)`，否则 gpui-kit 的内置按钮变体会回落到默认色。
8. **对话框约定**：确认框必须用 `window.open_alert_dialog(..)` + 先设 `button_props(..)`，否则底部按钮不渲染（`AGENTS.md` 记录了这个坑）。
9. **空态与进度态**：`empty_state`、`empty_state_loading`、`scan_progress_bar`、`cleanup_progress_bar` 提供一致的"无事可做"与"正在做事"的表达。

---

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---------|---------|---------|
| `CleanupView` | `crates/clv-app/src/views/cleanup.rs:25` | 清理页：三列布局、行选择、确认框 |
| `CleanupView::render_row` | `crates/clv-app/src/views/cleanup.rs:77` | 单行渲染（路径、大小、风险、来源） |
| `open_cleanup_confirmation` | `crates/clv-app/src/views/cleanup.rs:1668` | 清理确认框（alert 形态） |
| `DashboardView` | `crates/clv-app/src/views/dashboard.rs:72` | 首页：健康分、磁盘卷、历史 |
| `AppsView` | `crates/clv-app/src/views/apps.rs` | 应用页：列表 + 详情 + 残留分组 |
| `SettingsView` | `crates/clv-app/src/views/settings.rs` | 设置页：扫描根、规则开关、预算、主题、语言 |
| `SearchInput` | `crates/clv-app/src/ui/list.rs:16` | 搜索框状态封装 |
| `uniform_list_pane` | `crates/clv-app/src/ui/list.rs:94` | 虚拟列表容器 |
| `compute_health` | `crates/clv-app/src/ui/security.rs:88` | 把扫描结果折算成健康分与颜色 |
| `glass_card` / `soft_card` | `crates/clv-app/src/ui/security.rs:69,82` | 卡片视觉原语 |
| `truncate_middle` | `crates/clv-app/src/ui/text.rs:10` | 路径中间截断 |
| `ThemePalette` | `crates/clv-app/src/theme.rs:13` | 调色板结构（颜色 + 圆角 + 字体基线） |
| `apply_theme` | `crates/clv-app/src/theme.rs:662` | 把调色板应用到 gpui-kit 与内部 token |
| `colors` 模块 | `crates/clv-app/src/theme.rs:364` | 全局颜色访问器（`bg_app()`、`accent_blue()`…） |

`theme.rs` 里最容易被忽视的是 `colors` 模块：它不是一个静态常量表，而是一组**读取当前调色板的函数**（`colors::bg_app()` 每次调用都读 `PALETTE` 的 `RwLock`）。这就是为什么切换主题后所有视图会自动变色——它们渲染时调用的永远是当前值，而不是启动时缓存的常量。

---

## 内部数据流

```mermaid
flowchart TD
    A["AppStore<br/>单一状态源"] --> B["ClvApp::current_page"]
    B --> C["具体视图 Entity"]
    C --> D["视图 render"]
    D --> E["ui/ 原语<br/>列表 / 卡片 / 徽章 / 空态"]
    E --> F["theme::colors::*<br/>读取当前调色板"]
    D --> G["i18n::I18n<br/>文案解析"]
    C -->|用户动作| H["AppStore 方法<br/>start_scan / start_cleanup / …"]
    H --> A
    I["设置页切换主题"] --> J["apply_theme"]
    J --> K["写 PALETTE"]
    J --> L["Theme::change + 重算 ThemeTokens"]
    L --> M["cx.notify → 全部视图重绘"]
```

**关键步骤说明**：

1. **视图只读不写**：视图从 `store.read(cx)` 取数据，通过 `store.update(cx, |s, cx| s.xxx())` 发动作。它们不缓存扫描结果，因此"清理后列表少了几项"不需要手动同步。
2. **`ui/` 原语不依赖具体页面**：`uniform_list_pane` 接受任意 `V, F, R`，`glass_card()` 返回一个 `Div`。这种"泛型 + 返回 `Div`"的风格让原语既能复用又不会把页面逻辑吸进去。
3. **`colors::*` 是函数不是常量**：这是热切换主题的关键。如果写成 `const BG: Hsla`，切换主题后旧值会留在所有已缓存的样式中。
4. **`apply_theme` 的三步**：改 `PALETTE` → `Theme::change` 切浅色/深色模式 → 重算 `theme.tokens`。第三步是必须的，因为 gpui-kit 的组件 token 是 `ThemeColor` 的一次性派生（`AGENTS.md` 易错点 4 详细记录了这个坑）。

---

## 关键接口与扩展点

**扩展点一：新增一个页面。** 在 `views/` 建一个新的 `struct XxxView { store: Entity<AppStore> }`，实现 `Render`，然后在 `ClvApp` 加懒加载方法与 `AppPage` 分支。页面内部应尽量只用 `ui/` 原语，避免自造样式。

**扩展点二：新增一套主题。** 在 `ThemePreference` 加变体，在 `ThemePalette` 加一个构造函数（返回完整字段），在 `for_preference` 加分支，最后在设置页的 `theme_desc` 补文案。`ThemePalette::for_preference`（309）是唯一的分发点。

**扩展点三：新增一个 UI 原语。** 放在 `ui/security.rs`（视觉类）或 `ui/list.rs`（列表类）或 `ui/text.rs`（文本类）。判断标准：它是否会被两个以上页面使用？只有会，才值得提取。

**扩展点四：新增一种风险配色。** `RiskLevel` 的展示映射集中在 `ui/security.rs`，改一处即可覆盖所有页面。

---

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---------|------|---------|------|
| 应用外壳与后台服务 | 依赖 | `Entity<AppStore>` + 动作方法 | 唯一数据来源 |
| 国际化与规则描述 | 依赖 | `I18n`、`rule_description_label`、`scan_category_label` | 全部用户文案 |
| 领域模型与路径安全 | 依赖 | `ScanItem`、`RiskLevel`、`CleanupBucket` | 展示的数据形状 |
| 平台抽象层 | 依赖 | `DiskVolume`、`ProcessInfo`、`StartupItem` | 首页/进程/启动项的数据 |
| 应用入口与托盘 | 被依赖 | `AppShell` 作为根视图内容 | 窗口标题栏 |

---

## 跨模块协作场景

**在清理流程中**：`CleanupView` 从 `store.cleanup_view_stats()` 拿到列表索引、各分桶计数、选中字节、被过滤掉的选中项数量。用户勾选 → `store.toggle_item(id)` → 重绘。点击 CTA → `open_cleanup_confirmation`（alert 对话框，先 `.button_props(DialogButtonProps::default().show_cancel(true))` 再 `.on_ok(..)`）→ `store.start_cleanup`。

**在主题切换中**：设置页调用 `apply_theme(pref, cx)`。这个函数先 `clv_core::resolve_theme(pref, appearance_is_dark(...))` 把 `System` 解析成具体皮肤，再改 `PALETTE`、切 `ThemeMode`、重算 `ThemeTokens`。所有视图因为读 `colors::*` 函数而自动更新。

**在首次启动中**：`ClvApp::new` 检查 `settings.onboarding_done`，为 false 时把 `page` 设为 `AppPage::Onboarding`。引导页收集扫描根、语言、主题偏好，完成后写设置并切到首页。

**在深色模式跟随中**：`ClvApp` 用 `cx.observe_window_appearance` 监听 OS 外观变化；只有 `settings.theme == System` 时才重新 `apply_theme` 并 `notify`。

---

## 性能考量

UI 层的性能目标是"滚动不卡、切换不闪"：

| 机制 | 作用 |
|------|------|
| 虚拟列表 | 只渲染可见行，几千条报告也不卡 |
| 固定行高 | 让虚拟列表复用行组件，不用测量 |
| 页面实体保留 | 切换页面不重建，滚动位置保留 |
| 单次遍历统计 | `cleanup_view_stats` 一帧只算一次 |
| 延迟构造页面 | 启动只建首页 |
| 5 秒快照 | 避免每次交互写盘 |

**被刻意放弃的优化**：增量渲染。每次状态变化都 `cx.notify()` 触发整页重绘，而不是细粒度地只重绘变化的部分。GPUI 的 diff 机制让整页重绘的成本可接受，而细粒度更新会让状态管理复杂一个数量级。

---

## 实现亮点

**亮点一：`colors::*` 是函数而非常量。** 这一行设计决定了"切换主题立即生效"。如果哪天有人把它改成 `const`，主题切换会静默失效——这正是 `AGENTS.md` 反复强调的原因。

**亮点二：路径中间截断。** `truncate_middle` 保留首尾，因为用户判断"这是哪个盘的那个目录"依赖这两端。简单的尾部截断会让所有路径都变成 `/Users/xxx/Library/...`，完全失去信息量。

**亮点三：对话框的形态约定。** `AGENTS.md` 用整节篇幅记录"确认框必须用 `open_alert_dialog`""`button_props` 必须在 `on_ok` 之前""不要用 `ButtonCustomVariant` 做底色"。这些不是风格偏好，而是踩过的坑——违反其中任何一条，用户会看到"没有按钮的确认框"或"未点击时 80% 透明的按钮"。

**亮点四：五套主题共享同一套 `ThemePalette` 结构。** 每套主题必须填满所有字段（编译器强制），因此不会出现"新主题漏了某个颜色，于是回落到默认蓝紫"的情况。回归测试 `button_tokens_follow_the_active_palette` 同时锁住了"token 跟随调色板"与"静态填充 alpha = 1"。

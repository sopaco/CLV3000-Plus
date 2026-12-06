# 视图与共享 UI

**模块路径**：`crates/clv-app/src/views/`（9 个页面）、`crates/clv-app/src/ui/`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这一层负责把 `AppStore` 里的状态画成用户能操作的界面。它的设计原则很明确：**视图是纯投影**——不持有业务状态、不直接起线程、不自己做清理决策。所有数据从 `AppStore` 读，所有动作调 `AppStore` 的方法。

共享 UI（`ui/`）则提供跨页面复用的视觉语言：安全软件风格的渐变与光晕、风险徽章、虚拟列表、统一的文本与控件工具。这个项目的视觉目标不是\"极简\"，而是\"像一个值得信任的系统工具\"——深色渐变、环形进度、明确的红黄绿风险色。

## 核心功能点

1. **9 个页面覆盖完整任务流**：Dashboard（总览与磁盘）、Cleanup（清理清单）、Agent（AI 项目）、Startup（启动项）、Process（进程）、LargeFiles（大文件）、Apps（应用卸载）、Settings（设置）、Onboarding（首次引导）。

2. **视图懒加载**：`ClvApp` 用 `Option<Entity<View>>` 保存每页，首次进入才构造，之后复用（`app/mod.rs:25-41`）。

3. **统一的状态来源**：`CleanupView` 通过 `store.filtered_indices()`、`store.cleanup_view_stats()`、`store.visible_selected_items()` 拿数据，通过 `store.toggle_item()`、`store.select_all_filtered()` 改选择。选中态永远在 `AppStore.selected_item_ids`。

4. **虚拟列表**：清理页可能展示数千条，`ui/list.rs` 封装了 `uniform_list` 与行高常量（`list.rs`），`track_scroll(&handle)` 跟踪滚动。

5. **安全软件视觉组件**：`ui/security.rs`（997 行）提供 `hero_gradient`、`sidebar_gradient`、环形进度、风险徽章、光晕等；颜色全部来自 `theme::colors`，不硬编码。

6. **风险色贯穿 UI**：`RiskLevel` 通过 `labels::risk_label` 与颜色映射展示；Safe 绿、Caution 橙、Protected 红。Protected 项即使在专家模式也视觉上区别于可删项。

7. **搜索是三语的**：`labels::localized_text_matches_query` 让搜索词同时匹配当前语言与其他语言的标签，用户用中文搜 `node_modules` 或英文搜"缓存"都能命中。

8. **对话框遵循统一约定**：确认框用 `open_alert_dialog` + `button_props`（且在 `on_ok` 之前），信息框才用 `open_dialog`；按钮用内置变体 `.primary()`/默认，不用自定义底色（见 `AGENTS.md` 的五个易错点）。

9. **磁盘卷对话框异步加载**：`DiskVolumesDialog` 用 `cx.background_spawn` 拉 `list_disk_volumes`，先显示加载态再显示结果，避免阻塞 UI（`views/dashboard.rs:15-36`）。

10. **首次引导独立**：`OnboardingView` 收集语言、主题、扫描根，完成后写 `onboarding_done` 并进入主界面。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `DashboardView` | `crates/clv-app/src/views/dashboard.rs` | 总览：可回收空间、磁盘、历史、快捷入口 |
| `CleanupView` | `crates/clv-app/src/views/cleanup.rs` | 清理清单：8 桶过滤、风险、搜索、批量选择 |
| `AgentView` | `crates/clv-app/src/views/agent.rs` | Agent 项目卡：原因、栈、不活跃天数 |
| `StartupView` | `crates/clv-app/src/views/startup.rs` | 启动项列表与启停 |
| `ProcessView` | `crates/clv-app/src/views/process.rs` | 进程列表、排序、结束 |
| `LargeFilesView` | `crates/clv-app/src/views/large_files.rs` | 大文件列表与定位 |
| `AppsView` | `crates/clv-app/src/views/apps.rs` | 应用列表、详情、残留勾选、卸载 |
| `SettingsView` | `crates/clv-app/src/views/settings.rs` | 设置表单、扫描根、自定义规则、回收区 |
| `OnboardingView` | `crates/clv-app/src/views/onboarding.rs` | 首次引导 |
| `ui::security` | `crates/clv-app/src/ui/security.rs` | 渐变、光晕、环形进度、风险徽章 |
| `ui::list` | `crates/clv-app/src/ui/list.rs` | 虚拟列表与行高 |
| `ui::text` | `crates/clv-app/src/ui/text.rs` | 文本截断与格式化 |
| `ui::controls` | `crates/clv-app/src/ui/controls.rs` | 小型控件 |
| `ui::icons` | `crates/clv-app/src/ui/icons.rs` | 图标常量 |

页面规模差异很大：`CleanupView` 约 1722 行、`AppsView` 约 1404 行、`SettingsView` 约 1180 行，而 `OnboardingView` 只有 315 行。这不是代码质量问题，而是任务复杂度差异——清理页要处理过滤、批量选择、风险提示、恢复入口，天然比引导页复杂。

## 内部数据流

```mermaid
flowchart TD
    A["AppStore（单一状态）"] --> B["ClvApp 选中当前 AppPage"]
    B --> C["对应 View::render"]
    C --> D["查询：filtered_indices / stats / selected"]
    D --> E["渲染列表 / 卡片 / 图表"]
    E --> F{"用户交互"}
    F -->|"点击行"| G["store.toggle_item"]
    F -->|"全选"| H["store.select_all_filtered"]
    F -->|"清理"| I["store.run_cleanup"]
    F -->|"导航"| J["store.set_page"]
    G --> K["cx.notify → 重渲染"]
    H --> K
    I --> L["后台线程 + 轮询"]
    L --> A
    J --> B
```

**关键步骤说明**：

1. `ClvApp` 根据 `store.current_page` 选择视图；视图构造时持有 `Entity<AppStore>` 的克隆，渲染时读取。
2. 所有选择操作都经过 `AppStore`，因此\"当前页勾选\"与\"全局勾选\"的差异由 store 统一处理（`visible_selected_items` vs `selected_items`）。
3. 清理动作返回 `bool`（是否成功启动），视图据此决定是否关闭对话框或显示提示。
4. 后台任务的进度通过 `AppStore` 通知，视图被动重渲染，不需要自己轮询。

## 关键接口与扩展点

- **新增页面**：`AppPage` 变体 + `ClvApp` 视图槽 + 侧栏项 + 导航 action + `views/mod.rs` 注册。
- **新增风险展示**：优先复用 `security.rs` 的徽章组件；颜色从 `theme::colors` 取，不要硬编码。
- **新增列表**：用 `ui::list` 的虚拟列表封装；行高用常量，避免每行测量。
- **新增对话框**：确认类必须 `open_alert_dialog`；`button_props` 必须在 `on_ok` 之前；文案用 `I18n::dialog_ok()`/`dialog_cancel()`。
- **新增搜索维度**：在 `filtered_indices` 里加条件，搜索匹配用 `localized_text_matches_query`。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| `AppStore` | 依赖 | 查询与编排方法 | 唯一状态来源 |
| 领域模型 | 依赖 | `ScanItem`、`RiskLevel`、`CleanupBucket`、`AgentProject` | 展示数据 |
| 平台层 | 依赖 | `DiskVolume`、`ProcessInfo`、`StartupItem` | 只读展示 |
| 国际化 | 依赖 | `I18n`、`labels::*` | 全部文案 |
| 主题 | 依赖 | `theme::colors`、`corner` | 视觉 token |
| 应用外壳 | 被依赖 | 视图实体 | 页面路由 |

## 跨模块协作场景

**在\"清理页\"中**：视图从 store 拿过滤后的索引与统计，渲染虚拟列表；用户勾选触发 `toggle_item`；点击清理调用 `run_cleanup`，然后显示进度/结果对话框。清理完成后 store 通知，视图自动反映新的条目列表与选择状态。

**在\"应用页\"中**：视图展示应用列表；选中应用后展示详情（本体 + 残留按质量分组）；\"卸载\"调用 `run_app_uninstaller`，视图显示卸载器结果；残留勾选走 `set_app_item_selected`。

**在\"设置页\"中**：表单直接编辑 `AppSettings`；保存调用 `update_settings`，store 负责落盘、切换语言/主题、必要时重扫。回收区管理调用 `purge_trash` / `undo_last_cleanup`。

**在\"仪表盘\"中**：展示可回收空间、磁盘用量、最近清理历史、快捷入口；磁盘卷详情用异步对话框加载。

## 性能考量

- **虚拟列表**：清理页与进程页只渲染可视行，避免数千个元素。
- **懒加载视图**：减少启动构造。
- **`notify_progress_only`**：进度更新不重建整棵树。
- **异步副作用**：磁盘卷、启动项等慢查询用 `background_spawn`，不阻塞渲染。
- **搜索在索引层**：`filtered_indices` 返回索引而不是克隆条目，减少分配。

## 实现亮点

最值得学习的是**\"视觉语言与风险语义绑定\"**。颜色不是为了好看，而是为了传达可删性：Safe 用绿、Caution 用橙、Protected 用红，且这套映射在清理页、应用页、Agent 页一致。用户不需要读文案就能判断\"这一行能不能动\"。这种一致性比任何单个页面的精致度都重要。

第二个亮点是**对话框的两个形态被明确区分**。`open_dialog` 只渲染标题、正文和关闭按钮；`open_alert_dialog` 才会渲染 `button_props` 生成的底部按钮。项目把这个差异写进 `AGENTS.md`，并用\"确认框必须用 alert\"作为硬约束，避免出现\"弹窗没有确认按钮\"这种低级但致命的问题。

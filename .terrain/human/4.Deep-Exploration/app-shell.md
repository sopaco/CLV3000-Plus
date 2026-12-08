# 应用外壳、状态与托盘

**模块路径**：`crates/clv-app/src/main.rs`、`app/{mod,state,shell,hud}.rs`、`tray.rs`、`services/{scan,cleanup,apps}.rs`、`actions.rs`、`platform.rs`
**生成日期**：2026-12-06

---

## 这个模块在做什么

这是把\"一个能跑扫描的库\"变成\"一个能双击打开的桌面应用\"的那一层。它负责窗口创建与生命周期、页面导航、全局状态、进度反馈、系统托盘、快捷键、日志与崩溃兜底——以及把所有领域操作包进后台线程的那层胶水。

它最核心的设计是**单一状态容器 `AppStore`**：9 个视图不各自持有状态，而是读同一个 `Entity<AppStore>` 并通过它的方法修改。这让\"清理后同步应用报告\"\"切换语言后全局刷新\"这类跨页面一致性变得自然，也带来一个代价——`AppStore` 膨胀到了约 50 个字段。

## 核心功能点

1. **窗口生命周期集中管理**：`MAIN_WINDOW` 保存唯一主窗口句柄；`tracked_window()` 在 `cx.active_window()` 返回 `None`（应用非前台）时兜底；macOS 关闭最后一个窗口不退出，靠托盘与 `on_reopen` 的 `ensure_main_window` 恢复（`main.rs:31-97`）。

2. **关窗必须延迟执行**：`close_active_window` 用 `cx.defer(move |cx| handle.update(...))`，因为 action 派发时窗口正被 `take()` 出 `App::windows`，直接 `update` 会取不到（`main.rs:226-241`）。这是 `AGENTS.md` 里专门记录的坑。

3. **启动参数**：`--minimized` 常驻托盘不打开窗口（开机自启用）；`--scan` 开窗后立即扫描（提权重启用）（`main.rs:112-174`）。Linux 没有托盘后端，`--minimized` 在 Linux 上被忽略（`main.rs:120`），否则进程会变成没有任何入口的孤儿。

4. **全局快捷键与菜单**：F5 扫描、Ctrl+1..8 导航、⌘W/Ctrl+W 关窗；macOS 有 File（导出报告/恢复上次清理/打开诊断目录）与 Window 菜单（`main.rs:372-378`）。

5. **`ClvApp` 懒加载视图**：持有 `store`、`ProgressHud`、9 个 `Option<Entity<View>>`，首次进入某页才构造视图（`app/mod.rs:25-41`）。侧栏 88px，页面切换有过渡动画。Linux 上「应用清理」与「启动项」两个导航项用 `cfg!` 条件隐藏（`app/mod.rs:327-356`）——`AppPage` 枚举本身不变，只是没有入口，因为这两个页面在 Linux 上没有可用的数据源。

6. **`AppStore` 是状态 + 编排器**：忙门、取消令牌、选择集、过滤器、应用扫描状态、托盘请求轮询、周报提醒、状态消息 TTL、磁盘用量、回收区统计，全在这里（`state.rs:189-259`）。

7. **服务桥接统一形态**：`spawn_scan` / `spawn_cleanup` / `spawn_app_scan` 都是\"起线程 + `sync_channel(64)` + `poll_*` 折叠\"。以扫描为例：工作线程把 `Progress` 用 `try_send` 丢进通道（满了就丢），`Done` 用 `send` 保证送达；`poll_scan` 一次取出所有积压消息，只保留最新进度（`services/scan.rs:20-61`）。

8. **轮询频率按敏感度区分**：扫描 200ms、清理 80ms、应用扫描相近；`ProgressHud` 订阅 store 但只随进度字段刷新（`state.rs:696`）。

9. **托盘三动作**：打开、扫描、退出；`TrayController` 用 `tray-icon` + `muda`，pending slot 每 250ms 轮询；托盘扫描通过 `SCAN_REQUESTED` 原子标志转交给 UI（`tray.rs:11-40`）。Linux 上不安装托盘：`tray-icon`/`muda` 会构建 GTK 菜单，需要 `gtk::init` 和运行中的 GTK 主循环，而 GPUI 自己持有事件循环，强行创建会 panic；因此 `tray_pending()` 在 Linux 上直接跳过安装，等有 StatusNotifier 后端再补（`main.rs:58-76`）。

10. **日志与崩溃兜底**：release 也写 `diagnostics/clv3000-plus.log`，2MB 轮转；`panic = "abort"` 下 panic hook 在 abort 前写 `crash-<stamp>.txt`（`main.rs:381-460`）。

11. **窗口 app id 与任务栏归并**：`window_options` 显式设置 `app_id = "clv3000-plus"`（`main.rs:187-195`）。X11 下它写入 `WM_CLASS`，Wayland 下写入 `xdg_toplevel.app_id`，必须与打包脚本产出的 `clv3000-plus.desktop` 同名；否则点击启动图标会被桌面环境当成一个新应用另起进程，任务栏出现重复条目。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `main` | `crates/clv-app/src/main.rs:112` | 入口：日志、托盘、action 绑定、开窗 |
| `MAIN_WINDOW` | `crates/clv-app/src/main.rs:34` | 唯一主窗口句柄 |
| `APP_STORE` | `crates/clv-app/src/main.rs:38` | 全局 store 句柄，供 action 使用 |
| `close_active_window` | `crates/clv-app/src/main.rs:226` | 延迟关窗 |
| `window_options` | `crates/clv-app/src/main.rs:176` | 窗口尺寸与 `app_id`（任务栏归并） |
| `ClvApp` | `crates/clv-app/src/app/mod.rs:25` | 根视图、导航、侧栏、状态栏 |
| `AppStore` | `crates/clv-app/src/app/state.rs:189` | 全局状态与编排 |
| `AppPage` | `crates/clv-app/src/app/state.rs:50` | 9 个页面枚举 |
| `CleanupScope` | `crates/clv-app/src/app/state.rs:118` | 8 个清理桶过滤器 |
| `start_scan` | `crates/clv-app/src/app/state.rs:1370` | 扫描编排（忙门/取消/收尾） |
| `run_cleanup` | `crates/clv-app/src/app/state.rs:1484` | 仅清理可见勾选 |
| `run_cleanup_all` | `crates/clv-app/src/app/state.rs:1493` | 显式全量清理 |
| `start_app_scan` | `crates/clv-app/src/app/state.rs:1177` | 应用扫描编排 |
| `run_app_uninstaller` | `crates/clv-app/src/app/state.rs:1834` | 官方卸载 + 状态对齐 |
| `ProgressHud` | `crates/clv-app/src/app/hud.rs` | 独立进度刷新 |
| `TrayController` | `crates/clv-app/src/tray.rs:34` | 托盘安装与菜单 |
| `spawn_scan` / `poll_scan` | `crates/clv-app/src/services/scan.rs:20`、`47` | 扫描线程桥 |
| `spawn_cleanup` | `crates/clv-app/src/services/cleanup.rs` | 清理线程桥（含注册表分流） |
| `spawn_app_scan` | `crates/clv-app/src/services/apps.rs` | 应用扫描线程桥 |

`AppStore` 的方法可以分成三类：**查询**（`cleanup_view_stats`、`filtered_indices`、`visible_selected_items`）、**选择操作**（`toggle_item`、`select_all_filtered`）、**编排**（`start_scan`、`run_cleanup`、`request_elevation`）。视图只调用前两类或第三类，从不直接 `std::thread::spawn`。

## 内部数据流

```mermaid
flowchart TD
    A["main()"] --> B["init_tracing / panic hook"]
    B --> C["托盘安装"]
    C --> D["绑定 actions（F5 / Ctrl+1..8 / ⌘W）"]
    D --> E["open_main_window"]
    E --> F["ClvApp::new(store)"]
    F --> G["AppStore::new<br/>加载设置、历史、上次报告"]
    G --> H["视图按需构造"]
    H --> I{"用户操作"}
    I -->|"扫描"| J["start_scan → spawn_scan"]
    I -->|"清理"| K["run_cleanup → spawn_cleanup"]
    I -->|"应用扫描"| L["start_app_scan → spawn_app_scan"]
    I -->|"导航"| M["set_page → 懒加载视图"]
    J --> N["poll_scan 200ms"]
    K --> O["poll_cleanup 80ms"]
    L --> P["poll_app_scan"]
    N --> Q["更新 AppStore + 通知视图"]
    O --> Q
    P --> Q
    Q --> R["ProgressHud 仅进度刷新"]
```

**关键步骤说明**：

1. `main` 先初始化日志与 panic hook，再装托盘——如果托盘失败只记 warning，不影响主功能；Linux 上这一步被整段跳过，所以不存在\"托盘失败\"这条路径。
2. action 绑定发生在窗口创建前，因为 GPUI 的快捷键是应用级的；导航 action 通过 `with_app_store` 修改 store 并 `notify`。
3. `AppStore::new` 会加载设置、UI 会话、上次扫描报告、清理历史、回收区统计，并恢复 `selected_item_ids`——如果上次保存的是 `None`，则按 Safe 项重新预勾。
4. 视图首次进入某页才构造，减少启动时的构造开销；切换页面时旧视图保留在 `Option` 里，避免来回切换重复构造。
5. 轮询循环在 `start_*` 里用 `cx.spawn` 启动，`Done` 后复位 `scanning`/`cleaning` 标志并做收尾（默认勾选、落盘、重算 Agent、同步 app 报告）。

## 关键接口与扩展点

- **新增页面**：`AppPage` 加变体 + `title`/`index`/`from_index`/`transition_key` + `ClvApp` 的视图槽 + 侧栏项 + 导航 action + 快捷键（如需要）。
- **新增后台任务**：仿照 `services/scan.rs` 写一个 `spawn_*`/`poll_*`，在 `AppStore` 加状态字段与轮询循环，不要直接在视图里起线程。
- **新增托盘动作**：`TrayAction` 加变体 + 菜单项 + `poll_tray` 分支。
- **新增设置项**：`AppSettings` 加字段 + 设置页控件 + `update_settings` 触发必要的重扫/主题切换。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| `clv-core` | 依赖 | `AppSettings`、`Scanner`、`CleanupExecutor`、`scan_apps`、`detect_agent_projects` | 全部领域能力 |
| `clv-platform` | 依赖 | 磁盘、进程、启动项、提权、卸载器、注册表清理 | OS 能力 |
| 视图 | 被依赖 | `AppStore` 查询与选择方法 | 只读状态 |
| 托盘 | 内部 | `TRAY_PENDING`、`SCAN_REQUESTED` | 跨线程请求 |
| i18n / 主题 | 依赖 | `I18n`、`apply_theme` | 全局语言与皮肤 |
| 持久化 | 依赖 | `save_settings`、`load_last_scan`、`CleanupHistory` | 启动恢复与落盘 |

## 跨模块协作场景

**在\"启动\"中**：`main` 读设置 → 决定语言与主题 → 决定是否 `--minimized` → 创建窗口 → `AppStore::new` 恢复上次报告与选择 → 如果 `--scan` 则立即 `start_scan`。

**在\"扫描\"中**：视图调用 `store.start_scan(cx)`；`AppStore` 检查忙门、重置进度、创建取消令牌、调 `spawn_scan`，然后 `cx.spawn` 轮询。完成后 `AppStore` 计算默认勾选、落盘、通知。

**在\"清理\"中**：视图调用 `run_cleanup`；`AppStore` 取 `visible_selected_items`、跨卷预检、调 `spawn_cleanup`；`Done` 后重载历史、移除已清项、重算 Agent、同步 `app_report`、刷新磁盘。

**在\"托盘\"中**：托盘线程把动作写进 pending slot 或 `SCAN_REQUESTED`；UI 每 250ms 轮询一次，转化为 `set_page` / `start_scan` / `quit`。

## 性能考量

- **懒加载视图**：启动只构造 Dashboard（或当前页），其余按需。
- **双粒度通知**：`cx.notify()` 重建整棵树，`notify_progress_only()` 只刷 HUD；扫描期间绝大多数更新走后者。
- **进度合并**：`poll_*` 一次清空通道，只保留最新进度，避免积压消息逐条重绘。
- **有界通道**：64 容量 + `try_send`，扫描大目录时进度自然丢弃而不是堆积。
- **状态消息 TTL**：临时提示到期自动清除，不需要定时器持锁。

## 实现亮点

最值得学习的是**\"状态只在一个地方\"的纪律**。视图不持有\"我正在扫描吗\"这类标志，而是每次渲染都问 `AppStore`。这让取消、重试、页面切换、托盘触发扫描这些路径不会出现\"两个视图对同一件事有不同看法\"。代价是 `AppStore` 很大，但它换来的是可推理性。

第二个亮点是**关窗的 `cx.defer` 处理**。这是一个非常隐蔽的框架细节：action 派发期间窗口被临时移出槽位，直接 `update` 会失败且错误可能被忽略，表现为\"点了关窗没反应\"。作者不仅修了，还把这个坑写进了 `AGENTS.md`，让后来者不用再踩一次。

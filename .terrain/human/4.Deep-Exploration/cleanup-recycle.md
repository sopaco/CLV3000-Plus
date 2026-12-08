# 清理执行器与回收区

**模块路径**：`crates/clv-core/src/cleanup.rs`（约 78KB）
**生成日期**：2026-12-06

---

## 这个模块在做什么

这个模块是产品的"最后一道闸"和"临时仓库"。前者指 `CleanupExecutor`：任何一条路径在真正被移动之前，都必须重新证明自己仍然是当初被扫描到的那条路径、仍然在允许的范围内、仍然不是系统文件。后者指回收区：所有"删除"实际上都是移入 `data_local_dir()/trash`，并配套一份放在回收区外部的索引与历史，保证用户随时可以恢复。

它的设计哲学可以用一句话概括：**不信任任何上游数据**。扫描报告可能是几小时前的，UI 的勾选可能来自另一个过滤器，路径可能在这期间被替换成符号链接。所以执行器把每个条目都当成"可疑对象"重新审一遍。

## 核心功能点

1. **七道静态校验**：`validate_item` 检查绝对路径、组件数 ≥3、无 `..`/`.`、稳定 id 非空、拒绝 `SystemAdvisor`、拒绝 `is_destructive_system_path`、拒绝 home 本身、拒绝回收区内、allowed roots、拒绝符号链接（`cleanup.rs:436-485`）。

2. **写盘前动态复核**：`revalidate_before_remove` 重新 `symlink_metadata`、再查系统路径、并对少量选中项做 `canonicalize` 逃逸检查（`cleanup.rs:490-507`）。这是针对 TOCTOU 的防御。

3. **实测尺寸而非信任快照**：`actual_on_disk_size` 在删除前重新计算占用，因为扫描时的大目录可能被 `DIR_SIZE_MAX_ENTRIES` 截断（`cleanup.rs:1361`）。

4. **安装包 fail-closed**：`installer_refusal` 在没有验证器时返回拒绝原因，而不是放行（`cleanup.rs:509-517`）。扫描到点击之间可能新装了引用该包的软件。

5. **目录占用降级**：Windows 上目录被其他进程持有时，整体移动/删除必然失败；执行器改为 `sweep_dir` 逐项删除，保留仍被锁的条目，并只为整次 sweep 写一次索引（`cleanup.rs:687-720`）。

6. **回收区与索引分离**：`TrashIndex` 存在回收区的父目录（`clv_trash_index.json`），记录每个回收项的时间戳、原路径、大小。这样"清空回收区"不会把年龄证据一起清掉（`cleanup.rs:218-243`）。

7. **历史裁剪保留 provenance**：`CleanupHistory::prune_old` 只删除 90 天前**且回收文件已不存在**的记录。只要文件还在，记录就必须保留，否则年龄判定和恢复都会失去依据（`cleanup.rs:136-143`）。

8. **dry-run 也跑全套校验**：`settings.dry_run` 时仍执行存在性、校验、实测、复核，只是最后把结果放进 `preview`，不碰文件系统、不写历史（`cleanup.rs:651-663`）。

9. **原子写**：`atomic_write` 用同目录临时文件 + rename，Windows 上先删目标再 rename，避免中断产生截断的配置文件（`cleanup.rs:285-298`）。

10. **恢复与清空**：`restore_trashed` 按 `TrashedEntryKind` 分流——文件 move 回原路径，注册表项 `reg import`；`purge_all_trash` / `purge_old_trash` / `trash_usage` 提供回收区生命周期管理。

## 关键组件

| 组件/类型 | 文件路径 | 核心职责 |
|---|---|---|
| `CleanupExecutor` | `crates/clv-core/src/cleanup.rs:356` | 执行器，builder 注入回收区、允许根、提权状态、安装包验证器 |
| `validate_item` | `crates/clv-core/src/cleanup.rs:436` | 静态七道闸 |
| `revalidate_before_remove` | `crates/clv-core/src/cleanup.rs:490` | 写盘前动态复核 |
| `execute_cancellable` | `crates/clv-core/src/cleanup.rs:526` | 主循环，含 dry-run 与占用降级 |
| `CleanupReport` | `crates/clv-core/src/cleanup.rs:24` | 结果：释放字节、成功、失败、受保护、需提权、回收项 |
| `TrashedEntry` | `crates/clv-core/src/cleanup.rs:49` | 可恢复项，含 `kind` 区分文件/注册表 |
| `CleanupHistory` | `crates/clv-core/src/cleanup.rs:102` | 历史记录，90 天裁剪但保留仍有文件的记录 |
| `TrashIndex` | `crates/clv-core/src/cleanup.rs:226` | 回收项年龄证据，存于回收区外 |
| `cleanup_allowed_roots` | `crates/clv-core/src/cleanup.rs:305` | 允许根计算：扫描根 + home + /Applications + Installer |
| `restore_trashed` | `crates/clv-core/src/cleanup.rs:1301` | 恢复单条 |
| `purge_all_trash` / `purge_old_trash` | `crates/clv-core/src/cleanup.rs:1262`、`1160` | 清空/按保留期清理 |
| `atomic_write` | `crates/clv-core/src/cleanup.rs:285` | 原子写入 |

`CleanupExecutor` 的 builder 设计是理解这个模块的关键。四个 `with_*` 方法分别对应四个"不应该硬编码在核心里的决策"：回收区位置（测试注入临时目录）、允许根本（生产与测试不同）、提权状态（只有 Windows 有意义）、安装包验证器（平台能力）。默认值都选得"对测试友好、对生产保守"——比如 `elevated` 默认 `true`，并且 `needs_elevation` 现在带 `cfg!(windows)` 守卫（`cleanup.rs:1004-1010`），非 Windows 主机不会再被建议"以管理员身份重启"。

## 内部数据流

```mermaid
flowchart TD
    A["items: Vec<ScanItem>"] --> B["过滤 Protected（非专家模式）"]
    B --> C{"逐项"}
    C --> D{"路径还存在?"}
    D -->|"否"| E["仅从 UI 移除<br/>不计入释放"]
    D -->|"是"| F["validate_item"]
    F -->|"拒绝"| G["protected + 可能 elevation_required"]
    F -->|"通过"| H["actual_on_disk_size"]
    H --> I["revalidate_before_remove"]
    I -->|"拒绝"| G
    I -->|"通过"| J{"InstallerCache?"}
    J -->|"是"| K["installer_refusal"]
    K -->|"拒绝"| G
    J -->|"否"| L{"dry_run?"}
    K -->|"通过"| L
    L -->|"是"| M["preview + freed_bytes"]
    L -->|"否"| N["remove_path"]
    N -->|"成功"| O["trashed + TrashIndex"]
    N -->|"目录占用"| P["sweep_dir 逐项"]
    P --> Q{"有任何移除?"}
    Q -->|"是"| O
    Q -->|"否"| R["failed"]
    N -->|"其他错误"| R
    O --> C
    M --> C
    G --> C
    E --> C
    R --> C
    C -->|"结束"| S["CleanupReport"]
    S --> T["persist_cleanup_history"]
```

**关键步骤说明**：

1. `runnable` 过滤先排除"Protected 且非专家模式"的条目，`total` 用于进度分母。
2. 路径不存在时只从 UI 移除，不计入释放字节——否则会虚报成果。
3. 校验失败被归入 `protected` 而不是 `failed`，因为这不是"删除出错"，而是"策略拒绝"。UI 对两者的措辞和可操作项不同。
4. 安装包类别在 dry-run 之前单独复检，因为"包是否仍被引用"是删除的前提，不是副作用。
5. `remove_path` 失败且错误是"目录被占用"时，降级为逐项 sweep；如果 sweep 一个都没删掉，才记为真实失败。
6. 历史持久化在工作线程完成，`AppStore` 收到 `Done` 后只做 `CleanupHistory::load()`，避免"窗口关闭导致撤销信息丢失"。

## 关键接口与扩展点

- **注入回收区**：`with_trash_root(PathBuf)`，测试用临时目录，生产用 `trash_dir()`。
- **注入允许根**：`with_allowed_roots(Vec<PathBuf>)`，空列表表示不限制（仅测试），生产由 `cleanup_allowed_roots` 计算。
- **注入提权状态**：`with_elevated(bool)`，只影响失败分类，绝不放宽安全校验。
- **注入安装包验证器**：`with_installer_verifier(F)`，签名是 `Fn(&ScanItem) -> Result<(), String> + Send + Sync`，由 `clv-platform` 提供。
- **新增可恢复类型**：`TrashedEntryKind` 目前有 `File` 与 `RegistryKey`，新增类型需要在 `restore_trashed` 里加分支。
- **调整回收策略**：`soft_delete` 与 `soft_delete_days` 控制；跨卷复制由 `MountTable` 预检。

## 与其他模块的交互

| 交互模块 | 方向 | 接口/协议 | 说明 |
|---|---|---|---|
| 领域模型 | 依赖 | `ScanItem`、`RiskLevel`、`CleanupCategory` | 校验与分类依据 |
| 规则表与设置 | 依赖 | `AppSettings`、`trash_dir`、`is_destructive_system_path` | 干跑、专家模式、保留期、保护路径 |
| 平台适配层 | 被依赖 | `verify_installer_item`、`reg export/import`、`MountTable` | 安装包复检、注册表备份、跨卷预检 |
| 应用外壳 | 被调用 | `spawn_cleanup` → `execute_cancellable` | 线程桥接与进度轮询 |
| 应用卸载域 | 被复用 | `ScanItem` 管线 | 本体与残留走同一执行器 |
| Windows 安装包 | 依赖 | `InstallerVerifier` | fail-closed 的二次校验 |
| 视图 | 被依赖 | `CleanupReport`、`TrashedEntry` | 失败分类、恢复列表 |

## 跨模块协作场景

**在"主清理"中**：`AppStore::run_cleanup` 把可见勾选项交给 `spawn_cleanup`；`services/cleanup.rs` 先分流注册表项，再把文件项交给执行器；执行器逐项校验、移动、写索引；工作线程最后写历史。

**在"注册表清理"中**：`RegistryLeftover` 不进文件回收管线，而是由 `clv_platform::clean_registry_keys` 处理：先 `reg export` 备份到回收区，再删除键；备份路径作为 `TrashedEntryKind::RegistryKey` 的 `trash_path`，恢复时用 `reg import`。

**在"撤销"中**：`restore_trashed` 直接消费 `TrashedEntry`，根据 `kind` 分流；成功后 `forget_trash_entries` 更新索引。`AppStore::undo_last_cleanup` 是它的 UI 入口。

**在"应用一键卸载"中**：`uninstall_and_clean_app` 先跑官方卸载器，再把本体与勾选残留合并成 `Vec<ScanItem>` 交给同一个执行器。这意味着应用清理不需要第二套回收/恢复逻辑。

## 性能考量

- **进度反馈**：每个条目上报一次 `CleanupProgress`（已完成/总数/当前路径/已释放字节），UI 80ms 轮询一次，比扫描更频繁，因为用户对"正在删哪个文件"更敏感。
- **sweep 的索引合并**：目录被占用时可能产生数百次移动，如果每次写一次 `TrashIndex` 会造成大量小 IO；所以整次 sweep 只写一次（`cleanup.rs:709-718`）。
- **实测尺寸的成本**：只对选中项做，数量有限；相比"虚报释放字节"，这个成本值得。
- **原子写的代价**：每次设置/历史写入都产生一次临时文件 + rename；频率很低（用户操作触发），可以接受。

## 实现亮点

最值得学习的是**"受保护"与"失败"的语义区分**。大多数清理工具把所有没删掉的东西都叫"失败"，用户看到"3 个失败"却不知道该怎么办。这里把失败拆成三类：`protected`（OS 或策略拒绝，用户需要换工具或提权）、`elevation_required`（只差管理员令牌，UI 直接给重启按钮）、`failed`（真实错误，需要看原因）。`elevation_required` 只在 Windows 上出现；Linux 的权限拒绝归入 `failed` 并保留系统错误信息，因为本应用没有 `runas` 这类图形化提权路径。这个区分让错误信息从"报丧"变成"下一步该做什么"。

第二个亮点是**回收项年龄的证据链**。`fs::rename` 保留源 mtime，所以"按文件年龄清理回收区"是一个陷阱：今天移入的两年前 `target/` 会被立刻判为过期。作者用 `TrashIndex` + `CleanupHistory` 双源记录"移入时间"，并把索引放在回收区外，从根上避免了这个问题（`cleanup.rs:218-224`）。

第三个亮点是**dry-run 的严格性**。很多工具的 dry-run 只打印"将要删除"，跳过了校验；这里的 dry-run 仍然跑完全部校验与实测，只是不落盘。这让用户预览到的结果与真实执行高度一致。

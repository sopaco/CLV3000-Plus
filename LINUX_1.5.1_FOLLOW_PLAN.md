# Linux 版跟随 1.5.1 方案

> 目标：把 `dev_linux`（基于 1.3.1 的 Linux 专用适配）跟随到 Windows 版 `1.5.1`，
> 产出一个功能对齐、Linux 语义正确、可发布（tar.gz / deb / Flatpak）的 `linux-1.5.1`。
>
> 本文的结论不是"推测"：文中的冲突清单、测试失败、运行时缺陷均在本机
> （aarch64 / Ubuntu / GNOME / Wayland）对 tag `1.5.1` 做了实测验证，见 §4。

---

## 0. 结论（TL;DR）

1. **可以跟随，且不需要重写**：`1.5.1` 在 Linux 上**能编译**（`cargo check -p clv-app` 通过），
   `clv-platform` 12/12、`clv-app` 53/53 测试通过，核心层只有 7 个测试失败（6 个是平台断言没加 `cfg`，
   1 个是真实缺陷）。
2. **真正的风险不是合并冲突，而是 3 个"语义回归"**（合并后能编译、但 Linux 功能不可用）：
   - `P0-1` `/home` 被当成系统路径 → 扫描把家目录下所有条目丢弃、执行期一律拒绝；
   - `P0-2` 每卷回收区在 Linux 上把 `/tmp`、`/run/user/*`、`/dev/shm` 解析成 `/.clv-trash`，
     普通用户必然 `CreateFailed(Permission denied)`，而 1.5.1 把 `soft_delete` 默认改成了 `true`；
   - `P0-3` `env_temp_dir()` 丢了 `TMPDIR` / `/tmp` / Flatpak 语义，Linux 的 `$TEMP` 规则与 `/tmp`
     热点扫描会失效。
3. **冲突只有 8 个文件**（`.terrain` 生成物 2 个 + 6 个源码/清单），另有 1 处**规则编号冲突**
   （Linux 的 R219–R223 与 1.5.1 新增的 R219/R220 撞号），需要重排 + 设置迁移。
4. 建议做法：**merge（不 rebase）** → 解决冲突 → **按 §3 清单把 Linux 适配逐条回填** →
   修 P0 + 编号 → 测试/冒烟 → 打 tag `linux-1.5.1`。预计 P0 半天到 1 天，P1 半天，P2 可选。

---

## 1. 分支与基线

```
37a07b2  ← merge-base（dev_linux 从这里切出，已含 1.3.1-SP2）
   ├── dev_linux: ffe9ec1 add support to linux → … → 6819937 (linux-1.3.1-SP2)
   └── dev:       37a07b2 → 54a71c3 → 8f8c3f3 → 34dd22d (tag 1.5.1)
```

| 对比 | 规模 | 说明 |
|------|------|------|
| `37a07b2..1.5.1` | 66 文件，+21,786 / −3,605 | 上游功能增量 |
| `37a07b2..dev_linux` | 40 文件，+1,362 / −249 | Linux 适配资产（必须保住） |

上游新增模块（全部为纯 Rust，Linux 可编译）：

| 文件 | 行数 | 作用 |
|------|------|------|
| `crates/clv-platform/src/trash.rs` | 618 | 每卷回收区定位（Unix 用 `st_dev`，Windows 用卷序列号） |
| `crates/clv-core/src/history.rs` | 1405 | 操作历史 / 还原 / 过期清理 |
| `crates/clv-core/src/analysis.rs` | 866 | 磁盘空间分析（逐层测量） |
| `crates/clv-core/src/analysis_snapshots.rs` | 566 | 分析快照（与上次对比出"增减量"） |
| `crates/clv-core/src/treemap.rs` | 217 | 分析页矩形树图布局 |
| `crates/clv-core/src/privacy.rs` | 716 | 隐私清理（agent 会话 / shell 历史 / Windows 最近项） |
| `crates/clv-core/src/orphan_policy.rs` | 405 | 孤儿残留子目录白名单策略（macOS 槽位） |
| `crates/clv-core/src/running_apps.rs` | 309 | 清理前"这些应用可能正占用"的提醒（纯分类，无平台依赖） |
| `crates/clv-core/src/settings/exclusions.rs` | 269 | 排除路径 3 作用域（Cleanup / LargeFiles / Analysis） |
| `crates/clv-app/src/views/analysis.rs` | 2411 | 磁盘空间分析页 |
| `crates/clv-app/src/views/privacy.rs` | 489 | 隐私清理页 |
| `crates/clv-app/src/views/about.rs` | 446 | 关于页（版本 / 系统信息 / 链接） |

---

## 2. 1.5.1 的功能与交互增量（Linux 视角）

### 2.1 能力矩阵

| 能力 | 上游落点 | Linux 现状判定 |
|------|----------|----------------|
| 清理默认可恢复（`soft_delete=true`、保留 N 天、schema v3 迁移） | `settings/mod.rs`（`SETTINGS_SCHEMA_VERSION=3`） | **需要 P0-2 才能真的可用**（默认软删除 → 直接踩每卷回收区缺陷） |
| 每卷回收区 + 按卷展示 + 未挂载卷 + 还原/清理 | `clv-platform/trash.rs`、`views/dashboard.rs`、`app/state.rs` | **需按 Linux 重写卷判定**（P0-2），UI 直接复用 |
| 执行期复核排除路径 / `is_under` / `paths_overlap` / 规则受保护子目录 | `cleanup.rs`、`paths.rs`、`settings/rule.rs` | 直接可用 |
| 排除路径编辑器（3 作用域、绝对路径校验） | `settings/exclusions.rs`、`views/settings.rs` | 直接可用（目录选择框走 `rfd` → xdg-portal，Flatpak 兼容） |
| 磁盘空间分析（矩形树图 + 逐层下钻 + 快照增减 + 删除标记项） | `views/analysis.rs`、`analysis.rs`、`treemap.rs` | 直接可用；根固定 `$HOME`，删除走 `CleanupCategory::AnalysisItem` + 允许根 `home` |
| 隐私清理 | `privacy.rs`、`views/privacy.rs` | **部分可用**：agent 会话（`~/.claude`、`~/.codex`）与 `bash/zsh/fish/python/psql` 历史有；`RecentFiles`/PowerShell 在 Linux 恒为空，UI 需隐藏或标注"不适用" |
| 关于页 | `views/about.rs` | 直接可用（`sysinfo` 取系统信息） |
| 清理页重构、操作结果语义（Failed/Partial/Cancelled 决定 toast 颜色）、运行中应用提醒 | `views/cleanup.rs`、`running_apps.rs`、`i18n` | 直接可用 |
| 主题/间距/层次 token（`space`、`elevation`、对比度回归测试） | `theme.rs`、`ui/security.rs` | 直接可用 |
| 孤儿残留收窄（只列缓存/日志子目录） | `orphan_policy.rs`、`apps.rs`、`orphans*.rs` | **不适用**：槽位表是 macOS 专属；Linux 侧 Apps 入口本就隐藏 |
| 进程页 `sysinfo` 化 / 启动项细化 / 大文件细化 | `views/process.rs`、`views/startup.rs` | 进程、大文件可用；启动项在 Linux 无后端（入口已隐藏） |

### 2.2 交互层面的变化（需要在 Linux 上验证观感）

- 侧栏新增 **Analysis（分析）** 与 **Privacy（隐私）** 两个入口；位置在"清理工具"组内。
- 清理页从"清单"改为分桶卡片，新增：选择集、逐卷回收区行、还原列表、dry-run/永久删除语义、
  失败分类（`Partial` / `Cancelled` / `Skipped` 不再显示绿色"完成"toast）。
- Dashboard 改为 hero + 快捷磁贴 + 最近操作 + 回收区卡片 + 健康环。
- 设置页新增：软删除开关 + 保留天数、排除路径编辑器、扫描预算/深度等数值输入。
- 分析页有整套新的空态/加载态/悬停态；隐私页有独立的确认对话框（**Enter 默认取消**）。

---

## 3. Linux 适配资产清单（合并后必须逐条回填）

来自 `dev_linux` 的 6 个提交，按"合并后是否需要人工干预"分类。

| # | 内容 | 位置 | 合并后状态（dry-run 实测） | 动作 |
|---|------|------|---------------------------|------|
| L1 | 平台分表：`is_protected_unix_path` / `is_destructive_unix_path` 拆 macOS / Linux 两份 | `clv-core/src/paths.rs` | git **自动合并正确**（`#[cfg(target_os="macos")]` + `#[cfg(all(not(windows),not(macos)))]`） | 保留，补测试（见 P0-1 说明为何"正确"却仍会回归） |
| L2 | `default_scan_paths` Linux 列表（Workspace/src/repos/git/Downloads…） | `paths.rs` | 自动合并正确 | 保留 |
| L3 | `env_temp_dir` Linux/Flatpak 语义（`TMPDIR` → `TEMP/TMP` → `/tmp`；Flatpak 返回 `None`） | `paths.rs` | **会被上游整段覆盖** | **回填（P0-3）** |
| L4 | `in_flatpak_sandbox()` | `paths.rs` | 自动合并保留 | 保留，并在新代码里复用（分析/回收区/外部卷提示） |
| L5 | `needs_elevation` 仅 Windows 成立 | `clv-core/src/cleanup.rs` | 自动合并保留 | 保留 + 测试断言 `cfg!(windows)` |
| L6 | 提权判定用真实 `geteuid()` | `clv-platform/src/elevation.rs` | 自动合并保留 | 保留 |
| L7 | Linux 全局规则表（XDG 布局，无宽泛 `~/.cache` 整目录，`$TEMP` 规则） | `settings/global_rules.rs` | 自动合并保留 | 保留；核对与 1.5.1 新语义（Docker 只读、受保护子目录）不冲突 |
| L8 | `system_caches.rs` 的 XDG 根 + 浏览器白名单 `claimed_cache_children(home)` | `clv-core/src/system_caches.rs` | 上游**未改**该文件 | 保留；合并后跑扫描冒烟 |
| L9 | 托盘 gating：`tray.rs` Linux no-op + `Cargo.toml` 把 `tray-icon`/`muda`/`image` 放到 `cfg(not(target_os="linux"))` | `clv-app/Cargo.toml`、`tray.rs` | **Cargo.toml 冲突**（与新增 `sysinfo`） | 冲突解决：`sysinfo` 留普通依赖，其余保持 target gating |
| L10 | 窗口/进程适配：`app_id = io.github.sopaco.CLV3000-Plus`、`--minimized` 在 Linux 不生效、托盘告警静音 | `main.rs` | 自动合并保留（已含 1.5.1 的 `PrivacyEnterCancel`、panic backtrace） | 保留 |
| L11 | UI 入口 gating：侧栏 Apps/Startup、Dashboard 启动项磁贴、设置页"开机自启"与"Windows Installer 缓存" | `app/mod.rs`、`views/dashboard.rs`、`views/settings.rs` | **3 处冲突** | 冲突解决口径见 §5.2 |
| L12 | 打包与发行：`scripts/bundle-linux.sh`、`data/*.desktop`、`metainfo.xml`、`RELEASE_NOTES_LINUX.md`、CI Linux job | 仓库根 / `data` / `.github` | 无冲突（上游未改） | 更新版本与发布说明（§7） |

---

## 4. 交叉验证结果（本机实测）

环境：aarch64 Ubuntu、GNOME/Wayland、`cargo 1.100.1`。为避免 `/tmp`（tmpfs 4.1G）配额打满，
构建使用了 `CARGO_TARGET_DIR=/var/tmp/clv151/target`。

### 4.1 编译

```
cargo check -p clv-core -p clv-platform   # 通过（2 个 dead-code/unused-import 警告）
cargo check -p clv-app                   # 通过（tray-icon/muda 在未 gating 的情况下也能构建）
```

结论：**上游代码本身 Linux 可编译**，不需要为移植而重构；Linux 分支的 gating 是"减依赖/减风险"，
不是"能不能编译"。

### 4.2 测试

| 包 | 结果 |
|----|------|
| `clv-platform` | 12/12 通过 |
| `clv-app` | 53 通过 / 1 ignored（真实删除冒烟） |
| `clv-core` | 304 通过 / **7 失败** |

7 个失败的归类：

| 失败项 | 归类 | 处理 |
|--------|------|------|
| `apps::tests::matches_library_residue_by_bundle_id` 等 4 项 | macOS 专用语义，测试没加 `cfg` | 加 `#[cfg(target_os = "macos")]` |
| `paths::tests::trash_area_is_skipped_by_every_walk` | 断言里用 `C:\vol\.clv-trash\…`，Unix 上反斜杠不是分隔符 | 按平台拆断言 |
| `paths::tests::windows_temp_is_not_protected` | Windows-only 断言 | 加 `#[cfg(target_os = "windows")]` |
| `privacy::tests::app_owned_and_excluded_paths_are_refused` | **真实缺陷**：`/home` 被判为系统路径（P0-1） | 修 P0-1 后自然通过 |

### 4.3 三个 P0 语义回归（实测输出）

**P0-1｜`/home` 被当成系统路径（阻断级）**

`1.5.1` 把 Linux/macOS 的保护表合并成一份（`crates/clv-core/src/paths.rs`，
`is_protected_unix_path` / `is_destructive_unix_path` 的 `BLOCKED` 含
`home`、`library`、`applications`、`system`、`cores`、`network`）。实测：

```
/home/sopaco/Workspace/CLV3000-Plus/target: protected=true  destructive=true
/home/sopaco/.cache/pip:                    protected=true  destructive=true
/tmp/some-dir:                              protected=false destructive=false
/opt/tool:                                  protected=false destructive=false
```

后果：扫描会把 `~/…` 下所有条目当系统路径丢弃，执行期 `validate_deletion_path` 直接返回
`Refusal::SystemPath`（实测 `Err(SystemPath)`）。**直接合并等于 Linux 版完全不能清理家目录。**

修复：恢复 `dev_linux` 的 macOS/Linux 分表——
Linux 表保留 `bin/boot/dev/etc/lib/lib32/lib64/proc/root/run/sbin/snap/sys/usr/var`
（**去掉** `home/library/applications/system/cores/network`），并保留"拒绝 `/tmp` 根本身、其子目录可删"的规则。
`dev_linux` 里这两份函数已存在，dry-run merge 中 git 已把 `cfg` 分表保住，
但**必须补测试锁死**（否则下一次上游改动会再次把 `home` 带回来）：
新增 `linux_home_and_user_caches_stay_scannable_and_deletable`（`cfg(all(not(windows), not(macos)))`）。

**P0-2｜每卷回收区在 Linux 解析错误（阻断级，且被"默认软删除"放大）**

`crates/clv-platform/src/trash.rs`（Unix）用 `sysinfo::Disks` 找挂载点：
`mount_for()` 以 `path.starts_with(disk.mount_point())` 匹配并取最长前缀。`sysinfo` 只列"物理盘"，
所以 `tmpfs` 挂载（`/tmp`、`/run/user/1000`、`/dev/shm`）不在列表里 → 唯一匹配是 `/` → 得到
`/.clv-trash`。实测：

```
home -> Ok(TrashRoot { path: "~/.local/share/plus/trash", label: "/" })
tmp  -> Ok(TrashRoot { path: "/.clv-trash",             label: "/" })   # create=false
tmp  -> Err(TrashUnavailable { label: "/", reason: CreateFailed("Permission denied (os error 13)") })  # create=true
```

后果：`soft_delete` 默认 `true` 后，Linux 上清理 `/tmp` 热点**100% 失败**，而提示是
"卷 `/` 无法建立回收区"，与事实不符；以 root 运行时会真的在 `/` 建 `.clv-trash`。
另外 `list_roots()` 只列出**已存在**的回收区目录（`join_unique` 要求 `is_dir`），
全新安装时 Dashboard 的"回收区"卡片为空。

修复（只改平台层，核心层 `TrashLocator` 不需要动）：

1. Unix 卷判定改为"向上找到 `st_dev` 变化前的最高祖先"（或用 `/proc/self/mountinfo`），
   不依赖 `sysinfo::Disks`；找不到、或挂载为 `tmpfs/devtmpfs/ramfs`、
   或 `statvfs` 显示只读、或根目录不可写 → 返回 `TrashUnavailable(reason)`，**绝不回落到 `/`**。
2. 系统回收区 label 不要写死 `"/"`：用实际路径或"主目录/系统盘"文案。
3. 外部卷回收区建议用 `.clv-trash-$uid`（避免多用户共享盘的目录冲突），并保持
   `paths::is_trash_dir_name` 对两族的识别（`is_trash_dir_name` 目前是精确匹配 `.clv-trash`）。
4. `list_roots()` 为空时 UI 显式空态（而不是空白卡片）。
5. 补测试：`tmpfs_path_is_refused_not_redirected_to_root`、`removable_mount_gets_its_own_area`、
   `read_only_mount_is_refused`（用临时目录 + 权限模拟，避免依赖真实挂载）。

**P0-3｜`env_temp_dir()` 丢 Linux 语义**

`1.5.1` 的实现只读 `TEMP`/`TMP`，再回落 `~/AppData/Local/Temp`（Linux 不存在）。
影响：Linux 规则表里的 `$TEMP`（R219，`/tmp`）无法解析、`temp_hotspots` 列表为空、
Flatpak 下还会把沙箱私有 `/tmp` 当成"可清理"（`dev_linux` 刻意返回 `None`）。

修复：直接回填 `dev_linux` 版本（`TMPDIR` → `TEMP/TMP` → `/tmp`，Flatpak 返回 `None`），
并补测试：`temp_dir_prefers_tmpdir`、`flatpak_sandbox_hides_sandbox_tmp`。

### 4.4 冲突清单（dry-run `git merge 1.5.1` 实测）

```
CONFLICT .terrain/agent/context-meta.json
CONFLICT .terrain/agent/context.md            (binary)
CONFLICT crates/clv-app/Cargo.toml
CONFLICT crates/clv-app/src/app/mod.rs
CONFLICT crates/clv-app/src/views/dashboard.rs
CONFLICT crates/clv-app/src/views/settings.rs  (2 处)
CONFLICT crates/clv-core/src/messages/rule_description.rs   (3 处)
CONFLICT scripts/rule-description-translations.json
```

自动合并但**必须复核语义**的文件：`clv-core/src/paths.rs`（分表已保住，实测确认）、
`cleanup.rs`（`needs_elevation` 保住）、`settings/global_rules.rs`（Linux 表保住）、
`main.rs`（`app_id` / `--minimized` / 托盘告警 与上游 `PrivacyEnterCancel`/backtrace 共存，实测确认）、
`system_caches.rs`（上游未改）。

**规则编号冲突**（唯一的语义型冲突）：

- 上游末尾新增：`R219` 无主应用残留（仅缓存/日志子目录）、`R220` 已安装应用残留子目录；
- `dev_linux` 末尾新增：`R219` `/tmp`、`R220` 缩略图、`R221` playwright、`R222` electron、`R223` pnpm。

口径：**以上游编号为规范**（Windows 1.5.1 已发布），Linux 五条顺延为 `R221–R225`：

| 原 | 新 | 含义 |
|----|----|------|
| R219 | R221 | Linux `/tmp` |
| R220 | R222 | 桌面缩略图缓存 |
| R221 | R223 | Playwright 浏览器缓存 |
| R222 | R224 | Electron 下载缓存 |
| R223 | R225 | pnpm 全局存储 |

同步改动：`settings/global_rules.rs` 里 Linux 表中这 5 处引用、`scripts/rule-description-translations.json`
键顺序（上游两条在前，Linux 五条在后）、`python3 scripts/generate-rule-descriptions.py` 重新生成
`rule_description.rs`（不要手改）。

**兼容副作用**：1.3.1-SP2 的 `settings.json` 里 `disabled_rule_ids` 可能含 `R219–R223`
（Linux 旧表里没有"孤儿残留"这类规则，因此不会与新 R219/R220 语义冲突）。
建议在 settings 迁移（v2→v3，`SETTINGS_SCHEMA_VERSION` 已经是 3）中，仅当
`cfg!(linux)` 且 `from <= 2` 时把 `219..=223` 映射到 `221..=225`，保住用户"已禁用规则"的选择。

---

## 5. 跟随策略

### 5.1 分支与命令

```bash
# 1) 从当前 Linux 分支切跟随分支（不改写历史，避免 force-push）
git switch -c follow/linux-1.5.1 dev_linux

# 2) 合并上游 tag（保留可回溯的合并点，便于以后继续跟随）
git merge --no-ff 1.5.1

# 3) 解决 §4.4 的 8 个冲突（口径见 5.2），.terrain 生成物先随便留一侧，最后重跑 Terrain scan

# 4) 本机 /tmp 是 tmpfs（4.1G），构建产物放别处
export CARGO_TARGET_DIR=/var/tmp/clv-target

cargo build --workspace
cargo test --workspace
```

不建议 rebase：`dev_linux` 已推送（`origin/dev_linux`），且 Linux 适配是 6 个大提交，
rebase 的冲突解决成本与 merge 相同，但会破坏其他人的本地分支。

### 5.2 冲突解决口径

| 冲突 | 口径 |
|------|------|
| `.terrain/agent/context*.{md,json}` | 任选一侧结束冲突，合并完成后**重新运行 Terrain scan 重生成**（AGENTS.md：生成物不手工合并） |
| `crates/clv-app/Cargo.toml` | 上游新增的 `sysinfo.workspace = true` 放进 `[dependencies]`；保留 `[target.'cfg(not(target_os = "linux"))'.dependencies]` 段里的 `tray-icon` / `muda` / `image`（`image` 仅 `tray.rs` 使用，已验证） |
| `app/mod.rs` | 取上游（新增 `nav-analysis` / `nav-privacy`），把 `nav-apps` / `nav-startup` 两个 `child(...)` 重新包进 `.when(cfg!(any(target_os="macos", target_os="windows")), ..)` |
| `views/dashboard.rs` | 取上游新版磁贴（`i18n.startup_tile_hint()`），外层保留 `.when(cfg!(any(macos, windows)), ..)` |
| `views/settings.rs` 冲突 1 | 取上游结构，把"Windows Installer 缓存"行重新包进 `.when(cfg!(target_os = "windows"), ..)` |
| `views/settings.rs` 冲突 2 | 上游已把 `dry_run` 行替换为 `soft_delete` + 保留天数，采用上游；不要保留旧的 `settings.dry_run = *checked` 片段（字段本身仍存在于 `AppSettings`，由别处读取） |
| `rule_description.rs` / `rule-description-translations.json` | 按 §4.4 的编号表重排 JSON 后重新生成，不手工编辑 `.rs` |
| `main.rs`（自动合并） | 复核三点仍在：Linux `app_id`、`--minimized` 在 Linux 不生效、托盘安装失败在 Linux 不告警；同时保留上游新增的 `PrivacyEnterCancel` 与 panic backtrace |
| `paths.rs`（自动合并） | 复核 `#[cfg(target_os="macos")]` 与 `#[cfg(all(not(windows), not(macos)))]` 两份 `is_protected_unix_path` / `is_destructive_unix_path` 都在（dry-run 已验证），再补 §4.3 P0-1 的回归测试 |

### 5.3 建议的提交切分（方便 review 与回滚）

1. `chore: merge upstream 1.5.1`（纯机械冲突解决）
2. `fix(paths): keep /home deletable on linux and lock it with tests`（P0-1）
3. `fix(trash): resolve per-volume recovery areas on linux without sysinfo`（P0-2）
4. `fix(paths): restore TMPDIR and flatpak-aware temp root`（P0-3）
5. `fix(rules): renumber linux-only descriptions after upstream R219/R220`（编号 + 迁移）
6. `test: gate macos/windows-only core tests`（7 个测试）
7. `chore(app): re-apply linux tray/nav/settings gating`（若冲突解决里没一次做完）
8. `docs: linux 1.5.1 release notes, metainfo, version bump`

---

## 6. 任务分解与验收

### P0（合入即修，不做等于功能不可用）

| # | 任务 | 验收 |
|---|------|------|
| P0-1 | 恢复 Linux 保护/破坏表分表 + 测试 | `is_protected_system_path("$HOME/.cache/pip") == false`、`is_destructive_system_path("$HOME/.../target") == false`、`/usr/bin`、`/etc/passwd`、`/var/lib` 仍为 `true`；`privacy::app_owned…` 测试转绿 |
| P0-2 | 重写 Unix 每卷回收区定位 + 测试 | `/tmp`、`/run/user/*`、`/dev/shm` 返回 `Err(reason)` 且**不创建** `/.clv-trash`；`$HOME`、`/var/tmp` 用系统回收区；可写外部卷用 `<mount>/.clv-trash`（或 `-$uid`）；只读卷拒绝；`list_roots()` 空态有 UI |
| P0-3 | 回填 `env_temp_dir` + 测试 | `TMPDIR=/x` 时解析为 `/x`；无变量时为 `/tmp`；`FLATPAK_ID` 存在时为 `None` |
| P0-4 | 规则编号重排 + 重新生成 + Linux 设置迁移 | `cargo test -p clv-core`（含中英日混排检查）绿；旧 settings.json 的 `disabled_rule_ids` 迁移后仍指向同一规则 |
| P0-5 | 7 个 clv-core 测试平台化 | `cargo test --workspace` 在 ubuntu 全绿 |
| P0-6 | 冲突解决后完整校验：`build` + `test` + 实跑二进制 ≥10s（AGENTS.md 要求） | 进程存活、无 panic |

### P1（跟随功能在 Linux 上的正确性）

| # | 任务 | 验收 |
|---|------|------|
| P1-1 | 分析页：确认删除走 `AnalysisItem` + 允许根 `home`；`ExclusionScope::Analysis` 生效 | 标记 `~/tmp-test` 删除 → 进回收区 → 可还原 |
| P1-2 | 隐私页：Linux 下 `RecentFiles` / PowerShell 分类恒空 | 扫描只出现 agent/terminal 两类；空分类不渲染或标注"不适用" |
| P1-3 | 回收区 UI 文案：系统区 label、未挂载卷、全新安装空态 | 不再出现"卷 `/`"这种误导；中文/英/日三语文案一致 |
| P1-4 | 设置页：installer-cache 仅 Windows、自启动行隐藏、软删除/保留天数文案 | Linux 上没有点了必然失败的开关 |
| P1-5 | 快捷键：`ctrl-4` / `ctrl-7` 在 Linux 指向隐藏页 → 改为 no-op（或指向可用页） | 按键不跳到空白页 |
| P1-6 | 与 1.5.1 新默认值的兼容：v2→v3 迁移后首次启动 | 历史/回收区为空态正常、不误报"清理失败" |

### P2（可选 / 后续）

| # | 任务 | 说明 |
|---|------|------|
| P2-1 | Flatpak 外部卷策略 | 沙箱内 `/media`、`/run/media`、`/mnt` 默认不可见 → 回收区按"卷不可用"拒绝即可；若要支持需在 manifest 申请路径（Flathub 审核风险），建议先文档化 |
| P2-2 | Linux 开机自启 | `~/.config/autostart/io.github.sopaco.CLV3000-Plus.desktop` + `--minimized`（窗口隐藏 + 托盘缺失时需保证有入口） |
| P2-3 | 启动项枚举 | `~/.config/autostart`、`/etc/xdg/autostart` → 可重新打开 Startup 页 |
| P2-4 | 托盘后端 | StatusNotifier/AppIndicator（GPUI 事件循环与 GTK 主循环的整合），或保持 no-op + 文档 |
| P2-5 | 隐私页 Linux 数据源 | `~/.local/share/recently-used.xbel`；浏览器历史需 DB 关闭检测，风险高，暂不做 |
| P2-6 | 回收区与 XDG Trash 规范互操作 | 可选：`.clv-trash-$uid` + `owner`/`relative` 记录，便于用户在文件管理器里看到 |

---

## 7. 版本与发布

| 项 | 现状 | 目标 |
|----|------|------|
| 工作区版本 | `1.5.1` tag 里仍是 `1.5.0` | 改为 `1.5.1`（否则 deb/flatpak/metainfo 与 `CARGO_PKG_VERSION` 不一致） |
| tag | `linux-1.3.1-SP2` | 新建 `linux-1.5.1`（语义同现有 Linux tag 序列） |
| `data/io.github.sopaco.CLV3000-Plus.metainfo.xml` | 最新 release 是 1.3.1 | 追加 `<release version="1.5.1" date="…">`，描述分析/隐私/每卷回收区 |
| `CHANGELOG.md` | Unreleased | 落成 `[1.5.1]` 段，追加 Linux 适配条目（P0-1..3、编号迁移） |
| `RELEASE_NOTES_LINUX.md` | 1.3.1 | 重写为 1.5.1：能力矩阵、限制（无托盘/无启动项/外部卷/隐私数据源）、冒烟步骤 |
| `README*.md` | 支持矩阵写到 Linux | 补新页面截图与功能描述 |
| CI（`.github/workflows/ci.yml`） | Linux job 装 `libayatana-appindicator3-dev` | 托盘已 gating，可去掉该依赖；确保 `cargo test --workspace` 在 ubuntu 绿 |

---

## 8. 风险与回归清单

**风险**

1. **自动合并的语义漂移**：`paths.rs` / `global_rules.rs` / `system_caches.rs` 虽无冲突，但上游新代码依赖新 API
   （`is_under`、`path_has_trash_component`、`protected_subpaths`）。合并后必须 `cargo build` + 冒烟，不能只看"无冲突"。
2. **默认值变更的放大效应**：`soft_delete=true` 会让任何回收区缺陷从"边缘问题"变成"主流程失败"（P0-2）。
3. **规则编号**：这是唯一会写进用户设置文件的 ID，重排必须带迁移，否则用户"已禁用规则"会静默失效。
4. **`.terrain` 生成物**：按 AGENTS.md，冲突不要手工合并，重跑 scan。
5. **构建环境**：本机 `/tmp` 是 4.1G tmpfs，`cargo test -p clv-app` 会因配额失败（实测），需 `CARGO_TARGET_DIR` 指到 `/` 分区。

**手动冒烟清单（发版前）**

```bash
# 隔离环境，绝不污染真实配置/数据/隐私目录
export CLV_CONFIG_DIR=/tmp/clv-qa/config CLV_DATA_DIR=/tmp/clv-qa/data \
       CLV_PRIVACY_HOME=/tmp/clv-qa/home
mkdir -p /tmp/clv-qa/home/.cache/pip /tmp/clv-qa/home/proj/target
```

1. 启动 → Dashboard hero 显示磁盘占用（Linux 取 home 所在卷）
2. 扫描 `$HOME` → `.cache/pip` 出现在清理页（验证 P0-1 未回归）
3. 软删除 → Dashboard 回收区出现条目 → 还原成功 → 再删除 → 永久删除成功
4. `/tmp` 热点清理（`TMPDIR=/tmp`）→ 不再出现"卷 / 无法建立回收区"（验证 P0-2）
5. 分析页扫描 home → 下钻 → 标记目录删除 → 进回收区
6. 隐私页扫描 → 只出现 agent/terminal 两类 → 删除 `bash_history` 副本
7. 设置页：无"Windows Installer 缓存"、无"开机自启"、软删除+保留天数可保存
8. `bundle-linux.sh` 生成 tar.gz/deb，安装后 `app_id` 与桌面文件一致（任务栏无重复图标）

---

## 9. 附：本次验证用的命令

```bash
git worktree add /tmp/opencode/clv151 1.5.1
cd /tmp/opencode/clv151
CARGO_TARGET_DIR=/var/tmp/clv151/target cargo check -p clv-core -p clv-platform -p clv-app
CARGO_TARGET_DIR=/var/tmp/clv151/target cargo test -p clv-core -p clv-platform -p clv-app

# 冲突预演（不改动 dev_linux）
git worktree add -b follow/1.5.1-dryrun /tmp/opencode/clv-merge dev_linux
cd /tmp/opencode/clv-merge && git merge --no-ff --no-commit 1.5.1 && git merge --abort
```

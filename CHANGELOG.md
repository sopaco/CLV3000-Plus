# Changelog

依据仓库 `git log --oneline` 与现有 tag 整理；只归纳提交信息中可核实的内容，
不补写提交里没有出现的功能。版本日期取 tag 的创建日期。

> **版本序列说明**：仓库现有 tag 为 `1.0.0`、`1.1.0`、`1.2.1`、`1.2.2`、
> `1.2.3`、`1.2.5`。**`1.2.4` 标签缺失**（序列由 `1.2.3` 直接跳到 `1.2.5`），
> 故本文件不设 1.2.4 一节。另有 `bump app version to 1.2.0` 提交但无
> `1.2.0` tag，其变化归入 `1.2.1`。当前 `Cargo.toml` workspace version 为
> `1.5.1`。

## [1.5.1] - 2026-12-25

- 更新 gpui-kit 依赖；新增孤儿项目（orphans）与应用缓存清理；体验优化
  （对应 `1.2.5` 之后的 HEAD 提交）。
- 平台层修复：卸载器改为解析 `UninstallString` 后直接启动（不经 `cmd /C`，
  带超时与 stderr 捕获）；HKLM 注册表项返回「需管理员权限」的可诊断结果；
  启动项禁用前备份 HKCU 原值以支持精确回滚；Unix 仅在确认为进程组 leader
  时才做整组终止。
- Windows 提权清理修复：以管理员身份运行时不再跳过 HKLM 注册表项（此前无论
  是否提权都会报「需管理员权限」并失败）；因权限不足而失败时，清理页、应用
  详情与失败详情会主动提示，并提供「以管理员身份重启」入口。
- Windows 临时目录清理修复：`%TEMP%` 正被其他进程占用时，整体移动/删除必然
  返回 `os error 5`（提权也无法绕过）。现在改为逐项清理目录内容、保留目录本身，
  跳过仍被占用的条目，不再把整项记为失败。
- 发布链路补齐：MIT `LICENSE`、`rust-toolchain.toml`、GitHub Actions
  macOS / Windows CI、Windows 打包脚本与可选签名、Fluent 主题规范文档。
- 默认清理行为改为可恢复：`soft_delete` 默认 `true`，条目移入应用自管回收区，
  并在 `soft_delete_days`（默认 7 天）后自动清除；永久删除改为显式选项。设置
  schema 升至 3：v2 及更早的设置文件在迁移时翻转为可恢复（v2 每次保存都会写入
  `false`，无法区分「用户显式选择」与「旧默认值」），v3 起显式选择的 `false`
  不再被改写；缺少 `soft_delete` 键的旧文件回落到可恢复，不再整份解析失败。
  （`feat(settings): make cleanup recoverable by default (schema v3)`）
- 安全加固：执行期在 `CleanupExecutor::validate_item` 中复核 `exclude_paths`，
  此前排除路径仅在扫描期生效，旧扫描报告（`last_scan.json`）中的条目仍可被删除；
  同时拦截反向情形——待删目录内部含有用户排除路径时整项拒绝，避免整目录规则连带
  删除被排除的子目录。扫描期与执行期共用同一个路径前缀判定（`paths::is_under`）。
  （`fix(cleanup): re-check exclude_paths at delete time`）
- 规则修正：Docker 数据目录（`$LOCALAPPDATA/Docker`、
  `Library/Containers/com.docker.docker/Data`、`/var/lib/docker`）改为只读诊断项
  （`SystemAdvisor` + `Protected`），其中含镜像与命名卷等用户数据；规则条目与
  `R` 编号保持不变。
  （`fix(rules): mark Docker data roots diagnostic-only and warn on broad cache rules`）
- 跨卷清理：回收区所在卷空间不足时不再整单拒绝，改为按预算保留装得下的跨卷条目，
  其余记为跳过并在完成提示中说明；全部装不下时才拒绝并提示。dry run 不再触发该预检。
  **已被后续的每卷回收区取代**（见下），该预检与其文案已随之删除。
  （`fix(cleanup): skip cross-volume entries that do not fit instead of cancelling`）
- 设置校验：排除路径必须是绝对路径（或以 `~/` 开头）。相对路径在 `paths::is_under`
  的逐组件比较下永远匹配不到绝对扫描条目，存进设置只会「看起来像保护却毫无作用」，
  因此保存时不再写入，并在状态提示中列出被拒条目；有效条目照常保存。
  （`fix(settings): reject relative exclusion paths that cannot match`）
- 规则保护：宽泛缓存规则（Windows 与 macOS 的 `~/.cache`）声明受保护子目录
  （huggingface / torch / ms-playwright）。扫描期只要其中任一实际存在，就不产出该
  规则条目——整目录删除无法保留子树，宁可不提供也不误删重建昂贵的缓存
  （huggingface / torch 另有专用规则）。执行期在 `validate_item` 中按规则根复核同一
  承诺，避免旧扫描报告（`last_scan.json`）与持久化的选择集跨重启后仍能整目录删除。
  （`feat(rules): withhold broad cache rules that contain protected subdirectories`）
- 扫描去重：`$TEMP` 与 `%LOCALAPPDATA%\Temp` 解析到同一目录时不再重复发现子项；
  系统临时目录根先被占用，整树条目不会作为回落出现。
  （`fix(scanner): dedupe the duplicate system temp roots`）
- 文案修正：宽泛缓存规则的说明改为与实际行为一致——存在受保护子目录时「本规则整体
  不提供」，不再声称勾选后会一并删除；`R` 编号与键顺序不变。
  （`fix(rules): correct the broad cache rule copy for the withheld behaviour`）
- 孤儿残留收窄：无主应用的残留不再整目录删除。混合槽位（`Application Support`、
  `Containers`、`Group Containers`）只列出其中的缓存与日志子目录（白名单精确匹配，
  `blob_storage` / `CachedData` / `CacheStorage` 等可能含用户数据的目录一律不列），
  纯缓存槽位（`Caches`、`Logs`、`Saved Application State`）仍整目录
  提供；`WebKit`、`Application Scripts`、`Cookies`、`HTTPStorages` 只作为「应用存在过」的证据，不再
  产出可删条目。每个子项都经 `canonicalize` + `paths::is_under` 校验仍在候选目录内，
  符号链接与 junction 无法把删除目标挪到目录之外；认不出的布局一律不产出
  （fail-closed）。清理扫描与 apps 视图共用同一张槽位策略表与同一段展开逻辑，并有
  测试锁住两侧不漂移。
  （`feat(orphans): offer only cache and log subdirectories`）
- apps 视图对齐：卸载残留条目改用同一套槽位策略展开，整目录条目保留 R152，收窄后的
  子目录条目使用新增的 R219 说明（明确只列缓存与日志，不含文档、数据库与凭据）。
  `Preferences` / `LaunchAgents` 保留把残留归给已安装应用的能力，但不再产出孤儿条目
  （plist 文件本就过不了目录与体积门）。
  （`feat(apps): reuse the orphan slot policy for residue items`）
- 执行期加固：删除前不再只检查符号链接，Windows 上的 junction / 挂载点（reparse
  point）同样拒绝，避免删除目标离开扫描范围。
  （`fix(cleanup): refuse reparse points before deleting`）
- 跨卷复制加固：`copy_dir_all` 改用 `symlink_metadata` 判定，junction 与目录符号链接
  在 Windows 上只落空目录占位，不再把条目范围外的内容复制进回收区（原链接随条目
  删除，目标不受影响）。
  （`fix(cleanup): do not copy through junctions`）
- 规则口径：`HTTPStorages` 由整目录改为仅作证据、不产出可删条目。它承载 cookie 与
  HTTP 会话状态（`Cookies.binarycookies`、`httpstorages.sqlite`），与 `Cookies` 同类，
  且在文件粒度上混合、无法用子目录收窄；整目录提供会一次性清掉活应用的登录态。其
  `evidence` 保持关闭 —— 打开会让此前从不报告的孤儿开始出现，那是放宽而不是收紧。
  （`fix(orphans): treat HTTPStorages as evidence only`）
- 已安装应用残留收窄：匹配到已安装应用的残留条目不再整目录提供，改用同一张槽位
  策略表展开 —— `Containers` / `Group Containers` / `Application Support` 只出缓存与
  日志子目录（新增 R220 说明），`WebKit` / `Application Scripts` / `Cookies` /
  `HTTPStorages` 不产出可删条目，`Caches` / `Logs` / `Saved Application State` 仍整
  目录，`Preferences` / `LaunchAgents` 仍整文件；指向别处的链接条目不再列出。副作用：
  卸载流程不再能一键清掉该应用的全部残留；若要恢复，应做成单独、明确标注的操作。
  （`feat(apps): narrow installed-app residue to cache and log subdirectories`）
- 每卷回收区（平台层）：由平台层判定路径所属卷并给出该卷的回收区 —— 系统卷沿用
  现有的按用户回收区，其他本地卷使用 `<卷根>/.clv-trash`（Windows 上加隐藏属性）。
  卷身份按设备判定而非挂载前缀（Unix 用 `st_dev`，Windows 用 `GetVolumePathNameW` +
  卷序列号），因此 macOS firmlink 与 Windows 挂载点都能归一；网络共享与无法解析的
  卷一律拒绝。核心层只消费 `TrashLocator` trait，不写平台分支；未注入 locator 时
  全部条目仍落系统回收区，行为不变。
  （`feat(platform): resolve a recovery area per volume`）
- 每卷回收区（执行与生命周期）：软删除条目改为移入**自己所在卷**的回收区，同卷
  rename —— 不再复制到系统盘，因此没有半拷贝，也不以系统盘空间为前提。当某卷无法
  建立回收区（只读、ACL 拒绝、网络盘、创建失败）时，该条目被逐条拒绝并给出原因，
  **原文件不动、绝不复制到系统盘**。溯源索引写入各回收区内部（旧版写在回收区旁的
  索引仍会被读取，已有条目继续按年龄清理）；遍历、占用统计与 purge 都跳过索引与
  写探针文件。`.clv-trash` 加入扫描、大文件发现与卷顾问的跳过列表，且
  `validate_item` 按**路径组件名**拒绝任何回收区内的路径（不依赖卷枚举，卷拔掉也
  不会漏判）。未挂载卷不再被当成「文件已丢失」：历史记录与还原列表保留这些条目，
  purge 明确报告未挂载卷而不冒充成功；卷是否挂载由平台层判定（挂载点目录仍在不算
  证据），回收区本身不存在时按离线处理（fail-safe）。
  （`feat(cleanup): keep each item on its own volume`）
- 移除跨卷预检：每卷回收区落地后，「按预算跳过装不下的跨卷条目」那套预检
  （`plan_cross_volume`、`CrossVolumePlan`、相关文案与 UI 预检块）连同
  `MountTable::free_bytes` 一并删除，不留无调用方的 API；`move_entry` 的复制回退
  仅保留给「还原历史遗留的跨卷条目」这一种场景。
  （`refactor(cleanup): drop the cross-volume precheck`）
- 回收区按卷展示：待清理卡片按卷列出行（卷标签、占用字节、条目数，可打开时提供
  打开按钮）；未挂载卷标为「卷未挂载」且不提供打开按钮。还原列表不再隐藏未挂载卷
  上的条目，按钮位置显示「卷未挂载」而不是笼统的「条目已丢失」。清理摘要（真实与
  dry run）追加「N 项因 <卷> 无法建立回收区而未处理（原文件未改动）」；永久删除在
  存在未挂载卷时不再声称「已清空」，改为列出未挂载的卷。
  （`feat(ui): show the recovery area per volume`）
- **Linux 适配跟随 1.5.1**：
  - 家目录保护表按平台拆回：Linux 的 `is_protected_unix_path` /
    `is_destructive_unix_path` 不再把 `home` 当系统路径，`/home` 下的项目与缓存
    可正常扫描与清理；`/usr`、`/etc`、`/var` 等 OS 路径仍被拒绝，`/tmp` 根本身
    被拒、其子目录可删。
  - 每卷回收区改用 `/proc/self/mountinfo` 判定挂载点（`sysinfo` 看不到 tmpfs）；
    `/tmp`、`/dev/shm`、`/run/user/*` 等易失卷不再被错误解析成 `/.clv-trash`，
    而是回落到用户回收区（跨卷复制回退）或明确拒绝；系统回收区标签不再硬编码
    `/`。
  - 临时目录恢复 `TMPDIR → TEMP/TMP → /tmp` 顺序与 Flatpak 沙箱隐藏语义。
  - Linux 规则表补入 `/var/lib/docker`（Protected / SystemAdvisor，只诊断）。
  - Linux 专属规则描述顺延为 R221–R225（上游 1.5.1 占用 R219/R220），并为
    v2 及更早的设置文件提供 `disabled_rule_ids` 迁移，保住用户「已禁用规则」选择。
  - 侧栏 `Ctrl-4`（启动项）/`Ctrl-7`（应用）在 Linux 上改为 no-op，不再跳到隐藏页。
  - 平台相关的核心测试按 `cfg` 归位，`cargo test --workspace` 在 Linux 上全绿。

## [1.2.5] - 2026-11-07

- 新增应用安装管理（AIM）功能（2 个 `feats(AIM)` 提交）。
- 新增 Fluent 主题（`add fluent theme, better user experience`）。
- 支持回收站残留清理与过期项自动清除
  （`support dump recycle bin cleanup and auto-purge of expired items`）。
- 修复 manifest 编译问题（`fix manifest compile issue`）。

## [1.2.3] - 2026-09-13

- 对话框迁移为 alert 形态并延迟窗口关闭
  （`Migrate dialogs to alert pattern and defer window close`）。
- 多项主题体验优化；版本号提升至 1.2.3。

## [1.2.2] - 2026-09-10

- 升级 UI 框架并兼容 GPUI-Kit 0.6+
  （`Upgrade the UI framework and ensure compatibility with GPUI-Kit 0.6+`）。
- Terrain 资产、README 更新；版本号提升至 1.2.2。

## [1.2.1] - 2026-08-31

- 优化 release 构建配置以减小体积、提升性能
  （`optimize build profile for better size and performance`）。
- 增强清理能力、扫描体验与性能（多个 `enhance` / `speed up` 提交）。
- 新增 Bun / Homebrew / Docker 全局缓存清理规则（非 Windows）
  （`feat: add Bun/Homebrew/Docker global cache cleanup rules (non-Windows)`）。
- 新增清理进度上报与更稳健的文件操作
  （`Add cleanup progress reporting and robust file operations`）。
- 修复 macOS 磁盘估算、Windows 编译问题；支持 ⌘W 退出；新增 opencode /
  Trae 系列识别；架构与国际化重构；多语言及 README 更新。

## [1.1.0] - 2026-08-22

- 多主题支持（`support multi-theme`）。
- 新增国际化支持（`Add internationalization support`）。
- 扫描体验与性能优化、README 更新。

## [1.0.0] - 2026-08-22

- 首个可发布版本（`project init`）。
- 扫描器性能 / 内存 / 滚动性能多轮优化；扩展垃圾文件扫描分类。
- Windows 扫描范围与多平台兼容性增强、Windows 编译问题修复；进程管理问题修复。
- 新增 Agent 项目洞察搜索、扫描确认流程修复、视觉样式与图标资产更新。

# CLV3000 Plus Linux 版本发布说明

**版本**：1.5.1
**平台**：Linux（x86_64 / aarch64）
**产物**：`clv3000-plus-1.5.1-linux-<arch>.tar.gz`

## 概览

本版本让 Linux 版在功能上与 macOS / Windows 的 1.5.1 对齐：新增磁盘空间分析
（矩形树图 + 逐层下钻 + 快照对比）、隐私清理（Agent 会话与终端历史）、
默认可恢复的每卷回收区、操作历史与还原、排除路径、关于页与全新主题。
Linux 的扫描覆盖、清理安全性与打包交付在 1.3.1 的基础上继续保留并加固。

> 说明：本版是「跟随 1.5.1」的第一版，已知限制见文末（托盘、开机自启、
> 应用卸载、启动项枚举仍无 Linux 后端）。

## 运行环境

- Linux 桌面会话：Wayland 或 X11
- 可用的 OpenGL/EGL 或 Vulkan 图形栈（无独立显卡时可用 llvmpipe 软件渲染）
- 常见 glibc 发行版（构建与验证环境为 Ubuntu）
- 当前发布产物覆盖 `x86_64` 与 `aarch64`

## 本版新增

### 磁盘空间分析

- 新增「分析」页：对 `$HOME` 逐层测量占用，用矩形树图展示最大目录，
  可点击下钻到任意层级。
- 分析快照：每次扫描记录结果，与上一次对比给出「增加/减少了多少」。
- 树图中的目录可直接标记删除，走统一的回收区流程（可还原）。

### 隐私清理

- 新增「隐私」页：扫描编码 Agent 会话（`~/.claude`、`~/.codex` 等）与
  终端/REPL 历史（bash、zsh、fish、python、psql）。
- 删除前有独立确认对话框（Enter 默认取消），只删除扫描到时存在的文件。
- 在 Linux 上，Windows 专属数据源（最近项目、PowerShell 历史）不会出现。

### 可恢复的清理（默认开启）

- 清理默认移入应用自管回收区，并在保留天数（默认 7 天）后自动清除；
  永久删除改为显式选项。
- **按卷回收区**：每个挂载卷拥有自己的回收区，条目留在原卷，不会因为
  「装不下」而被复制到别的盘。
- 回收区按卷展示：卷标签、占用字节、条目数；未挂载卷明确标注且保留条目，
  文件管理器里可在对应卷的 `.clv-trash` 中看到。
- 操作历史与还原：可从 Dashboard / 清理页还原最近一次清理。

### 交互与设置

- 清理页改为分桶卡片，新增选择集、dry-run 语义与失败分类
  （部分成功 / 已取消 / 被跳过不再显示绿色「完成」）。
- 设置页新增：软删除开关 + 保留天数、排除路径编辑器（清理 / 大文件 / 分析
  三种作用域）、扫描预算与深度等数值项。
- 新增「关于」页（版本、系统信息、链接）。
- 新增主题/间距/层次 token，并带对比度回归测试。

## 本版 Linux 适配

- 家目录保护表按平台拆分：`/home` 下的项目与缓存可正常扫描与清理，
  `/usr`、`/etc`、`/var` 等 OS 路径仍被拒绝；`/tmp` 根本身被拒、子目录可删。
- 每卷回收区改用 `/proc/self/mountinfo` 判定挂载点：`/tmp`、`/dev/shm`、
  `/run/user/*` 等易失卷不再被错误解析成 `/.clv-trash`，而是回落到用户回收区
  （跨卷复制回退）或明确拒绝；系统回收区标签显示实际挂载点。
- 临时目录恢复 `TMPDIR → TEMP/TMP → /tmp` 顺序与 Flatpak 沙箱隐藏语义。
- Linux 全局规则表补入 `/var/lib/docker`（Protected / SystemAdvisor，仅诊断，
  使用 `docker system prune` 清理）。
- Linux 专属规则描述顺延为 R221–R225（上游 1.5.1 占用 R219/R220），
  旧设置文件的 `disabled_rule_ids` 会自动迁移，用户「已禁用规则」选择不丢失。
- 侧栏 `Ctrl-4`（启动项）/ `Ctrl-7`（应用）在 Linux 上为 no-op，不再跳到隐藏页。
- 保留 XDG 缓存扫描、浏览器白名单、默认扫描目录与 `$TEMP` 热点子目录规则。

## 安装与运行

### 方式一：解压后直接运行

```bash
tar -xzf clv3000-plus-1.5.1-linux-<arch>.tar.gz
./usr/bin/clv3000-plus
```

### 方式二：安装到系统目录

```bash
tar -xzf clv3000-plus-1.5.1-linux-<arch>.tar.gz
sudo tar -C /usr/local -xzf clv3000-plus-1.5.1-linux-<arch>.tar.gz
clv3000-plus
```

安装后，桌面环境的应用程序菜单会通过 `.desktop` 文件显示「CLV3000 Plus」。

## 已知限制

- 暂不支持系统托盘图标与开机自启（Linux 后端尚未实现）。
- 暂不提供图形化提权；需要清理 root 拥有的文件时，请以 `sudo` 运行。
- 暂不管理 Linux 应用卸载或孤儿应用残留（相关入口已隐藏）。
- 暂不枚举 Linux 启动项（`~/.config/autostart`、`/etc/xdg/autostart`）。
- Flatpak 沙箱内只有 `$HOME` 可见：外接卷 / `/media` 的每卷回收区会按
  「卷不可用」拒绝（fail-safe，不会误删）；`/tmp` 为沙箱私有时不列为清理目标。
- 首次发布主要在 Ubuntu aarch64 上完成验证；其他发行版与 x86_64 建议先
  小范围试用。

## 验证情况

- `cargo test --workspace`：`clv-core` 309 通过（2 ignored）、`clv-platform`
  13 通过、`clv-app` 53 通过（1 ignored），无失败。
- 在 Wayland 会话中实跑，进程存活，无 GTK 托盘初始化崩溃。
- `scripts/bundle-linux.sh` 产出 tar.gz，已校验二进制、`.desktop` 与图标布局。

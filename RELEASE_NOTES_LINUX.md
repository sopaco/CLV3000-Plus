# CLV3000 Plus Linux 版本发布说明

**版本**：1.3.1
**平台**：Linux（x86_64 / aarch64）
**产物**：`clv3000-plus-1.3.1-linux-<arch>.tar.gz`

## 概览

这是 CLV3000 Plus 的首个 Linux 版本。该版本在保持 macOS / Windows 现有行为不变的前提下，补齐了 Linux 的扫描覆盖、清理安全性和可交付能力，可以直接在 Wayland 或 X11 桌面会话中运行。

## 运行环境

- Linux 桌面会话：Wayland 或 X11
- 可用的 OpenGL/EGL 或 Vulkan 图形栈（无独立显卡时可用 llvmpipe 软件渲染）
- 常见 glibc 发行版（构建与验证环境为 Ubuntu）
- 当前发布产物覆盖 `x86_64` 与 `aarch64`

## 新增内容

### 扫描覆盖

- 支持 XDG 缓存根：优先使用 `$XDG_CACHE_HOME`，未设置时回退到 `~/.cache`。
- 新增 Linux 全局缓存规则，覆盖 Cargo、Rustup、npm、Bun、Yarn、pnpm、Gradle、Maven、NuGet、Pub、uv、pip、Poetry、HuggingFace、PyTorch、Go、Composer、ohpm 等常见缓存。
- 浏览器缓存按白名单发现，支持 Chrome、Chromium、Microsoft Edge、Brave 与 Firefox；仅清理缓存目录，不触碰书签、Cookie 和登录状态。
- 默认扫描目录补充 `Workspace`、`src`、`repos`、`git`、`Downloads` 等 Linux 常见项目位置。
- 系统临时目录按热点子目录逐项列出（`Caution`，不默认勾选），避免把整个 `/tmp` 当作单一清理目标。

### 清理可靠性与安全

- Linux 使用真实有效 UID 判断权限：普通用户运行时不再显示无效的“以管理员身份重启”入口。
- 权限不足导致的删除失败会作为普通失败如实上报，并保留系统错误信息；需要时可使用 `sudo` 重新运行。
- 强化破坏性操作保护：禁止直接重命名或删除 `/tmp` 根本身，但其子目录仍可正常清理。
- 回收站（软删除）、硬删除、权限失败分类等清理路径均在 Linux 上通过回归测试。

### 交付与界面

- 新增 Linux 打包脚本 `scripts/bundle-linux.sh`，生成符合 FHS 布局的 tar.gz：
  - `usr/bin/clv3000-plus`
  - `usr/share/applications/clv3000-plus.desktop`
  - `usr/share/icons/hicolor/512x512/apps/clv3000-plus.png`
- 在 Linux 上隐藏当前没有后端支持的功能入口：
  - 侧边栏「应用清理」与「启动项」；
  - 首页「启动项」磁贴；
  - 设置页的「开机自启」与「Windows Installer 缓存」开关。
- CI 增加 Ubuntu 构建任务，覆盖 Linux 的平台依赖与构建验证。

## 安装与运行

### 方式一：解压后直接运行

```bash
tar -xzf clv3000-plus-1.3.1-linux-<arch>.tar.gz
./usr/bin/clv3000-plus
```

### 方式二：安装到系统目录

```bash
tar -xzf clv3000-plus-1.3.1-linux-<arch>.tar.gz
sudo tar -C /usr/local -xzf clv3000-plus-1.3.1-linux-<arch>.tar.gz
clv3000-plus
```

安装后，桌面环境的应用程序菜单会通过 `.desktop` 文件显示「CLV3000 Plus」。

## 已知限制

- 暂不支持系统托盘图标与开机自启（Linux 后端尚未实现）。
- 暂不提供图形化提权；需要清理 root 拥有的文件时，请以 `sudo` 运行。
- 暂不管理 Linux 应用卸载或孤儿应用残留（相关入口已隐藏）。
- 暂不覆盖系统级 `/var` 缓存与全局 Docker 数据目录，避免影响多用户环境。
- 首次发布主要在 Ubuntu aarch64 上完成验证；其他发行版与 x86_64 建议先小范围试用。

## 验证情况

- `cargo test --workspace`：177 个核心测试与 6 个平台测试全部通过。
- 在 Wayland 会话中实跑 12 秒，进程存活，无 GTK 托盘初始化崩溃。
- `scripts/bundle-linux.sh` 成功产出约 9.3 MB 的 tar.gz，已校验二进制、`.desktop` 与图标布局。

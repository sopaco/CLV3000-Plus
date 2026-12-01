# Changelog

依据仓库 `git log --oneline` 与现有 tag 整理；只归纳提交信息中可核实的内容，
不补写提交里没有出现的功能。版本日期取 tag 的创建日期。

> **版本序列说明**：仓库现有 tag 为 `1.0.0`、`1.1.0`、`1.2.1`、`1.2.2`、
> `1.2.3`、`1.2.5`。**`1.2.4` 标签缺失**（序列由 `1.2.3` 直接跳到 `1.2.5`），
> 故本文件不设 1.2.4 一节。另有 `bump app version to 1.2.0` 提交但无
> `1.2.0` tag，其变化归入 `1.2.1`。当前 `Cargo.toml` workspace version 为
> `1.2.5`。

## [Unreleased]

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

<div align="center">
    <img height="320" src="./assets/icons/icon_app.png">

# CLV3000 Plus

**Let agents do the work. Keep the disk space for yourself.**

<a href=".terrain/human"><img alt="Litho Docs" src="https://img.shields.io/badge/Litho-Docs-green?logo=Gitbook&color=%23008a60"/></a>
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
<a href="https://github.com/sopaco/CLV3000-Plus/releases"><img alt="App Download" src="https://img.shields.io/badge/Download-Secure-blue?logo=Download&color=%23008a60"/></a>

<p>
  <a href="./README_zh.md">简体中文</a> ·
  <b>English</b> ·
  <a href="./README_ja.md">日本語</a>
</p>

</div>

You have probably been using AI tools like WorkBuddy, Deepseek Harness, Codex, Claude Code or Cursor.  
Chances are you have piled up quite a few project folders that "seemed useful at the time" and were never opened again — each one carrying caches, dependencies and leftovers from your agents, quietly eating tens of gigabytes.

CLV3000 Plus is a desktop cleanup tool for **Linux, Windows and macOS**, built for people who use AI agents every day — technical or not. It sorts out the mess for you: what can be deleted, how much space it takes, and lets you see everything clearly before you commit.

https://github.com/user-attachments/assets/ed72a0f4-5017-499d-b0e0-52b37542e0da

### Lightweight, portable, ridiculously fast

No bloat, no slowdown. CLV3000 Plus is built with high-performance **Rust** — the same technology behind **Codex** — so it launches, scans and cleans at blazing speed with minimal CPU and memory usage. Even on a machine that is several years old, everything just flies.

| | | |
|:---:|:---:|:---:|
| <img src="assets/snapshots/snapshot_operation_center.webp" width="280" alt="Main window"> | <img src="assets/snapshots/snapshot_aigc_cleaner.webp" height="180" alt="Agent artifacts cleanup"> | <img src="assets/snapshots/snapshot_clean.webp" height="180" alt="Storage optimization"> |
| Main window / Dashboard | Agent artifacts cleanup | Storage optimization |

| | | |
|:---:|:---:|:---:|
| <img src="assets/snapshots/snapshot_theme_cherry.webp" height="180" alt="Cherry Blossom"> | <img src="assets/snapshots/snapshot_theme_aurora.webp" height="180" alt="Aurora"> | <img src="assets/snapshots/snapshot_theme_neon.webp" height="180" alt="Neon"> |
| Theme — Cherry Blossom | Theme — Aurora | Theme — Neon |

---

## What it does for you

- **Finds the experimental projects your agents left behind:** after a scan you get a list showing the **project name, how much space it takes, why it was detected, and how long it has been idle**. Everything is clear at a glance, so you decide what stays and what goes.
- **Safely cleans caches and dependencies:** beyond agent projects, it also locates build caches and dependency directories across tech stacks (such as `node_modules`, `target`, and more).
- **Other handy features**
  - **One-click checkup:** scans common directories and totals up the space you can reclaim.
  - **Startup items management:** lightens the load on boot (macOS / Windows).
  - **Process viewer:** spots the programs hogging your memory.

---

## Simple mode vs. Expert mode

| | Simple mode (recommended) | Expert mode |
|---|---------------------------|-------------|
| Who it's for | Everyday users, non-technical background | Developers, anyone who wants fine-grained control |
| How it explains | Plain language for every item | Full paths and technical details |
| What's preselected | Only "safe" items | More items available |
| Switching | Change anytime in Settings | Change anytime in Settings |

---

### Notes

- Cleanup is **reversible**: items are never deleted outright. They are moved
  into an app-managed recovery area (`data_local_dir()/trash`), which is
  **independent of the OS Trash / Recycle Bin**, and can be restored from the
  app's cleanup history.
- Windows support is a scoped version of the macOS feature set: it covers
  registry uninstall entries and application-residue management, while the
  system-cache enumeration is narrower than on macOS.

---
type: agent_context
project: clv3000-plus
title: Agent Architecture Context
source: .
---

## Project Overview

CLV3000 Plus is a native desktop disk-cleanup app (Linux, Windows, macOS) for people who run AI coding agents daily. It replaces "dig through folders by feel" with an explainable list: every hit states what it is, why it was matched, and whether removal is safe.

Scope: abandoned AI experiment projects and agent sessions, cross-stack build artifacts and dependency caches, per-app and browser caches, orphan residues, the Windows Installer cache, and leftovers from uninstalled apps — plus read-only startup/process/large-file inspection and a disk space analysis page. Cleanup is reversible by default through an app-owned, per-volume recovery area.

Key constraints: risk classification is first-class (`Safe`/`Caution`/`Protected`); no user-facing strings hard-coded in the domain layer; macOS/Windows/Linux differences allowed only in `clv-platform`; exactly one UI dependency (`gpui-kit`).

## Architecture

Single Cargo workspace, three crates, strictly one-way dependencies.

| Container | Role | Depends on |
|-----------|------|------------|
| `clv-app` | Binary `clv3000-plus`: GPUI window, 11 pages, `AppStore`, tray, i18n, theme, worker bridges | `clv-platform`, `clv-core` |
| `clv-platform` | OS adapters: volumes, processes, startup items, elevation, file dialogs, Windows registry/MSI, per-volume recovery-area location | `clv-core` |
| `clv-core` | Pure domain: scan, rules, cleanup, recovery-area semantics, app/agent/system/privacy/analysis discovery | general crates only, no UI |

Layering and cross-cutting conventions:

- **Testable domain**: `clv-core` never imports GPUI; platform data is injected (`Scanner::with_windows_inputs`, `CleanupExecutor::with_trash_locator` / `with_installer_verifier` / `with_elevated`). Without injection the executor falls back to the user recovery area on the system volume.
- **Risk end to end**: scan emits `RiskLevel` → default selection is `Safe` only → `CleanupExecutor::validate_item` re-checks and refuses `Protected` and `SystemAdvisor` items.
- **Typed descriptions**: `ScanItem.description` is a `RuleDescription` enum, resolved per `Language` in the UI layer; `CleanupCategory` drives `CleanupBucket` and page filters — never Chinese strings as business logic.
- **Single policy source**: orphan slot tables, cache/log whitelists and containment checks live only in `orphan_policy.rs`, shared by orphan scans and the apps view.
- **Runtime model**: one main window plus a global `AppStore` (`Entity`, also kept in a static registry for shortcut dispatch). Work runs on `std::thread`, results travel over `mpsc::sync_channel(64)`; `AppStore` polls via `cx.spawn` and calls `cx.notify()`. Progress ticks (throttled ~300 ms) only redraw a standalone `ProgressHud`, so the page tree is not rebuilt at scan frequency.
- **Global busy gate**: scan, cleanup, app scan and app uninstall are mutually exclusive; starting a scan while one runs sets `scan_restart_pending` and cancels the current run.

## Module Map

| Module | Responsibility | Primary paths |
|--------|----------------|---------------|
| Domain model & buckets | `ScanItem`/`ScanReport`/`RiskLevel`/`TechStack`/`CleanupBucket`/`CleanupCategory`, default selection, bucket heuristics | `crates/clv-core/src/models.rs`, `category.rs` |
| Scan engine | Phased scan, time budget, 15-minute directory-size cache, active-project downgrade, nesting prune, progress throttle | `crates/clv-core/src/scanner.rs` |
| Rules & settings | Project/global rule tables, protected subpaths, markers, custom glob rules, schema migration, persistence paths | `crates/clv-core/src/settings/`, `paths.rs` |
| Cleanup executor & recovery area | Path/rule revalidation, allowed roots, dry-run, same-volume move, per-volume usage and purge, restore | `crates/clv-core/src/cleanup.rs` |
| App uninstall domain | Enumerate installed/orphan/registry apps, expand residues by slot policy, `MatchQuality` ranking, merge CLI/link/registry inputs | `crates/clv-core/src/apps.rs` |
| Agent project detection | Known session/cache roots, grouping by `project_root`, structured `AgentReasonPart`, zombie and Git-activity veto | `agent.rs`, `agent_sessions.rs`, `messages/agent_reason.rs` |
| System-level discovery | Per-app caches, browser whitelist caches, orphan residue, temp hotspots, volume advisor | `system_caches.rs`, `orphans.rs`, `orphans_windows.rs`, `orphan_policy.rs`, `temp_hotspots.rs`, `volume_advisor.rs` |
| Installer cache | Orphaned/superseded `.msi`/`.msp` judged from product and patch records | `installer_cache.rs`, `crates/clv-platform/src/windows_installer.rs` |
| Space analysis | Bounded tree measurement, squarified treemap, history snapshots and deltas | `analysis.rs`, `treemap.rs`, `analysis_snapshots.rs` |
| Privacy traces | Narrow named trace locations, irreversible deletion, audit-only history | `crates/clv-core/src/privacy.rs` |
| Platform adapters | Disk volumes, processes, startup, elevation, dialogs, Windows apps/registry/MSI, `TrashLocator` impl | `crates/clv-platform/src/*` |
| App shell, views, i18n | `ClvApp`/`AppStore`/`AppShell`, 11 pages, tray, themes, triple-language strings | `crates/clv-app/src/app/`, `views/`, `ui/`, `i18n/`, `theme.rs` |

## Core Flows

**1. Scan**

1. `AppStore::start_scan` passes the global busy gate, resets counters, creates an `Arc<AtomicBool>` cancel token and calls `spawn_scan`.
2. The worker collects platform inputs (registry/AppData/shortcuts, plus the Installer census when `include_installer_cache` is on), then builds `Scanner::new(settings).with_windows_inputs(..)`.
3. `scan_cancellable` advances in phases: preparing → discovering paths → project scanning → agent sessions → system caches → orphan residue → installer cache → volume advisor, bounded by `scan_budget_ms` (default 120 s) and `max_scan_depth` (default 8); recovery areas (`.clv-trash`) are skipped everywhere.
4. `Done(ScanReport)` writes `last_report`, persists `last_scan.json`, selects all `Safe` items, and distinguishes four end states: cancelled / budget exceeded / completed with errors / complete — a truncated scan never reads as "clean".
5. Hits below 1 MiB are dropped, symlinks are skipped, and repeated scans within `REUSE_TTL` reuse cached directory sizes.

**2. Cleanup and undo**

1. `run_cleanup` takes only currently visible selected items (plus an explicit `run_cleanup_all`); both exclude `Protected`.
2. `spawn_cleanup` splits `RegistryLeftover` from file items, snapshots free disk space, computes `cleanup_allowed_roots`, and injects elevation state, the per-volume trash locator and the installer re-verifier.
3. `validate_item` re-checks absolute path components, system paths, trash component names, allowed roots, exclusions (including reverse nesting), rule-protected subpaths, links and reparse points — once before and once during the move.
4. Files move into the recovery area of **their own volume**: system volume → app-data `trash/`, other local volumes → `<volume>/.clv-trash`. A volume that cannot host an area (read-only, ACL denial, network share) refuses each item and leaves the original untouched.
5. Registry keys are exported with `reg export` before deletion; missing elevation marks `elevation_required` and the UI offers an elevated relaunch.
6. Undo: `restore_trashed` moves entries back; records for unmounted volumes are kept and labelled "volume not mounted"; `purge_old_trash` / `purge_all_trash` run per volume and report unavailable volumes instead of faking success.

**3. App uninstall and agent inspection**

1. `scan_apps` produces an `AppScanReport` of `AppEntry` (bundle plus `related_items`) with `AppSource` separating standard/user/orphan/registry origins.
2. Residues are ranked by `MatchQuality` (BundleId > Name > Fuzzy); only exact `Safe` matches are pre-selected, fuzzy matches never are, and only cache/log subdirectories are listed.
3. Confirmed app bodies and residues reuse the same cleanup pipeline; on Windows an official uninstaller can run first. `HKCU` keys are backed up before removal; `HKLM` is `Protected`.
4. `detect_agent_projects` groups items by `project_root`, adds known agent roots, and surfaces projects from name patterns (vetoed by an active Git reflog), marker files (14-day inactivity gate) or zombie state (all items older than 30 days), each expressed as `AgentReasonPart`.

**4. Space analysis and privacy sweep**

1. The Analysis page measures one folder tree with `analyze_excluding` (depth 6, ≤64 children, ≤64 files, ≤40 000 dirs) and renders either a list with share bars and breadcrumb or a squarified treemap computed by pure `treemap::squarify`.
2. Deletion goes through `AppStore::cleanup_paths` → `CleanupExecutor`, so analysis deletions keep restorability and are bucketed as `Analysis`.
3. A finished analysis records a snapshot (root + top 64 children, last 10 per root, stored in `app_data_dir`), enabling "since N days ago, +1.2 GB" deltas.
4. The Privacy page scans named trace areas (agent transcripts, shell history, recent-file lists) via `scan_privacy(PrivacyRoots, exclude_paths)` and deletes them outright through `PrivacyExecutor` — no recovery area, no undo. A custom dialog keeps focus and Enter on Cancel (`PrivacyEnterCancel`); history keeps an audit-only record.

## Tech Stack

- **Language/build**: Rust edition 2024, workspace version `1.5.1`, resolver 2; release profile `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = "z"`, `strip`.
- **UI**: `gpui-kit 0.12` as the only UI dependency — GPUI direct rendering, custom title bar, `uniform_list` virtual lists, `InputState`/`Textarea`, built-in button variants, `AlertDialog` footers; 6 theme preferences (System, Defender, Blossom, Neon, Aurora, Fluent).
- **System integration**: `tray-icon` + `muda`, `rfd` (folder picking), `sysinfo 0.40` (process/memory/disk), `directories 6` (`ProjectDirs`), `walkdir`, `uuid`, `chrono`, `open`.
- **Platform crates**: Windows `winreg` + `windows-sys` (MSI API, Shell, COM, elevation); macOS `objc` + `plist`; Unix `libc` (`st_dev` volume identity).
- **Serialization/config**: `serde` + `serde_json`, `SETTINGS_SCHEMA_VERSION = 3` with explicit migration (v2→v3 flips soft-delete default to recoverable); all reports are JSON.
- **Observability**: `tracing` + `tracing-subscriber` (env-filter); logs, crash and diagnostic exports land in `diagnostics_dir()`.
- **Packaging**: `build.rs` (icon sync, Windows resource embedding by `CARGO_CFG_TARGET_OS`), `embed-resource`, `rust-embed`, `scripts/bundle-linux.sh`, `bundle-macos.sh`, `bundle-windows.ps1`.
- **Rule localization pipeline**: `scripts/rule-description-translations.json` → `generate-rule-descriptions.py` → `RuleDescription` enum (auto-generated, never hand-edited).

## System Boundaries

| Boundary | Content | Trust / safety policy |
|----------|---------|-----------------------|
| User filesystem | Configured scan roots, build artifacts, package-manager caches, `$TEMP` children, large files | 1 MiB minimum entry; symlinks skipped; no size guessing; nested items pruned; a whole-directory rule is withdrawn if it contains protected subpaths (huggingface/torch and similar) |
| macOS user domain | `~/Library` (Caches/Containers/Group Containers/Saved State/WebKit), `/Applications`, launchd labels | Orphans require a valid reverse-DNS bundle id plus 90 days untouched; mixed slots expose only cache/log subdirectories; sandboxed containers may be OS-denied and are reported separately |
| Windows registry | `HKLM`/`HKCU` uninstall keys, `Software\<vendor>` residue, Run keys | `HKCU` exported with `reg export` before delete; `HKLM` needs elevation and stays `Protected`; registry serves as orphan evidence only, never as a deletable path |
| Windows Installer | `C:\Windows\Installer` `.msi`/`.msp`, MSI product/patch inventory | Cross-check two inventories; unreadable means kept; an incomplete census skips the whole source; every item is re-verified right before removal; admin token required |
| Processes & startup | Running processes, executable paths, login items | Enumerate and toggle only; killing a process is an explicit action |
| Privilege boundary | Normal vs elevated token | `relaunch_elevated` forwards `--scan`; failure reasons surface as actionable prompts, never silently |
| Recovery area | App-owned, per volume: system volume `data_local/trash`, other local volumes `<volume root>/.clv-trash` (hidden on Windows) | Same-volume rename only, never a cross-volume copy; volume identity from the platform (`st_dev`, `GetVolumePathNameW` + serial); network shares and unresolvable volumes refused; paths with a trash component rejected; provenance index stored inside the area; unmounted volumes keep records |
| Network | Only the "open product site" link; no telemetry, no cloud sync | All cleanup decisions are local |

**Persistence** (`ProjectDirs("com", "clv3000", "plus")`): `settings.json`, `ui_session.json`, `last_scan.json`, `last_app_scan.json`, `cleanup_history.json` (history kept 90 days / 500 records) in config; `trash/` and `diagnostics/` under data-local; analysis snapshots in `app_data_dir` (isolated by `CLV_DATA_DIR`); other volumes host their own `.clv-trash` plus index.

## Code Map Index

| Concept | Location | Notes |
|---------|----------|-------|
| Workspace and dependency versions | `Cargo.toml` | Three members; `gpui-kit = "0.12"`; version `1.5.1` |
| Domain types, risk, buckets | `crates/clv-core/src/models.rs`, `category.rs` | `ScanItem`, `RiskLevel`, `CleanupBucket`, `item_cleanup_bucket` |
| Scan engine | `crates/clv-core/src/scanner.rs` | Phases, budget, `REUSE_TTL`, `ACTIVE_PROJECT_DAYS`, trash skip |
| Rule tables and localization | `crates/clv-core/src/settings/{project_rules,global_rules,rule}.rs`, `scripts/` | `exclude_subpaths` declares protected subdirectories |
| Settings and paths | `crates/clv-core/src/settings/mod.rs`, `paths.rs` | `AppSettings`, `trash_dir`, `TRASH_DIR_NAME`, `save_last_scan` |
| Cleanup and recovery area | `crates/clv-core/src/cleanup.rs` | `CleanupExecutor`, `TrashLocator`, `trash_usage`, `purge_*`, `restore_trashed` |
| Per-volume recovery locator | `crates/clv-platform/src/trash.rs` | `TrashVolumes`, write probe, mount detection |
| Orphan residue policy | `crates/clv-core/src/orphan_policy.rs`, `orphans.rs`, `orphans_windows.rs` | Slot tables plus cache/log whitelists shared with the apps view |
| App uninstall domain | `crates/clv-core/src/apps.rs` | `AppEntry`, `MatchQuality`, `WindowsScanInputs`, `scan_apps` |
| Agent detection | `crates/clv-core/src/agent.rs`, `agent_sessions.rs`, `messages/agent_reason.rs` | Reason composition and zombie/Git veto |
| Space analysis | `crates/clv-core/src/analysis.rs`, `treemap.rs`, `analysis_snapshots.rs` | Bounded tree, `squarify`, snapshot store |
| Privacy traces | `crates/clv-core/src/privacy.rs` | `PrivacyKind`, `PrivacyRoots`, `scan_privacy`, `PrivacyExecutor` |
| Platform capabilities | `crates/clv-platform/src/` | `disk.rs`, `process.rs`, `startup.rs`, `elevation.rs`, `dialog.rs`, `windows_apps.rs`, `windows_installer.rs` |
| App state and pages | `crates/clv-app/src/app/state.rs`, `app/mod.rs`, `app/shell.rs`, `app/hud.rs` | `AppStore`, `AppPage` (`page_index` persistence holes at 10/12), `ProgressHud` |
| Worker bridges | `crates/clv-app/src/services/{scan,cleanup,apps}.rs` | Thread + `sync_channel` + poll pattern |
| Views, UI, entry, theme, i18n | `crates/clv-app/src/views/`, `ui/`, `main.rs`, `tray.rs`, `theme.rs`, `i18n/` | `--minimized`/`--scan` args; tray is a no-op stub on Linux (GTK vs GPUI event loop); `I18n::t(zh, en, ja)` inline triples |
```
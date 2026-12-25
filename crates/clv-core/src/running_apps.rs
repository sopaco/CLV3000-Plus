//! Known desktop apps that may still hold the files a cleanup run deletes.
//!
//! Deliberately pure: the caller hands in process names (from
//! `clv_platform::ProcessEnumerator`) and gets back typed apps. `clv-core`
//! must not depend on `sysinfo` or on the platform layer, so this module never
//! enumerates anything itself — it only classifies names it is given.
//!
//! The result feeds a single non-blocking line in the cleanup confirmation.
//! It is a heads-up, not a lock: without Restart Manager / `lsof` we cannot
//! know which file a process holds, so callers must not claim a specific file
//! or use this to block, cancel or kill anything.

/// A desktop app whose cache directory may overlap a cleanup rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunningApp {
    Chrome,
    Edge,
    Firefox,
    Safari,
    Brave,
    Opera,
    Vivaldi,
    Arc,
    Chromium,
    Yandex,
    Browser360,
    QqBrowser,
    Cursor,
    Claude,
    Codex,
    Copilot,
    Windsurf,
    Aider,
    WorkBuddy,
}

impl RunningApp {
    /// Product name as the user sees it in the task manager, dock or menu bar.
    /// Brand names stay untranslated; the sentence around them is localised.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
            Self::Safari => "Safari",
            Self::Brave => "Brave",
            Self::Opera => "Opera",
            Self::Vivaldi => "Vivaldi",
            Self::Arc => "Arc",
            Self::Chromium => "Chromium",
            Self::Yandex => "Yandex Browser",
            Self::Browser360 => "360 Browser",
            Self::QqBrowser => "QQ Browser",
            Self::Cursor => "Cursor",
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Copilot => "Copilot",
            Self::Windsurf => "Windsurf",
            Self::Aider => "Aider",
            Self::WorkBuddy => "WorkBuddy",
        }
    }
}

/// Known apps present in `process_names`, deduped and in table order.
///
/// Empty input (a failed or empty snapshot) yields no hits, so the caller
/// simply shows nothing rather than a "nothing detected" line.
pub fn running_apps_in(process_names: &[String]) -> Vec<RunningApp> {
    let mut hits: Vec<RunningApp> = Vec::new();
    for name in process_names {
        let Some(app) = classify(name) else {
            continue;
        };
        if !hits.contains(&app) {
            hits.push(app);
        }
    }
    hits
}

/// Map one process name to a known app, if any.
///
/// Windows names carry `.exe`; macOS names may contain spaces ("Google
/// Chrome"). Both are normalised by lowercasing and dropping everything that
/// is not alphanumeric, then matched as a substring — except for the short
/// names that occur inside unrelated words, and the companion processes
/// (crash reporters, proxies, updaters, drivers, helpers) that share a
/// browser's name without being it.
fn classify(name: &str) -> Option<RunningApp> {
    let lower = name.trim().to_ascii_lowercase();
    // Drop the Windows suffix before compacting, or "Arc.exe" becomes "arcexe"
    // and stops matching the whole-name rules below.
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    let compact: String = stem.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if compact.is_empty() {
        return None;
    }

    // Companion processes wear the app's name but are not the app: crash
    // reporters, WebView2 hosts, proxies, updaters, drivers and helpers keep
    // running (or run inside other apps) while the browser itself is closed.
    // `msedge_proxy.exe`, `chrome_crashpad_handler.exe` and
    // `MicrosoftEdgeUpdate.exe` would otherwise announce a browser the user
    // never opened.
    if compact.contains("webview")
        || compact.contains("crashpad")
        || compact.contains("crashreport")
    {
        return None;
    }
    if ["proxy", "driver", "updater", "update", "helper"]
        .iter()
        .any(|suffix| compact.ends_with(suffix))
    {
        return None;
    }

    // Longer, more specific names first: "360Chrome" and "Chromium" both
    // contain "chrome", and "MicrosoftEdge" contains "edge".
    const CONTAINS: &[(&str, RunningApp)] = &[
        ("360chrome", RunningApp::Browser360),
        ("qqbrowser", RunningApp::QqBrowser),
        ("chromium", RunningApp::Chromium),
        ("msedge", RunningApp::Edge),
        ("firefox", RunningApp::Firefox),
        ("safari", RunningApp::Safari),
        ("brave", RunningApp::Brave),
        ("vivaldi", RunningApp::Vivaldi),
        ("yandex", RunningApp::Yandex),
        ("chrome", RunningApp::Chrome),
        ("cursor", RunningApp::Cursor),
        ("claude", RunningApp::Claude),
        ("codex", RunningApp::Codex),
        ("copilot", RunningApp::Copilot),
        ("windsurf", RunningApp::Windsurf),
        ("workbuddy", RunningApp::WorkBuddy),
    ];
    if let Some((_, app)) = CONTAINS.iter().find(|(needle, _)| compact.contains(needle)) {
        return Some(*app);
    }

    // "arc", "aider" and "opera" are short enough to sit inside unrelated
    // names ("search", "raider", "operator"), so they only match a whole
    // process name.
    //
    // "Microsoft Edge" (macOS) compacts to one word, but on Windows the same
    // prefix belongs to background components: `MicrosoftEdgeUpdate.exe` is
    // an always-on updater task and `MicrosoftEdgeCP.exe` was the EdgeHTML
    // content process. Matching those would claim the browser is open when it
    // is not, so this name has to be whole. Windows' real browser is
    // `msedge.exe`, covered by the substring table above.
    if compact == "microsoftedge" {
        return Some(RunningApp::Edge);
    }
    if compact == "arc" {
        return Some(RunningApp::Arc);
    }
    if compact == "aider" {
        return Some(RunningApp::Aider);
    }
    if compact == "opera" || compact.starts_with("operagx") {
        return Some(RunningApp::Opera);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn matches_case_insensitively_and_ignores_the_exe_suffix() {
        assert_eq!(
            running_apps_in(&names(&["CHROME.EXE"])),
            vec![RunningApp::Chrome]
        );
        assert_eq!(
            running_apps_in(&names(&["MsEdge.exe"])),
            vec![RunningApp::Edge]
        );
        assert_eq!(
            running_apps_in(&names(&["Google Chrome"])),
            vec![RunningApp::Chrome]
        );
        assert_eq!(
            running_apps_in(&names(&["Microsoft Edge"])),
            vec![RunningApp::Edge]
        );
    }

    #[test]
    fn an_empty_snapshot_has_no_hits() {
        assert!(running_apps_in(&[]).is_empty());
        assert!(running_apps_in(&names(&[""])).is_empty());
    }

    #[test]
    fn unknown_processes_are_not_reported() {
        let unknown = names(&["explorer.exe", "node.exe", "search.exe", "operator.exe"]);
        assert!(running_apps_in(&unknown).is_empty());
    }

    #[test]
    fn several_processes_of_one_app_yield_one_hit() {
        let processes = names(&["chrome.exe", "chrome.exe", "Cursor.exe", "cursor"]);
        assert_eq!(
            running_apps_in(&processes),
            vec![RunningApp::Chrome, RunningApp::Cursor]
        );
    }

    #[test]
    fn specific_browser_names_are_not_reported_as_plain_chrome_or_edge() {
        assert_eq!(
            running_apps_in(&names(&["360chrome.exe"])),
            vec![RunningApp::Browser360]
        );
        assert_eq!(
            running_apps_in(&names(&["chromium.exe"])),
            vec![RunningApp::Chromium]
        );
        // WebView2 hosts run inside other apps; Edge itself may be closed.
        assert!(running_apps_in(&names(&["msedgewebview2.exe"])).is_empty());
    }

    #[test]
    fn edge_background_components_are_not_the_browser() {
        // Caught in QA: the updater runs permanently on Windows, so matching
        // the "microsoftedge" prefix told users to close a browser that was
        // not open. Only `msedge.exe` (and macOS' "Microsoft Edge") count.
        let background = names(&[
            "MicrosoftEdgeUpdate.exe",
            "MicrosoftEdgeCP.exe",
            "MicrosoftEdgeSH.exe",
        ]);
        assert!(running_apps_in(&background).is_empty());
        assert_eq!(
            running_apps_in(&names(&["msedge.exe"])),
            vec![RunningApp::Edge]
        );
    }

    #[test]
    fn short_names_only_match_a_whole_process_name() {
        assert_eq!(running_apps_in(&names(&["Arc.exe"])), vec![RunningApp::Arc]);
        assert_eq!(
            running_apps_in(&names(&["opera.exe", "opera_gx.exe"])),
            vec![RunningApp::Opera]
        );
        assert_eq!(running_apps_in(&names(&["aider"])), vec![RunningApp::Aider]);
        // "raider" contains "aider" but is not the coding agent.
        assert!(running_apps_in(&names(&["raider"])).is_empty());
    }

    #[test]
    fn companion_processes_are_not_the_app() {
        // Same defect class as the updater: these run while the browser is
        // closed (or inside another app) and would announce a browser the
        // user never opened. Caught in QA on this machine's Edge install.
        let companions = names(&[
            "msedge_proxy.exe",
            "msedgewebview2.exe",
            "chrome_crashpad_handler.exe",
            "chrome_proxy.exe",
            "chromedriver.exe",
            "firefox_crashreporter.exe",
            "BraveCrashpadHandler.exe",
            "VivaldiCrashpadHandler.exe",
            "MicrosoftEdgeUpdate.exe",
            "MicrosoftEdgeCP.exe",
            "MicrosoftEdgeSH.exe",
        ]);
        assert!(running_apps_in(&companions).is_empty());
    }

    #[test]
    fn the_real_binaries_still_count() {
        let real = [
            ("msedge.exe", RunningApp::Edge),
            ("chrome.exe", RunningApp::Chrome),
            ("Google Chrome", RunningApp::Chrome),
            ("Microsoft Edge", RunningApp::Edge),
            ("Arc.exe", RunningApp::Arc),
            ("opera.exe", RunningApp::Opera),
            ("aider", RunningApp::Aider),
        ];
        for (name, app) in real {
            assert_eq!(
                running_apps_in(&names(&[name])),
                vec![app],
                "{name} must still count"
            );
        }
    }

    #[test]
    fn agent_tools_are_reported_alongside_browsers() {
        let processes = names(&["Code.exe", "copilot-agent.exe", "WorkBuddy.exe"]);
        assert_eq!(
            running_apps_in(&processes),
            vec![RunningApp::Copilot, RunningApp::WorkBuddy]
        );
    }
}

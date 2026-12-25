//! Text truncation helpers for path and label display.

use crate::prelude::*;
use crate::theme::colors;

/// Minimum character length before using middle-ellipsis layout for paths.
const PATH_MIDDLE_ELLIPSIS_THRESHOLD: usize = 32;

/// Characters pinned at the end of an overlong path label.
///
/// The tail carries the file / folder name and its immediate parent — the
/// part users recognise — while the prefix is allowed to ellipsize.
pub const PATH_TAIL_CHARS: usize = 24;

/// Everything before the last path component, separator included.
///
/// Pairs with [`middle_ellipsis_path`] + the leaf name: rendered back to back
/// they read as one path, so the parent can be muted and the name emphasised
/// without the two halves drifting apart.
pub fn path_parent(path: &std::path::Path) -> String {
    let Some(parent) = path.parent() else {
        return String::new();
    };
    let mut text = parent.display().to_string();
    if !text.is_empty() && !text.ends_with(['/', '\\']) {
        text.push(std::path::MAIN_SEPARATOR);
    }
    text
}

/// Truncate `text` to `max_chars` with an ellipsis in the middle.
pub fn truncate_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    let keep = max_chars - 1;
    let keep_start = keep.div_ceil(2);
    let keep_end = keep - keep_start;
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().take(keep_start).collect::<String>();
    let end = chars.iter().skip(count - keep_end).collect::<String>();
    format!("{start}…{end}")
}

fn is_path_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// Split `text` into an ellipsizing prefix and a pinned tail of at least
/// `tail_chars` characters.
///
/// The whole final path component is always kept in the tail — even when it
/// is longer than `tail_chars` — so narrow rows never cut through the project
/// or folder name. When a separator sits near the start of the tail window,
/// the split moves just past it so the pinned tail starts on a whole path
/// component. Short strings come back unchanged with an empty tail.
pub fn split_path_tail(text: &str, tail_chars: usize) -> (String, String) {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if tail_chars == 0 || len <= tail_chars {
        return (text.to_string(), String::new());
    }
    let mut split = len - tail_chars;

    let comp_end = chars
        .iter()
        .rposition(|&c| !is_path_separator(c))
        .map(|i| i + 1)
        .unwrap_or(0);
    let last_comp_start = chars[..comp_end]
        .iter()
        .rposition(|&c| is_path_separator(c))
        .map(|i| i + 1)
        .unwrap_or(0);
    if split > last_comp_start {
        // The final component is longer than `tail_chars`; pin all of it.
        split = last_comp_start;
    } else {
        let search_end = (split + 6).min(comp_end);
        if let Some(pos) = (split..search_end).find(|&i| is_path_separator(chars[i])) {
            split = pos + 1;
        }
    }
    let prefix: String = chars[..split].iter().collect();
    let tail: String = chars[split..].iter().collect();
    (prefix, tail)
}

fn path_text_style(el: Div) -> Div {
    // Paths are context, not the row's subject: one step below the name
    // (13px body) and in the secondary tone. Same size as the name flattened
    // the hierarchy — the eye had no anchor to land on.
    el.text_size(crate::theme::font_body())
        .text_color(colors::text_secondary())
}

/// Single-line path label whose tail always stays visible.
///
/// The prefix only shrinks (never grows) so it stays flush against the pinned
/// tail: when the full path fits there is no ellipsis and no blank gap between
/// prefix and tail. Callers place `flex_1()` / `w_full()` on the container.
pub fn middle_ellipsis_path(label: impl Into<SharedString>, tail_chars: usize) -> Div {
    let label: SharedString = label.into();
    let label_str = label.to_string();
    let (prefix, tail) = split_path_tail(&label_str, tail_chars);
    if tail.is_empty() {
        return div().min_w_0().truncate().child(label);
    }
    let prefix: SharedString = prefix.into();
    let tail: SharedString = tail.into();
    h_flex()
        .min_w_0()
        .overflow_hidden()
        .child(div().flex_shrink(1.).min_w_0().truncate().child(prefix))
        .child(div().flex_shrink_0().child(tail))
}

/// Single-line path label: short paths truncate at the end; long paths keep
/// their tail pinned and ellipsize the prefix.
pub fn middle_truncated_path(label: impl Into<SharedString>) -> Div {
    let label: SharedString = label.into();
    let label_str = label.to_string();

    if label_str.chars().count() <= PATH_MIDDLE_ELLIPSIS_THRESHOLD {
        path_text_style(div().flex_1().min_w_0().truncate().child(label))
    } else {
        path_text_style(middle_ellipsis_path(label_str, PATH_TAIL_CHARS).flex_1())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_middle_keeps_both_ends() {
        let s = "abcdefghijklmnopqrstuvwxyz";
        assert_eq!(truncate_middle(s, 10), "abcde…wxyz");
    }

    #[test]
    fn truncate_middle_short_string_unchanged() {
        assert_eq!(truncate_middle("short", 10), "short");
    }

    #[test]
    fn split_path_tail_keeps_tail_and_drops_prefix_into_ellipsis_side() {
        let path = "E:\\Proj\\SAW\\CLV3000-Plus\\crates\\clv-app\\src\\views\\cleanup.rs";
        let (prefix, tail) = split_path_tail(path, PATH_TAIL_CHARS);
        assert!(prefix.starts_with("E:\\Proj\\"));
        assert_eq!(
            prefix.chars().count() + tail.chars().count(),
            path.chars().count()
        );
        assert!(prefix.len() + tail.len() == path.len());
        assert!(tail.starts_with("clv-app\\src\\views\\") || tail.starts_with("src\\views\\"));
        assert!(tail.ends_with("cleanup.rs"));
    }

    #[test]
    fn split_path_tail_prefers_component_boundary() {
        let path = "/Users/bob/Workspace/project/target/debug";
        let (prefix, tail) = split_path_tail(path, 12);
        assert_eq!(tail, "target/debug");
        assert_eq!(prefix, "/Users/bob/Workspace/project/");
        assert_eq!(format!("{prefix}{tail}"), path);
    }

    #[test]
    fn split_path_tail_short_string_unchanged() {
        assert_eq!(
            split_path_tail("short/path", 24),
            ("short/path".to_string(), String::new())
        );
    }

    #[test]
    fn split_path_tail_keeps_overlong_final_component_whole() {
        let name = "an-extremely-long-project-or-folder-name";
        let path = format!("E:\\Projects\\src\\{name}");
        let (prefix, tail) = split_path_tail(&path, PATH_TAIL_CHARS);
        assert!(name.chars().count() > PATH_TAIL_CHARS);
        assert_eq!(tail, name, "the folder name must never be cut");
        assert_eq!(prefix, "E:\\Projects\\src\\");
        assert_eq!(format!("{prefix}{tail}"), path);
    }

    #[test]
    fn split_path_tail_always_keeps_whole_last_component() {
        for path in [
            "E:\\Projects\\SAW\\CLV3000-Plus\\crates\\clv-app\\src\\views\\cleanup.rs",
            "/Users/bob/Workspace/project/target/debug",
            "E:\\Projects\\src\\cleanup.rs\\",
        ] {
            let (prefix, tail) = split_path_tail(path, PATH_TAIL_CHARS);
            let last = path
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .unwrap();
            assert!(
                tail.trim_end_matches(['/', '\\']).ends_with(last),
                "tail {tail:?} must contain the whole last component {last:?}"
            );
            assert_eq!(format!("{prefix}{tail}"), path);
        }
    }

    #[test]
    fn split_path_tail_is_unicode_safe() {
        let path = "C:\\用户\\项目\\很长的目录名称\\文件.txt";
        let (prefix, tail) = split_path_tail(path, 8);
        assert!(!tail.is_empty());
        assert_eq!(format!("{prefix}{tail}"), path);
    }
}

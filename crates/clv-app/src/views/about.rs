//! About page: product identity, official links and the host environment.
//!
//! The host information is collected at most once per process when the About
//! tab is first opened — probing CPU brand / memory on every frame would make
//! the settings page noticeably heavier.

use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, corner_control, corner_pill, space};
use clv_core::format_bytes;
use gpui_kit::Stateful;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use std::sync::OnceLock;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use super::super::app::PRODUCT_SITE_URL;

pub const APP_GITHUB_URL: &str = "https://github.com/sopaco/CLV3000-Plus";

const APP_WEBSITE_DISPLAY: &str = "clv3000-plus.netlify.app";
const APP_GITHUB_DISPLAY: &str = "github.com/sopaco/CLV3000-Plus";

#[derive(Debug, Clone)]
struct SystemInfo {
    os: String,
    kernel: String,
    arch: String,
    cpu: String,
    memory: String,
    host: String,
}

fn system_info() -> &'static SystemInfo {
    static INFO: OnceLock<SystemInfo> = OnceLock::new();
    INFO.get_or_init(SystemInfo::collect)
}

impl SystemInfo {
    fn collect() -> Self {
        let os = non_empty(System::long_os_version())
            .or_else(|| non_empty(System::name()))
            .unwrap_or_else(fallback_os_name);

        // Windows reports the OS build as its kernel version; fall back to the
        // OS version string when a platform does not expose a kernel version.
        let kernel = non_empty(System::kernel_version())
            .or_else(|| non_empty(System::os_version()))
            .unwrap_or_else(dash);

        let arch = normalize_arch(&System::cpu_arch());

        let host = non_empty(System::host_name()).unwrap_or_else(dash);

        let (cpu, memory) = cpu_and_memory();
        Self {
            os,
            kernel,
            arch,
            cpu,
            memory,
            host,
        }
    }
}

fn non_empty(result: Result<String, sysinfo::Error>) -> Option<String> {
    result
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn dash() -> String {
    "—".to_string()
}

fn fallback_os_name() -> String {
    match std::env::consts::OS {
        "windows" => "Windows".to_string(),
        "macos" => "macOS".to_string(),
        "linux" => "Linux".to_string(),
        other => other.to_string(),
    }
}

fn normalize_arch(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "x86_64" | "amd64" => "x86_64".to_string(),
        "aarch64" | "arm64" => "ARM64".to_string(),
        "x86" | "i386" | "i686" => "x86".to_string(),
        "" => std::env::consts::ARCH.to_string(),
        _ => trimmed.to_string(),
    }
}

fn cpu_and_memory() -> (String, String) {
    let refreshes = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::everything())
        .with_memory(MemoryRefreshKind::nothing().with_ram());
    let Ok(system) = System::new_with_specifics(refreshes) else {
        return (dash(), dash());
    };

    let brand = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_string())
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(dash);
    let threads = system.cpus().len();
    let cpu = if brand != "—" && threads > 0 {
        format!("{brand} · {threads}")
    } else {
        brand
    };

    let memory = if system.total_memory() > 0 {
        format_bytes(system.total_memory())
    } else {
        dash()
    };
    (cpu, memory)
}

/// The whole About tab content. Settings keeps the page title and tab strip;
/// this returns the scrollable body below them.
pub fn about_page(i18n: &I18n, window: &mut Window, cx: &mut App) -> Div {
    let info = system_info();
    v_flex()
        .w_full()
        .min_w_0()
        .gap(space::section())
        .child(hero_card(i18n))
        .child(link_row(i18n, window, cx))
        .child(system_info_card(i18n, info))
        .child(supported_stacks_card(i18n))
        .child(
            h_flex()
                .w_full()
                .justify_center()
                .pt(space::x1())
                .child(ui::meta_text(i18n.about_footer())),
        )
}

fn hero_card(i18n: &I18n) -> Div {
    div()
        .relative()
        .overflow_hidden()
        .w_full()
        .rounded(crate::theme::corner())
        .border_1()
        .border_color(colors::glass_border())
        .bg(ui::hero_gradient())
        .p(space::x6())
        .flex()
        .items_center()
        .gap(space::x5())
        // One soft accent disc clipped by the card; just enough atmosphere to
        // keep the hero from reading as a flat banner in dark themes.
        .child(ui::glow_orb_public(
            220.,
            colors::accent_secondary(),
            -84.,
            -44.,
        ))
        .child(
            div()
                .size(px(84.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(crate::theme::corner_md())
                .border_1()
                .border_color(colors::glass_border())
                .bg(colors::glass_bg())
                .child(ui::brand_logo(64.)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(space::x2())
                .child(
                    h_flex()
                        .gap(space::x3())
                        .items_center()
                        .flex_wrap()
                        .child(
                            div()
                                .text_size(crate::theme::font_display())
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::text_primary())
                                .child("CLV3000 Plus"),
                        )
                        .child(version_badge(format!(
                            "{} {}",
                            i18n.app_version_label(),
                            i18n.app_version()
                        ))),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_secondary())
                        .child(i18n.about_tagline()),
                ),
        )
}

fn version_badge(label: String) -> Div {
    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(space::x1())
        .px(space::x2())
        .py(space::x1())
        .rounded(corner_pill())
        .border_1()
        .border_color(colors::accent_blue().opacity(0.40))
        .bg(colors::accent_blue_bg())
        .text_size(crate::theme::font_meta())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::accent_text())
        .child(label)
}

fn link_row(i18n: &I18n, window: &mut Window, cx: &mut App) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap(space::x4())
        .child(link_card(
            "about-website-link",
            IconName::Globe,
            i18n.about_website_title(),
            APP_WEBSITE_DISPLAY,
            PRODUCT_SITE_URL,
            window,
            cx,
        ))
        .child(link_card(
            "about-github-link",
            IconName::Github,
            i18n.about_github_title(),
            APP_GITHUB_DISPLAY,
            APP_GITHUB_URL,
            window,
            cx,
        ))
}

fn link_card(
    id: &'static str,
    icon: IconName,
    title: &'static str,
    address: &'static str,
    url: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = ui::focus_id(window, cx, id);
    div()
        .id(id)
        .flex_1()
        .min_w(px(280.))
        .flex()
        .items_center()
        .gap(space::x3())
        .p(space::x4())
        .rounded(crate::theme::corner())
        .border_1()
        .border_color(colors::glass_border())
        .bg(colors::glass_bg())
        .cursor_pointer()
        .track_focus(&focus)
        .focus(|style| ui::focus_ring(style).bg(colors::glass_bg_hover()))
        .hover(|style| {
            style
                .border_color(colors::accent_blue().opacity(0.55))
                .bg(colors::glass_bg_hover())
        })
        .active(|style| style.bg(colors::glass_bg_active()))
        .on_click(move |_, _, _| {
            let _ = open::that(url);
        })
        .child(icon_tile(icon, 40., 20.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(space::hairline())
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors::text_primary())
                        .child(title),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_muted())
                        .truncate()
                        .child(address),
                ),
        )
        .child(
            Icon::new(IconName::ExternalLink)
                .with_size(px(16.))
                .text_color(colors::text_muted()),
        )
}

fn icon_tile(icon: IconName, tile: f32, glyph: f32) -> Div {
    div()
        .size(px(tile))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(corner_control())
        .border_1()
        .border_color(colors::accent_blue().opacity(0.25))
        .bg(colors::accent_blue_bg())
        .child(
            Icon::new(icon)
                .with_size(px(glyph))
                .text_color(colors::accent_text()),
        )
}

fn section_heading(icon: IconName, title: &'static str, subtitle: &'static str) -> Div {
    h_flex()
        .gap(space::x3())
        .items_center()
        .child(icon_tile(icon, 36., 18.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(space::hairline())
                .child(ui::section_title(title))
                .child(ui::meta_text(subtitle)),
        )
}

fn system_info_card(i18n: &I18n, info: &SystemInfo) -> Div {
    ui::card()
        .p(space::x5())
        .flex()
        .flex_col()
        .gap(space::x4())
        .min_w_0()
        .child(section_heading(
            IconName::Cpu,
            i18n.about_system_info_title(),
            i18n.about_system_info_desc(),
        ))
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap(space::x3())
                .child(info_cell(i18n.about_system_os(), &info.os))
                .child(info_cell(i18n.about_system_arch(), &info.arch))
                .child(info_cell(i18n.about_system_cpu(), &info.cpu))
                .child(info_cell(i18n.about_system_memory(), &info.memory))
                .child(info_cell(i18n.about_system_kernel(), &info.kernel))
                .child(info_cell(i18n.about_system_host(), &info.host)),
        )
}

fn info_cell(label: &'static str, value: &str) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(300.))
        .gap(space::x2())
        .px(space::x4())
        .py(space::x3())
        .rounded(corner_control())
        .border_1()
        .border_color(colors::glass_border())
        .bg(colors::glass_bg_soft())
        .child(ui::meta_text(label))
        .child(
            div()
                .text_size(crate::theme::font_body())
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_primary())
                .truncate()
                .child(value.to_string()),
        )
}

fn supported_stacks_card(i18n: &I18n) -> Div {
    ui::card()
        .p(space::x5())
        .flex()
        .flex_col()
        .gap(space::x3())
        .min_w_0()
        .child(section_heading(
            IconName::BookOpen,
            i18n.supported_stacks_title(),
            i18n.about_supported_stacks_desc(),
        ))
        .child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_secondary())
                .child(i18n.supported_stacks_list()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn architecture_names_are_normalized_for_display() {
        assert_eq!(normalize_arch("x86_64"), "x86_64");
        assert_eq!(normalize_arch("amd64"), "x86_64");
        assert_eq!(normalize_arch("aarch64"), "ARM64");
        assert_eq!(normalize_arch("arm64"), "ARM64");
        assert_eq!(normalize_arch("riscv64"), "riscv64");
    }

    #[test]
    fn system_info_collects_non_empty_fields() {
        let info = SystemInfo::collect();
        for (name, value) in [
            ("os", &info.os),
            ("kernel", &info.kernel),
            ("arch", &info.arch),
            ("cpu", &info.cpu),
            ("memory", &info.memory),
            ("host", &info.host),
        ] {
            assert!(!value.trim().is_empty(), "{name} should not be empty");
        }
    }
}

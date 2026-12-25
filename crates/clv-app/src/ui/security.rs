//! Security-software style visual components — lively consumer aesthetic.

use crate::app::state::AppStore;
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, corner, corner_md, corner_pill, corner_sm, space};
use crate::ui::icons::*;
use gpui_kit::component::{Icon, IconName, progress::Progress};
use gpui_kit::{
    Animation, AnimationExt, Hsla, Transformation, ease_out_quint, img, linear_color_stop,
    linear_gradient, point, size, svg,
};
use std::time::Duration;

// ── Gradients & atmosphere ───────────────────────────────────────────────────

pub fn hero_gradient() -> gpui_kit::Background {
    linear_gradient(
        128.,
        linear_color_stop(colors::gradient_hero_start(), 0.0),
        linear_color_stop(colors::accent_blue_bg(), 0.45),
    )
}

pub fn hero_gradient_alt() -> gpui_kit::Background {
    linear_gradient(
        145.,
        linear_color_stop(colors::gradient_hero_alt_start(), 0.0),
        linear_color_stop(colors::accent_blue_bg(), 1.0),
    )
}

pub fn sidebar_gradient() -> gpui_kit::Background {
    linear_gradient(
        175.,
        linear_color_stop(colors::gradient_sidebar_start(), 0.0),
        linear_color_stop(colors::gradient_sidebar_end(), 1.0),
    )
}

pub fn content_gradient() -> gpui_kit::Background {
    linear_gradient(
        168.,
        linear_color_stop(colors::gradient_content_start(), 0.0),
        linear_color_stop(colors::gradient_content_end(), 1.0),
    )
}

pub fn glow_orb_public(size: f32, color: Hsla, top: f32, right: f32) -> Div {
    glow_orb(size, color, top, right)
}

fn glow_orb(size: f32, color: Hsla, top: f32, right: f32) -> Div {
    div()
        .absolute()
        .top(px(top))
        .right(px(right))
        .size(px(size))
        .rounded_full()
        .bg(color.opacity(0.22))
}

// ── Hero orbs ────────────────────────────────────────────────────────────────

/// Quick fly-in at mount, then the orbs settle into a slow breathing loop.
const HERO_ORB_ENTRANCE: Duration = Duration::from_millis(1_440);
/// The orbs start at this fraction of their final size while flying in.
const HERO_ORB_START_SCALE: f32 = 0.45;

/// A plain white disc. The orb color is applied as the sprite's text color, so
/// this single tiny asset covers every orb.
const ORB_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="50" fill="#FFFFFF"/></svg>"##;

/// `0` at `t == 0` with zero velocity, peaking at `1` in the middle of the
/// cycle. Starting and ending at zero lets the looping animation take over from
/// the entrance animation without a jump or a jerk.
fn orb_swell(t: f32) -> f32 {
    (1.0 - (t * std::f32::consts::TAU).cos()) * 0.5
}

/// `0` at `t == 0` on both axes, tracing one smooth loop per cycle and
/// returning to the anchor at `t == 1`.
///
/// A single frequency keeps the direction of travel continuous: the orb never
/// doubles back or crosses its own path, which a two-frequency figure-eight
/// would do and which reads as a tiny shudder on a slow decorative drift.
fn orb_orbit(t: f32) -> (f32, f32) {
    let angle = t * std::f32::consts::TAU;
    (angle.sin(), 1.0 - angle.cos())
}

/// Very slight hue/saturation/lightness drift so the decorative orbs change
/// color instead of only fading.
fn orb_tint(base: Hsla, amount: f32) -> Hsla {
    Hsla {
        h: (base.h + 0.012 * amount).rem_euclid(1.),
        s: (base.s + 0.02 * amount).clamp(0., 1.),
        l: (base.l + 0.035 * amount).clamp(0., 1.),
        a: base.a,
    }
}

#[derive(Clone, Copy)]
enum OrbCorner {
    TopRight,
    BottomLeft,
}

/// A decorative background orb: a quick entrance, then a slow breathing loop.
///
/// The orb's position and size stay fixed in the layout tree and the animation
/// only moves the painted sprite through an SVG transformation. GPUI snaps
/// layout geometry to whole device pixels, so animating `top`/`size` makes a
/// slow drift step one pixel at a time; a paint-time transform keeps every
/// intermediate position, so the motion stays smooth.
#[allow(clippy::too_many_arguments)]
fn hero_orb(
    id: &'static str,
    diameter: f32,
    color: Hsla,
    corner: OrbCorner,
    anchor: (f32, f32),
    entrance_duration: Duration,
    entrance: (f32, f32),
    period: Duration,
    grow: f32,
    drift: (f32, f32),
) -> impl IntoElement {
    let orb = match corner {
        OrbCorner::TopRight => svg().absolute().top(px(anchor.0)).right(px(anchor.1)),
        OrbCorner::BottomLeft => svg().absolute().bottom(px(anchor.0)).left(px(anchor.1)),
    }
    .data(ORB_SVG)
    .w(px(diameter))
    .h(px(diameter))
    .text_color(color);

    orb.with_animations(
        id,
        vec![
            Animation::new(entrance_duration).with_easing(ease_out_quint()),
            Animation::new(period).repeat(),
        ],
        move |el, animation_ix, t| {
            let (offset, scale, alpha, tint) = if animation_ix == 0 {
                // Fly in from just outside the banner: most of the distance is
                // covered in the first few hundred milliseconds.
                let remaining = 1.0 - t;
                (
                    point(px(entrance.0 * remaining), px(entrance.1 * remaining)),
                    HERO_ORB_START_SCALE + (1.0 - HERO_ORB_START_SCALE) * t,
                    t,
                    remaining * 0.4,
                )
            } else {
                let swell = orb_swell(t);
                let (ox, oy) = orb_orbit(t);
                (
                    point(px(ox * drift.0), px(oy * drift.1)),
                    1.0 + grow * swell,
                    1.0 - 0.06 * swell,
                    swell,
                )
            };

            el.with_transformation(
                Transformation::default()
                    .with_scaling(size(scale, scale))
                    .with_translation(offset),
            )
            .text_color(Hsla {
                a: (color.a * alpha).clamp(0., 1.),
                ..orb_tint(color, tint)
            })
        },
    )
}

pub fn glass_card() -> Div {
    // Elevation level 1: hairline + (dark only) a soft shadow. Light skins
    // never stack a medium drop shadow on a light surface — depth there comes
    // from the surface ladder, not from shadow.
    crate::theme::elevation::card(
        div()
            .rounded(corner())
            .border_1()
            .border_color(colors::glass_border())
            .bg(colors::glass_bg()),
    )
}

pub fn soft_card() -> Div {
    div().rounded(corner()).bg(colors::glass_bg_soft())
}

// ── Health score ─────────────────────────────────────────────────────────────

pub fn compute_health(store: &AppStore) -> (u8, String, Hsla) {
    let i18n = store.i18n();
    let scanning = store.scanning;
    // Disk stats start at 0 and would otherwise yield a fake 100.
    let disk_ready = store.disk_total > 0;
    let Some(report) = &store.last_report else {
        if scanning {
            return (0, i18n.health_scanning().to_string(), colors::accent_cyan());
        }
        return (
            0,
            i18n.health_no_scan().to_string(),
            colors::text_secondary(),
        );
    };
    if !disk_ready {
        if scanning {
            return (0, i18n.health_scanning().to_string(), colors::accent_cyan());
        }
        return (
            0,
            i18n.health_no_scan().to_string(),
            colors::text_secondary(),
        );
    }

    // Waiting for the startup enumeration is part of a stable score: showing
    // a score computed from `startup_count == 0` would make it visibly drop a
    // few points a moment later.
    if !store.startup_loaded {
        if scanning {
            return (0, i18n.health_scanning().to_string(), colors::accent_cyan());
        }
        return (
            0,
            i18n.health_loading_startup().to_string(),
            colors::text_secondary(),
        );
    }

    let disk_penalty = (store.disk_used_percent() * 0.30).min(30.) as u8;

    let reclaim_ratio = if store.disk_total > 0 {
        report.safe_reclaimable() as f32 / store.disk_total as f32
    } else {
        0.0
    };
    let junk_penalty = (reclaim_ratio * 40.0).min(40.) as u8;

    let agent_bytes: u64 = report.agent_projects.iter().map(|p| p.total_bytes).sum();
    let agent_ratio = if store.disk_total > 0 {
        agent_bytes as f32 / store.disk_total as f32
    } else {
        0.0
    };
    let agent_penalty = (agent_ratio * 40.0).min(20.) as u8;

    let startup_penalty = ((store.startup_count.min(20) as f32 / 20.0) * 10.0).round() as u8;

    let score = 100u8
        .saturating_sub(disk_penalty)
        .saturating_sub(junk_penalty)
        .saturating_sub(agent_penalty)
        .saturating_sub(startup_penalty);
    let (msg, color) = if scanning {
        (i18n.health_scanning(), colors::accent_cyan())
    } else if score >= 90 {
        (i18n.health_excellent(), colors::safe_green())
    } else if score >= 75 {
        (i18n.health_good(), colors::accent_cyan())
    } else if score >= 55 {
        (i18n.health_fair(), colors::from_hex(0xfbbf24))
    } else {
        (i18n.health_poor(), colors::warn_orange())
    };
    (score, msg.to_string(), color)
}

pub fn health_ring(
    score: u8,
    status: impl Into<SharedString>,
    accent: Hsla,
    scanning: bool,
    i18n: &I18n,
) -> Div {
    let status: SharedString = status.into();
    let ring_color = if scanning {
        colors::accent_cyan()
    } else if score == 0 {
        colors::from_hex(0x64748b)
    } else {
        accent
    };

    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(space::x2())
        .child(
            // Single ring, sized as the hero's anchor: a 168px dial with a 6px
            // arc reads as a gauge at a glance; earlier 112px / 2px looked like
            // a badge. One circle, not a halo stack.
            div()
                .size(px(168.))
                .rounded_full()
                .border(px(6.))
                .border_color(ring_color.opacity(0.8))
                .bg(colors::ring_center_bg())
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(space::hairline())
                .when(scanning, |el| {
                    el.child(crate::ui::loading_spinner(44., colors::accent_cyan()))
                })
                .when(!scanning, |el| {
                    el.child(
                        div()
                            .text_size(px(56.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if score > 0 {
                                ring_color
                            } else {
                                colors::text_muted()
                            })
                            .child(if score > 0 {
                                score.to_string()
                            } else {
                                "—".into()
                            }),
                    )
                    .child(
                        div()
                            .text_size(crate::theme::font_meta())
                            .text_color(colors::text_muted())
                            .child(i18n.health_score_label()),
                    )
                }),
        )
        .child(
            // The status used to hang under the ring as loose text, which read
            // as a stray annotation. As a capsule it belongs to the gauge.
            div()
                .px(space::x3())
                .py(space::hairline())
                .rounded(corner_pill())
                .border_1()
                .border_color(colors::border())
                .bg(colors::bg_card())
                .text_size(crate::theme::font_meta())
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_secondary())
                .child(status),
        )
}

// ── Hero banner ──────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn hero_banner(
    score: u8,
    status: impl Into<SharedString>,
    accent: Hsla,
    scanning: bool,
    scan_label: impl Into<SharedString>,
    on_scan: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    reclaim_summary: Option<impl Into<SharedString>>,
    show_view_details: bool,
    details_label: impl Into<SharedString>,
    on_view_details: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    guard: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    i18n: &I18n,
    cx: &App,
) -> impl IntoElement {
    let scan_label: SharedString = scan_label.into();
    let details_label: SharedString = details_label.into();
    let reclaim_summary: Option<SharedString> = reclaim_summary.map(Into::into);
    let guard: SharedString = guard.into();
    let subtitle: SharedString = subtitle.into();

    // The call site's subtitle is the last-scan sentence while idle — exactly
    // what the guard capsule already says — and the scan hint while a scan is
    // running. Idle therefore renders one sentence (the capsule) and the button
    // row stays at two buttons plus the inline reclaim summary; the scan hint
    // only exists while a scan is actually running, where it rides the
    // subtitle line.
    let show_subtitle = subtitle != guard;

    div()
        .w_full()
        .rounded(corner())
        .relative()
        .overflow_hidden()
        .bg(hero_gradient())
        .shadow_lg()
        // Decorative orbs sit behind the content child (paint order = tree
        // order) at low opacity and in the corners, so they never compete with
        // the title or the summary text in any theme.
        .child(hero_orb(
            "hero-orb-cyan",
            260.,
            colors::accent_cyan().opacity(0.18),
            OrbCorner::TopRight,
            (-125., -39.),
            HERO_ORB_ENTRANCE,
            (120., -96.),
            Duration::from_millis(18_000),
            0.06,
            (8., 4.5),
        ))
        .child(hero_orb(
            "hero-orb-violet",
            180.,
            colors::from_hex(0xa78bfa).opacity(0.16),
            OrbCorner::TopRight,
            (10., 77.),
            HERO_ORB_ENTRANCE + Duration::from_millis(224),
            (76., -76.),
            Duration::from_millis(22_000),
            0.07,
            (-6., 5.),
        ))
        .child(hero_orb(
            "hero-orb-blue",
            130.,
            colors::accent_blue().opacity(0.12),
            OrbCorner::BottomLeft,
            (-26., -39.),
            HERO_ORB_ENTRANCE + Duration::from_millis(448),
            (-88., 78.),
            Duration::from_millis(20_000),
            0.08,
            (6., -4.),
        ))
        .child(
            // Roomier than before: a taller banner with a wider gutter reads as
            // "atmospheric" instead of a flat strip, and the 40px gap keeps the
            // ring and the copy from touching at the 1024px minimum width.
            div().px(space::x8()).py(space::x8()).child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap(space::x8())
                    .flex_wrap()
                    .child(health_ring(score, status, accent, scanning, i18n))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(space::x5())
                            .child(
                                // Guard capsule: the one status sentence, as a
                                // pill that hugs its content rather than a band.
                                div()
                                    .self_start()
                                    .text_sm()
                                    .px(space::x3())
                                    .py(space::x1())
                                    .rounded(corner_sm())
                                    .bg(colors::accent_blue_bg())
                                    .text_color(colors::accent_blue())
                                    .child(guard.clone()),
                            )
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::text_primary())
                                    .child(i18n.hero_title()),
                            )
                            .when(show_subtitle, |el| {
                                el.child(
                                    div()
                                        .text_base()
                                        .text_color(colors::text_secondary())
                                        .child(subtitle.clone()),
                                )
                            })
                            .child(
                                h_flex()
                                    .gap(space::x3())
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        crate::ui::hero_scan_button(
                                            "hero-scan",
                                            scan_label,
                                            scanning,
                                            cx,
                                        )
                                        .on_click(on_scan),
                                    )
                                    .when(show_view_details, |row| {
                                        row.child(
                                            crate::ui::hero_action_button(
                                                "hero-view-details",
                                                details_label,
                                                Some(crate::ui::icons::ACTION_OPEN_FOLDER),
                                                cx,
                                            )
                                            .on_click(on_view_details),
                                        )
                                    })
                                    .when(reclaim_summary.is_some(), |row| {
                                        let summary = reclaim_summary.clone().unwrap();
                                        row.child(
                                            div()
                                                .text_sm()
                                                .text_color(colors::text_secondary())
                                                .child(summary),
                                        )
                                    }),
                            ),
                    ),
            ),
        )
}

pub fn scan_cta_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    scanning: bool,
    cx: &App,
) -> Button {
    crate::ui::hero_scan_button(id, label, scanning, cx)
}

// ── Quick-action tiles ───────────────────────────────────────────────────────

pub fn quick_tile(
    id: &'static str,
    title: &'static str,
    value: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    tint: Hsla,
    focus: &gpui_kit::FocusHandle,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let value: SharedString = value.into();
    let hint: SharedString = hint.into();

    div()
        .id(id)
        .flex_1()
        .min_w(px(160.))
        // Fixed floor so a tile without a hint (large files, startup) is not
        // shorter than its siblings — five tiles sit on one row.
        .min_h(px(96.))
        .p(space::x4())
        .rounded(corner())
        .border_1()
        .border_color(colors::border())
        .bg(colors::glass_bg_soft())
        .cursor_pointer()
        .track_focus(focus)
        .focus(|s| s.border_color(colors::accent_blue()))
        .on_click(on_click)
        .hover(|s| {
            s.bg(colors::glass_bg_hover())
                .border_color(tint.opacity(0.4))
        })
        .active(|s| {
            s.bg(colors::glass_bg_active())
                .border_color(tint.opacity(0.55))
        })
        .child(
            h_flex().h_full().gap(space::x3()).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::hairline())
                    .min_w_0()
                    .child(
                        div()
                            .text_size(crate::theme::font_meta())
                            .line_height(px(16.))
                            .text_color(colors::text_muted())
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(crate::theme::font_display())
                            .line_height(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors::text_primary())
                            .child(value),
                    )
                    .when(!hint.is_empty(), |col| {
                        col.child(
                            div()
                                .text_size(crate::theme::font_meta())
                                .line_height(px(16.))
                                .text_color(colors::text_secondary())
                                .child(hint),
                        )
                    }),
            ),
        )
}

pub fn metric_bar(label: &str, value_pct: f32, color: Hsla) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::x2())
        .child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_secondary())
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_title())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(format!("{value_pct:.0}%")),
                ),
        )
        .child(
            Progress::new(SharedString::from(format!("metric-bar-{label}")))
                .value(value_pct)
                .bg(color)
                .h(px(8.))
                .rounded(corner()),
        )
}

/// Two-part bar (safe / needs review) with absolute-volume legends. The
/// remaining share stays neutral so the bar still reads against total disk
/// size instead of normalising the two reclaimable buckets to 100%.
pub fn segmented_metric_bar(
    safe_label: String,
    safe_pct: f32,
    caution_label: String,
    caution_pct: f32,
) -> Div {
    let safe = safe_pct.clamp(0., 100.);
    let caution = caution_pct.clamp(0., 100. - safe);
    let rest = (100. - safe - caution).max(0.);

    div()
        .flex()
        .flex_col()
        .gap(space::x2())
        .child(
            h_flex()
                .gap(space::x4())
                .flex_wrap()
                .child(legend_dot(safe_label, colors::safe_green()))
                .child(legend_dot(caution_label, colors::warn_orange())),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(8.))
                .rounded(corner())
                .overflow_hidden()
                .bg(colors::panel_divider().opacity(0.35))
                .child(
                    div()
                        .h_full()
                        .flex_grow(safe.max(0.001))
                        .bg(colors::safe_green()),
                )
                .child(
                    div()
                        .h_full()
                        .flex_grow(caution.max(0.001))
                        .bg(colors::warn_orange()),
                )
                .child(div().h_full().flex_grow(rest.max(0.001))),
        )
}

fn legend_dot(label: String, color: Hsla) -> Div {
    h_flex()
        .gap(space::x2())
        .items_center()
        .child(div().size(px(8.)).rounded_full().bg(color))
        .child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_secondary())
                .child(label),
        )
}

// ── Vertical icon navigation ─────────────────────────────────────────────────

const NAV_ITEM_WIDTH: f32 = 72.;

pub fn nav_icon(
    id: &'static str,
    icon: impl Into<Icon>,
    label: &'static str,
    active: bool,
    window: &mut Window,
    cx: &mut App,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hovered = window.use_keyed_state(id, cx, |_, _| false);
    let focus = super::focus_id(window, cx, id);
    let is_hovered = *hovered.read(cx);
    let icon_color = if active || is_hovered {
        colors::accent_blue()
    } else {
        colors::text_muted()
    };
    let icon = icon.into().with_size(px(24.)).text_color(icon_color);

    div()
        .id(id)
        .relative()
        .w(px(NAV_ITEM_WIDTH))
        .min_h(px(56.))
        .py(space::x2())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(space::x1())
        .cursor_pointer()
        // A square tile, not a capsule: hover and the selected state both fill
        // the whole 72px item. The selected fill is the indicator now, so the
        // old 3x18px accent bar on the left edge is gone — two markers for one
        // state read as noise.
        .rounded(crate::theme::corner_sm())
        .track_focus(&focus)
        .focus(|style| style.bg(colors::accent_blue_bg().opacity(0.7)))
        .on_click(on_click)
        .when(active, |el| el.bg(colors::accent_blue_bg()))
        .when(!active, |el| {
            // Hover is the same accent fill as selection, only weaker: a single
            // rule that stays monotonic in both themes. The dedicated hover
            // token cannot do that — in the light palettes it is a neutral
            // #f0f0f0 that vanishes on the light rail, and in the dark ones it
            // is *brighter* than the selected fill (#1a4360 vs #113247), which
            // would make a hovered row outshine the active one.
            el.hover(|s| s.bg(colors::accent_blue_bg().opacity(0.5)))
                .active(|s| s.bg(colors::accent_blue_bg().opacity(0.75)))
        })
        .on_hover({
            let hovered = hovered.clone();
            move |&h, _, cx| {
                hovered.update(cx, |state, _| *state = h);
            }
        })
        .child(icon)
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(crate::theme::font_body())
                .line_height(px(16.))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    colors::accent_text()
                } else {
                    colors::text_muted()
                })
                .child(label),
        )
}

pub fn brand_logo(size: f32) -> impl IntoElement {
    img(ICON_APP_LOGO).size(px(size)).rounded(corner_md())
}

/// Sidebar brand mark. Clicking it opens the product site in the default browser.
pub fn sidebar_logo(
    window: &mut Window,
    cx: &mut App,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let focus = super::focus_id(window, cx, "sidebar-logo");
    div()
        .id("sidebar-logo")
        .w_full()
        .py(space::x4())
        .flex()
        .flex_col()
        .items_center()
        .cursor_pointer()
        // Same radius as the nav tiles below it: the logo is the first item in
        // the same column, so its hover / focus base must not be a different
        // shape.
        .rounded(crate::theme::corner_sm())
        .track_focus(&focus)
        // The generic focus_ring draws a hard 1px rectangle around this whole
        // wide block — it reads as a file-selection outline. A soft rounded
        // tint keeps keyboard focus visible while matching the nav items.
        .focus(|style| style.bg(colors::accent_blue_bg().opacity(0.7)))
        .hover(|style| style.bg(colors::accent_blue_bg().opacity(0.5)))
        .active(|style| style.bg(colors::accent_blue_bg().opacity(0.75)))
        .on_click(on_click)
        .child(brand_logo(48.))
}

/// Page heading used by the older view modules — delegates to
/// [`crate::ui::page_header`] so there is exactly one header component.
pub fn page_banner(title: impl Into<SharedString>, subtitle: impl Into<SharedString>) -> Div {
    crate::ui::page_header(title, Some(subtitle.into())).mb(space::x4())
}

pub fn empty_state_loading(title: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    glass_card()
        .p(space::x5())
        .flex()
        .flex_col()
        .items_center()
        .gap(space::x3())
        .child(crate::ui::loading_spinner(
            28.,
            colors::accent_cyan().opacity(0.85),
        ))
        .child(
            div()
                .text_size(crate::theme::font_title())
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_secondary())
                .child(title.into()),
        )
        .child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_muted())
                .child(hint.into()),
        )
}

pub fn empty_state(
    icon: IconName,
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
) -> Div {
    let mut state = glass_card()
        .p(space::x5())
        .flex()
        .flex_col()
        .items_center()
        .gap(space::x3())
        .child(
            Icon::new(icon)
                .with_size(px(40.))
                .text_color(colors::text_muted()),
        )
        .child(
            div()
                .text_size(crate::theme::font_title())
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_secondary())
                .child(title.into()),
        );
    if let Some(hint) = hint {
        state = state.child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_muted())
                .child(hint),
        );
    }
    state
}

#[allow(clippy::too_many_arguments)]
fn inline_progress_bar(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    pct: f32,
    accent: Hsla,
    cancel_id: &'static str,
    cancel_label: impl Into<SharedString>,
    on_cancel: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    glass_card()
        .mb(space::x4())
        .p(space::x4())
        .border_color(accent.opacity(0.35))
        .child(
            v_flex()
                .gap(space::x3())
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(space::x2())
                                .items_center()
                                .child(crate::ui::loading_spinner(18., accent))
                                .child(
                                    div()
                                        .text_size(crate::theme::font_body())
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::text_primary())
                                        .child(title.into()),
                                ),
                        )
                        .child(
                            crate::ui::ghost_pill(cancel_id, cancel_label, false, cx)
                                .on_click(on_cancel),
                        ),
                )
                .child(
                    Progress::new(SharedString::from(format!("{cancel_id}-progress")))
                        .value(pct)
                        .bg(accent)
                        .h(px(8.))
                        .rounded(corner()),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_secondary())
                        .child(detail.into()),
                ),
        )
}

/// Inline scan progress — shown while background scan is running.
pub fn scan_progress_bar(
    i18n: &I18n,
    phase: &str,
    items_found: usize,
    bytes_found: u64,
    current_path: Option<&str>,
    on_cancel: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let pct = (items_found.min(80) as f32 / 80.0 * 100.0).min(99.0);
    inline_progress_bar(
        i18n.fast_scanning(),
        i18n.scan_bar_detail(phase, items_found, bytes_found, current_path),
        pct,
        colors::accent_cyan(),
        "scan-cancel",
        i18n.cancel(),
        on_cancel,
        cx,
    )
}

/// Inline cleanup progress — shown while background cleanup is running.
#[allow(clippy::too_many_arguments)]
pub fn cleanup_progress_bar(
    i18n: &I18n,
    completed: usize,
    total: usize,
    freed_bytes: u64,
    pending: bool,
    current_path: Option<&str>,
    on_cancel: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let pct = if total == 0 {
        0.0
    } else {
        (completed as f32 / total as f32 * 100.0).min(99.0)
    };
    inline_progress_bar(
        i18n.cleanup_progress_title(),
        i18n.cleanup_progress_detail(completed, total, freed_bytes, current_path, pending),
        pct,
        colors::accent_blue(),
        "cleanup-cancel",
        i18n.cancel(),
        on_cancel,
        cx,
    )
}

//! Shared UI building blocks.

mod controls;
mod icons;
mod list;
mod security;
mod text;

pub use controls::*;
pub use icons::*;
pub use list::*;
pub use security::*;
pub use text::*;

use crate::i18n::{self, I18n};
use crate::prelude::*;
use crate::theme::{colors, corner_sm, space};
use clv_core::RiskLevel;
use gpui_kit::component::menu::{self, ContextMenuExt, DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::{
    Animation, AnimationExt, ClipboardItem, ElementId, Hsla, InteractiveElement, Stateful,
    ease_in_out, relative,
};
use std::time::Duration;

// ── Layout ────────────────────────────────────────────────────────────────────

/// One row of a dense table: full width, a hairline underneath, no card, the
/// page showing through. Every list (cleanup, large files, analysis, process,
/// apps, startup, agent) uses this shape so a "table" reads as one table on
/// every page instead of a stack of cards on some of them.
///
/// Callers add their own height and padding; a selected row goes through
/// [`row_selected`].
pub fn list_row() -> Div {
    div().w_full().border_b_1().border_color(colors::border())
}

/// Selection wash for a [`list_row`]: one faint accent tint, nothing else. No
/// second border and no second color — a selected row must not restyle the row
/// into a card.
pub fn row_selected(el: Div) -> Div {
    el.bg(colors::accent_blue().opacity(0.06))
}

/// Hover + pressed background for custom clickable surfaces (not gpui-kit Button).
pub fn surface_pressable(el: Stateful<Div>) -> Stateful<Div> {
    el.hover(|s| s.bg(colors::accent_blue_bg_hover().opacity(0.55)))
        .active(|s| s.bg(colors::accent_blue_bg_pressed().opacity(0.75)))
}

/// Persistent focus handle for a hand-rolled clickable surface.
///
/// Pair with [`focus_ring`]: `track_focus` makes the element reachable with
/// Tab, and GPUI turns Enter / Space on a focused element into its `on_click`.
/// The handle must survive re-renders — a fresh one per frame would drop the
/// keyboard focus immediately — hence keyed window state.
pub fn focus_id(
    window: &mut Window,
    cx: &mut App,
    id: impl Into<gpui_kit::ElementId>,
) -> gpui_kit::FocusHandle {
    window
        .use_keyed_state(id, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone()
}

/// Visible keyboard-focus ring for surfaces that are not gpui-kit buttons.
pub fn focus_ring(style: gpui_kit::StyleRefinement) -> gpui_kit::StyleRefinement {
    style.border_1().border_color(colors::accent_blue())
}

/// Vertical scroll region — place inside a `flex_1 min_h_0` parent.
pub fn scroll_y(content: impl IntoElement) -> impl IntoElement {
    div()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_y_scrollbar()
        .child(content)
}

/// Fade-in wrapper when switching main content pages.
pub fn page_transition(
    page_key: impl Into<ElementId>,
    content: impl IntoElement,
) -> impl IntoElement {
    div()
        .size_full()
        .min_h_0()
        .min_w_0()
        .child(content)
        .with_animation(
            page_key,
            Animation::new(Duration::from_millis(220)).with_easing(ease_in_out),
            |el, delta| el.opacity(delta),
        )
}

/// Subtle horizontal rule between panels.
pub fn panel_divider() -> Div {
    div().w_full().h(px(1.)).bg(colors::panel_divider())
}

// ── Typography ──────────────────────────────────────────────────────────────

/// Page title — 20px semibold (level 1).
pub fn page_title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(crate::theme::font_page_title())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::text_primary())
        .child(text.into())
}

/// Page subtitle — 13px secondary, optional: only when it carries a number or
/// state the title does not already say.
pub fn page_subtitle(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(crate::theme::font_body())
        .text_color(colors::text_secondary())
        .child(text.into())
}

/// Section heading inside a page — 15px semibold (level 2).
pub fn section_title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(crate::theme::font_title())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::text_primary())
        .child(text.into())
}

/// One header component for every page: title + optional subtitle.
pub fn page_header(
    title: impl Into<SharedString>,
    subtitle: Option<impl Into<SharedString>>,
) -> Div {
    let mut header = div()
        .flex()
        .flex_col()
        .gap(space::x1())
        .child(page_title(title));
    if let Some(subtitle) = subtitle {
        header = header.child(page_subtitle(subtitle));
    }
    header
}

/// Body copy — 13px, secondary colour.
pub fn body_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(crate::theme::font_body())
        .text_color(colors::text_secondary())
        .child(text.into())
}

/// Meta / caption line — 12px muted.
pub fn meta_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(crate::theme::font_meta())
        .text_color(colors::text_muted())
        .child(text.into())
}

/// Neutral informational pill, e.g. the "> 100 MB" threshold next to a title.
/// Deliberately not accent-coloured: blue is reserved for interactive things.
pub fn chip(label: impl Into<SharedString>) -> Div {
    div()
        .flex_shrink_0()
        .px(space::x2())
        .py(space::x1())
        .rounded(crate::theme::corner_pill())
        .border_1()
        .border_color(colors::border())
        .bg(colors::glass_bg_soft())
        .text_size(crate::theme::font_meta())
        .text_color(colors::text_secondary())
        .child(label.into())
}

/// Share-of-total rule painted along the **bottom edge** of a row.
///
/// A full-height tinted block read as a second selection state: stacked with
/// the accent wash of a ticked row it turned that row two-tone (grey over
/// blue). A 2px rule keeps the proportional reading — a bigger folder draws a
/// longer rule — while staying out of the text's way and out of the
/// selection's colour.
///
/// `relative()` + an absolutely positioned layer instead of a canvas: no
/// measured width, no extra layout pass, and it works inside a virtualized row
/// as long as the parent is `relative`. A zero fraction draws nothing — an
/// empty folder must not show a sliver that reads as "some data". Below 1% it
/// draws nothing either: at that width the rule is shorter than the pick-up
/// point of the eye and reads as an artefact rather than as "0.4%".
pub fn share_bar(fraction: f32, color: Hsla) -> Div {
    let fraction = fraction.clamp(0., 1.);
    if fraction < 0.01 {
        return div().absolute().left_0().bottom(px(0.)).h(px(0.)).w(px(0.));
    }
    div()
        .absolute()
        .left_0()
        .bottom(px(0.))
        .h(px(2.))
        .w(relative(fraction))
        .bg(color.opacity(0.40))
}

// ── Cards ───────────────────────────────────────────────────────────────────

pub fn card() -> Div {
    glass_card()
}

pub fn empty_state(icon: IconName, title: impl Into<SharedString>) -> Div {
    security::empty_state(icon, title, None)
}

pub fn empty_state_hint(
    icon: IconName,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
) -> Div {
    security::empty_state(icon, title, Some(hint.into()))
}

pub fn empty_state_loading(title: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    security::empty_state_loading(title, hint)
}

/// Animated loading spinner (rotates continuously).
pub fn loading_spinner(size: f32, color: gpui_kit::Hsla) -> gpui_kit::component::spinner::Spinner {
    gpui_kit::component::spinner::Spinner::new()
        .with_size(gpui_kit::component::Size::Size(px(size)))
        .color(color)
}

// ── Buttons ─────────────────────────────────────────────────────────────────

/// Filled primary / CTA button — white label & icon on accent background.
///
/// Uses the **built-in** `Primary` variant so the fill comes from `theme.tokens`
/// as a solid `Background`. Deliberately NOT `ButtonCustomVariant`: gpui-kit
/// mixes a custom `color` with transparency for the resting state
/// (`button.rs`: `colors.color.mix_oklab(transparent, 0.2)`), so the un-clicked
/// button shows ~80% alpha — it bleeds the page background and reads as washed
/// out / dirty, while hover & active stay fully opaque. The built-in tokens
/// have no such blend.
pub fn hero_scan_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    scanning: bool,
    cx: &App,
) -> Button {
    action_button(id, label, Some(ACTION_SCAN), true, cx).loading(scanning)
}

pub fn action_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Option<IconName>,
    primary: bool,
    _cx: &App,
) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    let mut btn = std_button(Button::new(id).label(label));
    if let Some(name) = icon {
        let icon_color = if primary {
            colors::on_accent()
        } else {
            colors::accent_blue()
        };
        btn = btn.icon(Icon::new(name).with_size(px(20.)).text_color(icon_color));
    }
    if primary {
        // Solid accent fill straight from the theme tokens (`button_primary`),
        // no blend, no stacked border, no drop shadow.
        lg_button(btn.primary())
    } else {
        // Built-in `Default` variant: token-driven solid card fill plus the
        // theme's 1px input border.
        btn.border_1().border_color(colors::border())
    }
}

/// Hero-row secondary action: outline styling, but the **large** CTA box
/// (`BTN_H_LG`) so it sits flush with [`hero_scan_button`] in the same row.
///
/// Plain [`action_button`] uses the standard 38px control height; used next to
/// the 42px CTA the row reads as misaligned.
pub fn hero_action_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Option<IconName>,
    cx: &App,
) -> Button {
    lg_button(action_button(id, label, icon, false, cx))
}

/// Destructive action, solid tier: dialog confirm and page-level destructive
/// CTAs (`danger_fill` + white, same box as a standard button).
///
/// This is the fourth member of the button set — primary, secondary, ghost,
/// danger. Row-level destructive actions use [`danger_row`] instead: a column of
/// solid red rows would read as an alarm rather than a table.
pub fn danger_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    std_button(Button::new(id.into()).label(label).danger())
}

/// Destructive CTA that only wears the danger fill once it can actually fire.
///
/// A *disabled* danger button is the loudest thing on an empty page: gpui-kit
/// fades the solid fill, so the resting CTA reads as a pale pink slab above a
/// list of nothing. Pass `armed = false` and it renders as a plain disabled
/// button; pass `true` and it is the solid danger tier.
pub fn danger_cta(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    armed: bool,
) -> Button {
    let button = Button::new(id.into()).label(label);
    let button = if armed { button.danger() } else { button };
    std_button(button).disabled(!armed)
}

/// Destructive action, row tier: danger text, no fill at rest, a faint
/// `red_bg` only under the pointer. Compact, because it lives inside a row.
///
/// Deliberately a `Div`, not a `Button`: gpui-kit's `Ghost` variant registers
/// its own `hover` during render, so a second `.hover(..)` panics ("hover style
/// already set"), and its built-in hover fill is the blue accent wash — wrong
/// for a delete. A custom `ButtonCustomVariant` is worse still (its resting fill
/// is blended 20% toward transparent). A row action that never paints a fill
/// until hovered is exactly a styled `Div`.
pub fn danger_row(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .px(crate::theme::space::x2())
        .py(crate::theme::space::x1())
        .rounded(crate::theme::corner_sm())
        .text_size(crate::theme::font_body())
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors::red())
        .cursor_pointer()
        .hover(|s| s.bg(colors::red_bg()))
        .child(label.into())
}

/// Dialog footer button: both footer buttons get the same box, so a short
/// label never renders as a tiny pill next to a stretched one. `flex_shrink_0`
/// keeps the pair content-sized — a footer that stretches its buttons reads as
/// two text fields.
pub fn dialog_button(btn: Button) -> Button {
    std_button(btn).min_w(px(88.)).flex_shrink_0()
}

/// Inline text action: accent label, no fill, content width, 28px tall.
/// Used for the secondary action inside banners ("restart as administrator")
/// and row-level links, instead of a full bordered button.
pub fn text_action(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    sm_button(Button::new(id.into()).label(label).ghost())
        .text_size(crate::theme::font_body())
        .px(space::x1())
}

/// Link inside a dialog body (e.g. "restart as administrator" under a failure
/// list). Deliberately a `Div`, not [`text_action`]: a `Button` is focusable, and
/// a dialog gives initial focus to its first focusable element — the link then
/// wears a focus ring and, being the widest child of the body column, stretches
/// to full width and reads as a text field. A link has no business holding
/// focus anyway; it borrows the same look as the row-level "view details" links.
pub fn inline_link(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .text_size(crate::theme::font_body())
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors::accent_text())
        .cursor_pointer()
        .hover(|style| style.underline())
        .child(label.into())
}

pub fn ghost_pill(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    _cx: &App,
) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    let btn = std_button(Button::new(id).label(label)).rounded(corner_sm());
    if active {
        // Built-in `Secondary` variant gives the token-driven solid tint; the
        // accent border is drawn on the element. Avoids `ButtonCustomVariant`,
        // whose resting color is blended 20% toward transparent (see button.rs).
        btn.border_1()
            .border_color(colors::accent_blue())
            .secondary()
    } else {
        btn.ghost()
    }
}

pub fn open_path_button(id: SharedString, path: &std::path::Path, i18n: &I18n) -> Button {
    let open_path = folder_open_target(path);
    sm_button(
        Button::new(id)
            .icon(Icon::new(ACTION_OPEN_FOLDER).with_size(px(18.)))
            .label(i18n.open_location())
            .ghost(),
    )
    .on_click(move |_, _, _| {
        open::that(&open_path).ok();
    })
}

/// Right-click context menu for path-bearing rows: Open Location / Copy Path.
///
/// `row` must already carry a stable element id (`.id(eid(..))`): the context
/// menu keys its open state off that id, and rows sharing the call-site
/// fallback id would each paint their own copy of the open menu.
pub fn ctx_menu<E>(row: E, path: &std::path::Path, i18n: &I18n) -> menu::ContextMenu<E>
where
    E: InteractiveElement + ParentElement + Styled + IntoElement + 'static,
{
    let open_target = folder_open_target(path);
    let path_text = path.display().to_string();
    let open_label = i18n.open_location();
    let copy_label = i18n.copy_path();
    row.context_menu(move |menu, _, _| {
        // The builder may run on every right-click; clone per invocation.
        let open_target = open_target.clone();
        let path_text = path_text.clone();
        menu.item(
            PopupMenuItem::new(open_label)
                .icon(Icon::new(ACTION_OPEN_FOLDER))
                .on_click(move |_, _, _| {
                    open::that(&open_target).ok();
                }),
        )
        .item(
            PopupMenuItem::new(copy_label)
                .icon(Icon::new(IconName::Copy))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(path_text.clone()));
                }),
        )
    })
}

/// Visible "more actions" trigger for a path-bearing row.
///
/// Right-click still opens the same Open Location / Copy Path menu (see
/// [`ctx_menu`]), but nothing in the UI advertises that, so new users never
/// find it. This ellipsis button is the discoverable entry point.
pub fn row_actions_menu(
    id: impl Into<SharedString>,
    path: &std::path::Path,
    i18n: &I18n,
) -> impl IntoElement {
    let open_target = folder_open_target(path);
    let path_text = path.display().to_string();
    let open_label = i18n.open_location();
    let copy_label = i18n.copy_path();

    let trigger = Button::new(id.into())
        .icon(Icon::new(IconName::EllipsisVertical).with_size(px(16.)))
        .ghost()
        .w(space::x8())
        .h(crate::theme::control::height_sm())
        .cursor_pointer();

    trigger.dropdown_menu_with_anchor(gpui_kit::Anchor::TopRight, move |menu, _, _| {
        // The menu builder is `Fn` (it can run on every open), so the captured
        // path values are cloned per invocation instead of being moved out.
        let open_target = open_target.clone();
        let path_text = path_text.clone();
        menu.item(
            PopupMenuItem::new(open_label)
                .icon(Icon::new(ACTION_OPEN_FOLDER))
                .on_click(move |_, _, _| {
                    open::that(&open_target).ok();
                }),
        )
        .item(
            PopupMenuItem::new(copy_label)
                .icon(Icon::new(IconName::Copy))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(path_text.clone()));
                }),
        )
    })
}

/// Open a directory as-is; for a file, open its parent folder.
pub fn folder_open_target(path: &std::path::Path) -> std::path::PathBuf {
    if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf())
    }
}

// ── Badges ──────────────────────────────────────────────────────────────────

pub fn risk_badge(risk: RiskLevel, lang: clv_core::Language) -> Div {
    let (bg, border, fg) = match risk {
        RiskLevel::Safe => (
            colors::risk_safe_bg(),
            colors::risk_safe_border(),
            colors::green(),
        ),
        RiskLevel::Caution => (
            colors::risk_caution_bg(),
            colors::risk_caution_border(),
            colors::risk_caution_fg(),
        ),
        RiskLevel::Protected => (colors::red_bg(), colors::red_border(), colors::red()),
    };
    // Tinted background + 1px border already carry the risk level; the previous
    // 4px solid bar stacked a third redundant accent on top of it.
    //
    // Badge dimensions come from the shared scale: 8px inline, 4px block, and
    // the meta text step. The old 12/6 padding made the badge ~33px tall and
    // crowded the fixed-height rows next to 14px text.
    h_flex()
        .items_center()
        .gap(space::x2())
        .px(space::x2())
        .py(space::x1())
        .rounded(corner_sm())
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(
            div()
                .text_size(crate::theme::font_meta())
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(i18n::risk_label(lang, risk).to_string()),
        )
}

/// Inline risk label for dense list rows: plain colored text instead of a
/// filled badge, so a long list stays calm and does not turn into zebra
/// stripes. Filled badges stay for detail panes and confirmation dialogs.
pub fn risk_text(risk: RiskLevel, lang: clv_core::Language) -> Div {
    div()
        .flex_shrink_0()
        .text_size(crate::theme::font_meta())
        .font_weight(FontWeight::MEDIUM)
        .text_color(risk_text_color(risk))
        .child(i18n::risk_label(lang, risk).to_string())
}

fn risk_text_color(risk: RiskLevel) -> gpui_kit::Hsla {
    match risk {
        // Green / amber / red carry three distinct hues; the text label itself
        // also names the level, so colour is never the only cue.
        RiskLevel::Safe => colors::green(),
        RiskLevel::Caution => colors::risk_caution_fg(),
        RiskLevel::Protected => colors::red(),
    }
}

pub fn setting_row(label: &str, desc: &str, control: Switch) -> Div {
    card()
        .p(space::x4())
        .child(setting_row_inline(label, desc, control))
}

/// Same label / description / control row **without** card chrome.
///
/// Use this when the row already sits inside a card — nesting `card()` inside
/// another card stacks two borders + two shadows and reads as a visual seam.
pub fn setting_row_inline(label: &str, desc: &str, control: Switch) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap(space::x4())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::x1())
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::text_primary())
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_secondary())
                        .child(desc.to_string()),
                ),
        )
        .child(control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_text_color_distinguishes_levels_without_filled_badges() {
        assert_eq!(risk_text_color(RiskLevel::Safe), colors::green());
        assert_eq!(
            risk_text_color(RiskLevel::Caution),
            colors::risk_caution_fg()
        );
        assert_eq!(risk_text_color(RiskLevel::Protected), colors::red());
        assert_ne!(
            risk_text_color(RiskLevel::Safe),
            risk_text_color(RiskLevel::Caution)
        );
        assert_ne!(
            risk_text_color(RiskLevel::Caution),
            risk_text_color(RiskLevel::Protected)
        );
    }
}

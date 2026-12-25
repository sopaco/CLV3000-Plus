//! Virtualized list helpers (`uniform_list` + flex-safe scroll layout).

use crate::prelude::*;
use crate::theme::space;
use crate::ui::text::{PATH_TAIL_CHARS, middle_ellipsis_path, path_parent, truncate_middle};
use clv_core::Language;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::{
    ElementId, ListSizingBehavior, Subscription, UniformListScrollHandle, uniform_list,
};
use std::ops::Range;

/// A cached search `InputState` together with the language it was created for.
/// Placeholders are translated, so switching the UI language must rebuild the
/// input instead of returning a stale placeholder. The subscription is bundled
/// here so dropping the cache detaches it (RAII).
pub struct SearchInput {
    state: Entity<InputState>,
    _subscription: Subscription,
    lang: Language,
}

/// Lazily create a search `InputState` and subscribe to change events.
///
/// The cache is keyed by [`Language`]: when the active language differs from
/// the one the input was created for, a fresh `InputState` is built with the
/// new placeholder. The current text is carried over so the visible query
/// never desyncs from the stored query on a language switch.
pub fn ensure_search_input<V>(
    slot: &mut Option<SearchInput>,
    placeholder: impl Into<SharedString>,
    initial: impl Into<SharedString>,
    lang: Language,
    window: &mut Window,
    cx: &mut Context<V>,
    on_change: impl Fn(&mut V, String, &mut Context<V>) + 'static,
) -> Entity<InputState>
where
    V: Render + 'static,
{
    if let Some(cached) = slot
        && cached.lang == lang
    {
        return cached.state.clone();
    }

    // On first build the view may already hold a restored query (the filter is
    // live from the persisted session). If the text field started empty the
    // list would be filtered by an invisible query.
    let initial: SharedString = initial.into();
    // Preserve whatever the user typed when rebuilding for a new language.
    let existing_text = slot
        .as_ref()
        .map(|cached| cached.state.read(cx).value().to_string());

    let input = cx.new(|cx| {
        let state = InputState::new(window, cx);
        let text = existing_text.unwrap_or_else(|| initial.to_string());
        let state = if text.is_empty() {
            state
        } else {
            state.default_value(text)
        };
        state.placeholder(placeholder)
    });
    let subscription = cx.subscribe(&input, move |view, input, event, cx| {
        if matches!(event, InputEvent::Change) {
            let value = input.read(cx).value().to_string();
            on_change(view, value, cx);
            cx.notify();
        }
    });
    let state = input.clone();
    *slot = Some(SearchInput {
        state: input,
        _subscription: subscription,
        lang,
    });
    state
}

/// Standard search box: leading magnifier icon and a clear (×) button, at the
/// shared control height so it lines up with adjacent buttons.
pub fn search_field(state: &Entity<InputState>) -> Input {
    super::std_input(Input::new(state)).cleanable(true).prefix(
        Icon::new(IconName::Search)
            .with_size(px(16.))
            .text_color(crate::theme::colors::text_muted()),
    )
}

/// Scrollable virtualized list pane for **fixed-height** rows.
///
/// Parent must be a flex column with `flex_1 min_h_0` (see list views).
pub fn uniform_list_pane<V, F, R>(
    list_id: impl Into<ElementId>,
    item_count: usize,
    scroll_handle: UniformListScrollHandle,
    cx: &mut Context<V>,
    render_rows: F,
) -> Div
where
    V: Render,
    F: Fn(&mut V, Range<usize>, &mut Window, &mut Context<V>) -> Vec<R> + 'static,
    R: IntoElement,
{
    let list = uniform_list(list_id, item_count, cx.processor(render_rows))
        .size_full()
        .track_scroll(&scroll_handle)
        .with_sizing_behavior(ListSizingBehavior::Auto);

    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .vertical_scrollbar(&scroll_handle)
        .child(list)
}

/// Body region below a fixed page header — hosts a virtualized list or empty state.
pub fn list_body(content: impl IntoElement) -> Div {
    div().flex_1().min_h_0().flex().flex_col().child(content)
}

/// Upper bound for the parent-path fragment in a recovery row, in logical px.
///
/// Without a cap the parent is only elided on a narrow window: at the 1024px
/// design width a `C:\Users\…\AppData\Local\Temp\…` parent fits, so the row drew
/// a full absolute path and the file name had to compete with it for attention.
/// The cap forces the middle ellipsis at every window size — which is the whole
/// point of splitting the parent away from the name.
const TRASHED_PARENT_MAX_W: f32 = 260.;

/// One row of the recovery area: original location — parent muted, leaf name
/// emphasised — plus its size and the row's action.
///
/// The leaf name alone is ambiguous: a single cleanup can move
/// `project-a/node_modules` and `project-b/node_modules`, and the dashboard card
/// used to list eight identical `node_modules` rows. Shared by the dashboard and
/// the History page so the same file never reads two different ways.
pub fn trashed_entry_line(
    entry: &clv_core::TrashedEntry,
    action: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .items_center()
        .gap(space::x3())
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .child(
                    middle_ellipsis_path(path_parent(&entry.original), PATH_TAIL_CHARS)
                        .flex_shrink(1.)
                        .min_w_0()
                        .max_w(px(TRASHED_PARENT_MAX_W))
                        .text_color(crate::theme::colors::text_muted()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(crate::theme::font_body())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(crate::theme::colors::text_primary())
                        .child(truncate_middle(&entry.name, 40)),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(crate::theme::font_meta())
                .text_color(crate::theme::colors::text_muted())
                .child(clv_core::format_bytes(entry.size_bytes)),
        )
        .child(action)
}

use crate::app::state::{AppStore, CleanupScope, CleanupViewStats};
use crate::i18n::{self, I18n};
use crate::prelude::*;
use crate::theme::{colors, corner_sm, space};
use crate::ui::SearchInput;
use clv_core::{
    CleanupBucket, FailureReason, InstallerCacheSkipReason, Language, OperationRecord, RunningApp,
    ScanItem, format_bytes, running_apps_in,
};
use clv_platform::{ProcessEnumerator, ProcessSort};
use gpui_kit::component::Icon;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::InputState;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{ScrollStrategy, Stateful, UniformListScrollHandle};
use std::path::Path;

/// Card height for the default (simple) density: two dense lines.
///
/// MangoDisk fits 20+ rows on one screen; the old 112px card only fit 5.
/// The simple row keeps the two-line structure (name/risk/size, then parent
/// path/idle/description) but compresses padding so the card lands at 64px.
const CLEANUP_CARD_H: f32 = 64.;
/// Card height for expert mode: a true single line with no vertical padding.
const CLEANUP_CARD_H_EXPERT: f32 = 44.;
/// Gap between rows - applied as bottom padding of the virtualized slot.
/// Rows are flat (no card border/radius) and separated by a hairline, so the
/// slot carries no extra air of its own.
const CLEANUP_ROW_GAP: f32 = 0.;
/// Virtualized row slot - card body + gap between rows.
///
/// `uniform_list` measures the first row and lays out every other row from
/// that height, so both constants below must stay in sync with the real card
/// content. Changing one without the other clips the last row of the list.
const CLEANUP_ROW_H: f32 = CLEANUP_CARD_H + CLEANUP_ROW_GAP;
const CLEANUP_ROW_H_EXPERT: f32 = CLEANUP_CARD_H_EXPERT + CLEANUP_ROW_GAP;
const CLEANUP_PATH_ROW_H: f32 = 22.;

pub struct CleanupView {
    store: Entity<AppStore>,
    scroll_handle: UniformListScrollHandle,
    search_input: Option<SearchInput>,
}

impl CleanupView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            scroll_handle: UniformListScrollHandle::new(),
            search_input: None,
        }
    }

    fn ensure_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let i18n = self.store.read(cx).i18n();
        let placeholder = i18n.cleanup_search_placeholder();
        let lang = i18n.lang;
        let initial = self.store.read(cx).search_query.clone();
        let store = self.store.clone();
        ui::ensure_search_input(
            &mut self.search_input,
            placeholder,
            initial,
            lang,
            window,
            cx,
            move |view, value, cx| {
                store.update(cx, |s, _| {
                    s.search_query = value;
                });
                view.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
            },
        )
    }

    /// Reset scope, safety toggle and search field as one action. Dropping the
    /// cached `SearchInput` makes `ensure_search_input` rebuild an empty one on
    /// the next frame; its subscription detaches with it (RAII). Without this,
    /// a "reset" would silently leave the old query visible in the text field.
    fn reset_filters(&mut self, store: &Entity<AppStore>, cx: &mut Context<Self>) {
        self.search_input = None;
        store.update(cx, |s, cx| s.reset_cleanup_filters(cx));
        self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        item: &ScanItem,
        expert: bool,
        i18n: &I18n,
        lang: clv_core::Language,
        store: Entity<AppStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // Idle days are the only secondary fact worth listing; the rule
        // description stays in the details panel.
        // Expert rows are a single line: at the 1024 minimum the idle hint is
        // the first thing to yield so the pinned path tail is never clipped.
        let show_idle = !expert || window.viewport_size().width >= px(1150.);
        let id = item.id.clone();
        let selected = store.read(cx).is_item_selected(&id);
        let path_display = item.path.display().to_string();
        let item_path = item.path.clone();
        let item_name = item.name.clone();
        let item_description = i18n::rule_description_label(lang, item.description);
        let item_impact = i18n::rule_impact_label(lang, item.description);
        let parent_path = item
            .path
            .parent()
            .map(abbreviate_home_path)
            .unwrap_or_else(|| path_display.clone());
        let idle = item.last_modified.map(|modified| {
            let days = (chrono::Utc::now() - modified).num_days().max(0);
            i18n.days_inactive(days)
        });
        let cb_id = eid(format!("cb-{id}"));
        let exp_id = eid(format!("exp-{id}"));
        let path_id = eid(format!("path-{id}"));
        let row_id = eid(format!("row-{id}"));

        let row_h = if expert {
            CLEANUP_ROW_H_EXPERT
        } else {
            CLEANUP_ROW_H
        };
        let card_h = if expert {
            CLEANUP_CARD_H_EXPERT
        } else {
            CLEANUP_CARD_H
        };
        let checkbox = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .child(
                Checkbox::new(cb_id)
                    .checked(selected)
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let id = id.clone();
                        let store = store.clone();
                        move |_, checked, _, cx| {
                            let selected = *checked;
                            store.update(cx, |s, _| {
                                s.set_item_selected(&id, selected);
                            });
                            cx.notify();
                        }
                    })),
            );
        let actions = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space::x1())
            .child(
                ui::std_button(Button::new(exp_id).ghost().label(i18n.details())).on_click(
                    cx.listener({
                        let ok_text = i18n.dialog_ok();
                        let detail_i18n = *i18n;
                        let detail_path = item_path.clone();
                        let detail_name = item_name.clone();
                        let detail_description = item_description;
                        let detail_impact = item_impact;
                        let detail_modified = item.last_modified;
                        move |_, _, window, cx| {
                            open_item_detail_dialog(
                                window,
                                cx,
                                &detail_i18n,
                                ok_text,
                                &detail_name,
                                detail_description,
                                detail_impact,
                                &detail_path,
                                detail_modified,
                            );
                        }
                    }),
                ),
            )
            // Visible entry point for Open Location / Copy Path; right-click
            // still works, but nothing advertised it.
            .child(ui::row_actions_menu(
                eid(format!("more-{id}")),
                &item_path,
                i18n,
            ));

        let content = if expert {
            // Expert density: a true single line. The card drops all vertical
            // padding and shares one baseline for name, parent path, risk,
            // idle days and size, so the 44px slot has no clipped text.
            h_flex()
                .size_full()
                .items_center()
                .gap(space::x3())
                .child(checkbox)
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(space::x2())
                        .child(
                            Icon::new(ui::ACTION_OPEN_FOLDER)
                                .with_size(px(16.))
                                .text_color(colors::accent_blue()),
                        )
                        .child(
                            div()
                                // The folder name is the key identifier: never let
                                // the path's shrink factor squeeze it down to "ta...".
                                // It truncates only past a hard cap; the path yields first.
                                .flex_shrink_0()
                                .max_w(px(220.))
                                .min_w_0()
                                .truncate()
                                .text_size(crate::theme::font_body())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::text_primary())
                                .child(item_name.clone()),
                        )
                        .child(div().flex_shrink(1.).min_w_0().max_w(px(300.)).child(
                            clickable_parent_path(path_id, &item_path, parent_path.clone()),
                        ))
                        .when_some(if show_idle { idle.clone() } else { None }, |row, idle| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(crate::theme::font_meta())
                                    .text_color(colors::warn_orange())
                                    .child(idle),
                            )
                        }),
                )
                .child(ui::risk_text(item.risk, lang))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_primary())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(item.size_human()),
                )
                .child(actions)
        } else {
            h_flex()
                .size_full()
                .items_center()
                .gap(space::x3())
                .child(checkbox)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(space::x1())
                        // Line 1: folder name, risk, size. The name is the
                        // part users recognise; the full path moves below.
                        .child(
                            h_flex()
                                .w_full()
                                .min_h(px(CLEANUP_PATH_ROW_H))
                                .items_center()
                                .gap(space::x3())
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(space::x2())
                                        .items_center()
                                        .child(
                                            Icon::new(ui::ACTION_OPEN_FOLDER)
                                                .with_size(px(18.))
                                                .text_color(colors::accent_blue()),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(crate::theme::font_title())
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors::text_primary())
                                                .child(item_name.clone()),
                                        ),
                                )
                                .child(ui::risk_text(item.risk, lang))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(crate::theme::font_body())
                                        .text_color(colors::text_primary())
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(item.size_human()),
                                ),
                        )
                        // Line 2: parent path first (highest priority), then
                        // idle days. The rule description lives in the
                        // details panel: repeating it on every row turned a
                        // scannable list into a wall of prose.
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .gap(space::x3())
                                .items_center()
                                .child(clickable_parent_path(path_id, &item_path, parent_path))
                                .when_some(idle, |row, idle| {
                                    row.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(crate::theme::font_meta())
                                            .text_color(colors::warn_orange())
                                            .child(idle),
                                    )
                                }),
                        ),
                )
                .child(actions)
        };

        div().w_full().h(px(row_h)).child(
            ui::ctx_menu(
                div()
                    .id(row_id)
                    .w_full()
                    .h(px(card_h))
                    .px(space::x3())
                    .when(expert, |card| card.py(space::x1()))
                    .when(!expert, |card| card.py(space::x2()))
                    .flex()
                    .flex_col()
                    .gap(space::x1())
                    .bg(colors::bg_card())
                    .border_b_1()
                    .border_color(colors::border()),
                &item_path,
                i18n,
            )
            .child(content),
        )
    }
}

impl Render for CleanupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let search_input = self.ensure_search_input(window, cx);
        // Focus handles are keyed window state; create them before the
        // long-lived `store_ref` borrow freezes `cx`.
        let filter_focus = CleanupScope::ORDER
            .iter()
            .map(|scope| {
                ui::focus_id(
                    window,
                    cx,
                    SharedString::from(format!("focus-filter-{}", scope.index())),
                )
            })
            .collect::<Vec<_>>();
        let store_ref = self.store.read(cx);
        let i18n = store_ref.i18n();
        let lang = store_ref.language();
        // One pass feeds every number on this page, so counts, list, selection
        // summary and the cleanup CTA can never disagree with each other.
        let CleanupViewStats {
            indices,
            scope_counts: counts,
            selected_count,
            selected_bytes,
            view_count,
            view_bytes,
            hidden_selected_count,
            protected_hidden_count,
            safety_hidden_count,
            safety_hidden_bytes,
            caution_visible_count,
            caution_visible_bytes,
        } = store_ref.cleanup_view_stats();
        let has_active_filters = store_ref.has_active_cleanup_filters();
        let protected_total_count = store_ref.protected_total_count();
        let cleanable_all_count = store_ref.cleanable_selected_summary().0;
        let has_query = !store_ref.search_query.trim().is_empty();
        let active_scope = store_ref.cleanup_scope;
        let safe_only = store_ref.safe_only;
        let has_report = store_ref.last_report.is_some();
        let scanning = store_ref.scanning;
        let cleaning = store_ref.cleaning;
        let expert = store_ref.settings.expert_mode;
        let soft_delete = store_ref.settings.soft_delete;
        // What the scan skipped, as one line: coverage() derives it from the
        // error kinds plus the completion flags, so the footer no longer needs
        // a separate paragraph per flag.
        let coverage = store_ref.last_report.as_ref().map(|r| r.coverage());
        let coverage_line = coverage.and_then(|c| i18n.scan_coverage_line(&c));
        let coverage_warns =
            coverage.is_some_and(|c| c.recorded_errors() > 0 || c.budget_exceeded || c.cancelled);
        // Most recent cleanup record drives the "view failure details" entry.
        let last_failure = store_ref.operation_history.records.last().cloned();
        let has_failure_details = last_failure
            .as_ref()
            .is_some_and(|r| r.failed_count > 0 || r.protected_count > 0);
        let elevated = store_ref.elevated;
        let has_footer = has_failure_details
            || (hidden_selected_count > 0 && cleanable_all_count > 0)
            || coverage_line.is_some();
        // Two ways a user lands here without the rights a cleanup needs: the
        // previous run already failed on a machine-wide item, or the current
        // selection includes one. Both offer the same restart action.
        let elevation_banner_text = if store_ref.last_cleanup_needs_elevation() {
            // Past failures mix elevation denials with unrelated errors, so do
            // not quote the failure count as if all of it were a rights issue.
            Some(i18n.cleanup_elevation_required_hint().to_string())
        } else if store_ref.visible_selection_needs_elevation() {
            Some(i18n.cleanup_elevation_required(selected_count.max(1)))
        } else {
            None
        };
        let scan_meta = store_ref.last_report.as_ref().map(|report| {
            let time = report
                .scanned_at
                .map(|at| {
                    at.with_timezone(&chrono::Local)
                        .format("%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| "—".into());
            (
                time,
                report.roots_scanned.len(),
                i18n.scan_duration_seconds(report.scan_duration_ms as f64 / 1000.0),
                report.errors.len(),
                report.errors.clone(),
            )
        });
        let store = self.store.clone();
        let count = indices.len();
        let scroll_handle = self.scroll_handle.clone();
        let scope_hint = active_scope
            .bucket()
            .map(|bucket| i18n::cleanup_scope_hint(lang, bucket));
        let installer_summary = store_ref
            .last_report
            .as_ref()
            .map(|report| report.installer_cache.clone())
            .unwrap_or_default();
        let installer_skipped = installer_summary.skipped;
        // Both skip reasons share one banner, so name the busier one here to
        // keep the text a single expression.
        let installer_busy = installer_skipped == Some(InstallerCacheSkipReason::InstallerBusy);
        // One admin banner, not two: the installer notice and the past-failure
        // sentence share the same cause (a non-elevated process) and the same
        // action, so they belong on the same line.
        let admin_banner_text: Option<SharedString> = {
            let not_elevated = installer_skipped == Some(InstallerCacheSkipReason::NotElevated);
            match (not_elevated, elevation_banner_text.clone()) {
                (true, Some(_)) => Some(i18n.admin_combined_hint().into()),
                (true, None) => Some(i18n.installer_cache_not_elevated().into()),
                (false, Some(past)) => Some(past.into()),
                (false, None) => None,
            }
        };

        div()
            .size_full()
            .flex()
            .min_h_0()
            .child(
                div()
                    .w(px(216.))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .p(space::x3())
                    .gap(space::x1())
                    .bg(colors::bg_sidebar())
                    .child(
                        h_flex()
                            .w_full()
                            .px(space::x2())
                            .pb(space::x2())
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(crate::theme::font_body())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors::text_muted())
                                    .child(i18n.filter_label()),
                            )
                            .when(has_active_filters, |row| {
                                let store = store.clone();
                                row.child(
                                    div()
                                        .id("filter-reset")
                                        .px(space::x1())
                                        .text_size(crate::theme::font_meta())
                                        .text_color(colors::accent_text())
                                        .cursor_pointer()
                                        .child(i18n.filter_reset())
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.reset_filters(&store, cx);
                                        })),
                                )
                            }),
                    )
                    // Only the bucket list scrolls; the safety card and its
                    // notes stay pinned so they survive the 1024x680 minimum
                    // window instead of dropping below the fold.
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(space::x1())
                            .overflow_y_scrollbar()
                            .child(filter_group_label(i18n.filter_scope_label()))
                            .children(
                                CleanupScope::ORDER
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, scope)| {
                                        // The installer cache only exists on Windows; an
                                        // always-empty filter would just be noise.
                                        cfg!(target_os = "windows")
                                            || **scope != CleanupScope::InstallerCache
                                    })
                                    .map(|(index, &scope)| {
                                        filter_row(
                                            scope,
                                            scope_label(&i18n, lang, scope),
                                            counts[index],
                                            scope == active_scope,
                                            &store,
                                            &scroll_handle,
                                            &filter_focus[index],
                                        )
                                    })
                                    .collect::<Vec<_>>(),
                            ),
                    )
                    .child(filter_group_label(i18n.filter_safety_label()))
                    .child(safety_toggle(
                        &i18n,
                        safe_only,
                        safety_hidden_count,
                        safety_hidden_bytes,
                        caution_visible_count,
                        caution_visible_bytes,
                        &store,
                        &scroll_handle,
                    ))
                    .when(protected_hidden_count > 0, |sidebar| {
                        sidebar.child(protected_note(&i18n, protected_hidden_count))
                    })
                    .when(
                        protected_hidden_count == 0 && protected_total_count > 0,
                        |sidebar| sidebar.child(protected_bulk_note(&i18n, protected_total_count)),
                    ),
            )
            .child(ui::panel_divider().h_full().w(px(1.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .p(space::x4())
                            .gap(space::x3())
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(space::x3())
                                    .items_center()
                                    .justify_between()
                                    .flex_wrap()
                                    .child(
                                        h_flex()
                                            .gap(space::x2())
                                            .items_center()
                                            .min_w_0()
                                            .child(
                                                ui::ghost_pill(
                                                    "select-all",
                                                    i18n.select_all_visible(),
                                                    false,
                                                    cx,
                                                )
                                                .on_click(cx.listener({
                                                    let store = store.clone();
                                                    move |_, _, _, cx| {
                                                        store.update(cx, |s, _| {
                                                            s.select_all_filtered(true);
                                                        });
                                                        cx.notify();
                                                    }
                                                })),
                                            )
                                            .child(
                                                ui::ghost_pill(
                                                    "deselect-all",
                                                    i18n.deselect_all_visible(),
                                                    false,
                                                    cx,
                                                )
                                                .on_click(cx.listener({
                                                    let store = store.clone();
                                                    move |_, _, _, cx| {
                                                        store.update(cx, |s, _| {
                                                            s.select_all_filtered(false);
                                                        });
                                                        cx.notify();
                                                    }
                                                })),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(space::x2())
                                            .flex_shrink_0()
                                            .child(
                                                ui::action_button(
                                                    "rescan",
                                                    if has_report {
                                                        i18n.rescan()
                                                    } else {
                                                        i18n.start_scan()
                                                    },
                                                    Some(ui::ACTION_SCAN),
                                                    false,
                                                    cx,
                                                )
                                                .disabled(scanning || cleaning)
                                                .on_click({
                                                    let store = store.clone();
                                                    move |_, _, cx| {
                                                        store.update(cx, |s, cx| s.start_scan(cx));
                                                    }
                                                }),
                                            )
                                            .child(
                                                ui::action_button(
                                                    "cleanup-run",
                                                    i18n.clean_selected(),
                                                    Some(ui::ACTION_CLEAN),
                                                    true,
                                                    cx,
                                                )
                                                .disabled(
                                                    selected_count == 0 || cleaning || !has_report,
                                                )
                                                .on_click({
                                                    let store = store.clone();
                                                    move |_, window, cx| {
                                                        open_cleanup_confirmation(
                                                            window,
                                                            cx,
                                                            store.clone(),
                                                            selected_count,
                                                            selected_bytes,
                                                            false,
                                                        );
                                                    }
                                                }),
                                            ),
                                    ),
                            )
                            .when(has_report, |header| {
                                header.child(
                                    div()
                                        .id("cleanup-selection-summary")
                                        .text_size(crate::theme::font_body())
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if selected_count > 0 {
                                            colors::text_primary()
                                        } else {
                                            colors::text_muted()
                                        })
                                        .child(i18n.header_selection_summary(
                                            selected_count,
                                            selected_bytes,
                                            soft_delete,
                                        )),
                                )
                            })
                            .child(div().w_full().child(ui::search_field(&search_input)))
                            .child({
                                // The filtered count lives here instead of
                                // the pill row: at 1024 the button group
                                // left it truncated to the count + ellipsis.
                                let mut row =
                                    h_flex().w_full().gap(space::x3()).items_center().child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(crate::theme::font_meta())
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::text_secondary())
                                            .child(if has_report {
                                                i18n.items_filtered_summary(
                                                    view_count,
                                                    &format_bytes(view_bytes),
                                                )
                                            } else {
                                                i18n.not_scanned_yet().to_string()
                                            }),
                                    );
                                if let Some((time, roots, duration, skipped, errors)) = scan_meta {
                                    // Only the two facts a user acts on stay
                                    // visible (when it ran, how many items);
                                    // roots/duration/skipped move into the
                                    // tooltip so the row stays one glance.
                                    let summary =
                                        i18n.scan_summary(&time, roots, &duration, skipped);
                                    row = row.child(
                                        div()
                                            .id("cleanup-scan-meta")
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(crate::theme::font_meta())
                                            .text_color(colors::text_muted())
                                            .tooltip(move |window, cx| {
                                                Tooltip::new(summary.clone()).build(window, cx)
                                            })
                                            .child(i18n.hero_last_scan(&time)),
                                    );
                                    if skipped > 0 {
                                        row = row.child(
                                            div()
                                                .id("cleanup-skipped")
                                                .flex_shrink_0()
                                                .text_size(crate::theme::font_meta())
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::warn_orange())
                                                .cursor_pointer()
                                                .child(i18n.scan_skipped_view())
                                                .on_click(move |_, window, cx| {
                                                    open_scan_skipped_dialog(
                                                        window, cx, &i18n, &errors,
                                                    );
                                                }),
                                        );
                                    }
                                }
                                row
                            })
                            .when(scope_hint.is_some(), |header| {
                                header.child(notice_bar(scope_hint.unwrap_or_default()))
                            })
                            .when_some(admin_banner_text, |header, text| {
                                let store = store.clone();
                                let label = i18n.installer_cache_restart_elevated();
                                header.child(
                                    notice_bar(text).child(
                                        crate::ui::text_action("cleanup-restart-elevated", label)
                                            .flex_shrink_0()
                                            .on_click(move |_, _, cx| {
                                                store.update(cx, |s, cx| {
                                                    s.request_elevation(cx);
                                                });
                                            }),
                                    ),
                                )
                            })
                            .when(
                                matches!(
                                    installer_skipped,
                                    Some(
                                        InstallerCacheSkipReason::CensusIncomplete
                                            | InstallerCacheSkipReason::InstallerBusy
                                    )
                                ),
                                |header| {
                                    header.child(notice_bar(if installer_busy {
                                        i18n.installer_cache_busy()
                                    } else {
                                        i18n.installer_cache_incomplete()
                                    }))
                                },
                            )
                            .when(
                                installer_summary.left_alone_files > 0
                                    && (installer_summary.orphaned_files > 0
                                        || installer_summary.superseded_files > 0),
                                |header| {
                                    header.child(
                                        div()
                                            .w_full()
                                            .px(space::x3())
                                            .py(space::x1())
                                            .text_size(crate::theme::font_meta())
                                            .text_color(colors::text_muted())
                                            .child(i18n.installer_cache_left_alone(
                                                installer_summary.left_alone_files,
                                                &format_bytes(installer_summary.left_alone_bytes),
                                            )),
                                    )
                                },
                            ),
                    )
                    .child(ui::panel_divider())
                    .child(ui::list_body(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .p(space::x4())
                            .when(!has_report && !scanning, |this| {
                                this.child(cleanup_scan_prompt(&store, &i18n, cx))
                            })
                            .when(!has_report && scanning, |this| {
                                let phase = store_ref.scan_phase.clone();
                                let found = store_ref.scan_items_found;
                                let bytes = store_ref.scan_bytes_found;
                                let path = store_ref.scan_current_path.clone();
                                this.flex().items_center().justify_center().child(
                                    ui::empty_state_loading(
                                        i18n.scanning_title(),
                                        i18n.scan_progress_detail(
                                            &phase,
                                            found,
                                            bytes,
                                            path.as_deref(),
                                        ),
                                    ),
                                )
                            })
                            .when(has_report && count == 0, |this| {
                                this.flex().items_center().justify_center().child(
                                    cleanup_empty_state(
                                        &i18n,
                                        has_query,
                                        has_active_filters,
                                        &store,
                                        cx,
                                    ),
                                )
                            })
                            .when(has_report && count > 0, |this| {
                                let indices = indices.clone();
                                let store = store.clone();
                                this.child(ui::uniform_list_pane(
                                    "cleanup-rows",
                                    count,
                                    scroll_handle,
                                    cx,
                                    move |this, visible_range, window, cx| {
                                        visible_range
                                            .filter_map(|ix| {
                                                let item_ix = *indices.get(ix)?;
                                                let item = this
                                                    .store
                                                    .read(cx)
                                                    .last_report
                                                    .as_ref()?
                                                    .items
                                                    .get(item_ix)
                                                    .cloned()?;
                                                Some(this.render_row(
                                                    &item,
                                                    expert,
                                                    &i18n,
                                                    lang,
                                                    store.clone(),
                                                    window,
                                                    cx,
                                                ))
                                            })
                                            .collect()
                                    },
                                ))
                            }),
                    ))
                    .when(has_footer, |panel| {
                        panel.child(ui::panel_divider()).child(
                            h_flex()
                                .flex_shrink_0()
                                .p(space::x4())
                                .gap(space::x3())
                                .items_start()
                                .justify_between()
                                .child(
                                    v_flex()
                                        .gap(space::x1())
                                        .when(has_failure_details, |col| {
                                            let Some(record) = last_failure.clone() else {
                                                return col;
                                            };
                                            let detail_store = store.clone();
                                            let entry_label = if record.failed_count > 0 {
                                                i18n.view_failed_details()
                                            } else {
                                                i18n.view_skipped_details()
                                            };
                                            col.child(
                                                div()
                                                    .id("cleanup-view-failed")
                                                    .text_size(crate::theme::font_meta())
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(colors::accent_text())
                                                    .cursor_pointer()
                                                    .child(entry_label)
                                                    .on_click(move |_, window, cx| {
                                                        open_failed_details_dialog(
                                                            window,
                                                            cx,
                                                            &i18n,
                                                            &record,
                                                            elevated,
                                                            detail_store.clone(),
                                                        );
                                                    }),
                                            )
                                        })
                                        .when(
                                            hidden_selected_count > 0 && cleanable_all_count > 0,
                                            |col| {
                                                col.child(
                                                h_flex()
                                                    .gap(space::x2())
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .text_size(crate::theme::font_meta())
                                                            .text_color(colors::warn_orange())
                                                            .child(i18n.hidden_selection_hint(
                                                                hidden_selected_count,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("cleanup-all-selected")
                                                            .text_size(crate::theme::font_meta())
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(colors::accent_text())
                                                            .cursor_pointer()
                                                            .child(i18n.clean_all_selected())
                                                            .on_click({
                                                                let store = store.clone();
                                                                move |_, window, cx| {
                                                                    let (count, bytes) = store
                                                                        .read(cx)
                                                                        .cleanable_selected_summary(
                                                                        );
                                                                    open_cleanup_confirmation(
                                                                        window,
                                                                        cx,
                                                                        store.clone(),
                                                                        count,
                                                                        bytes,
                                                                        true,
                                                                    );
                                                                }
                                                            }),
                                                    ),
                                            )
                                            },
                                        ),
                                )
                                .when_some(coverage_line.clone(), |col, line| {
                                    col.child(
                                        div()
                                            .text_size(crate::theme::font_meta())
                                            .text_color(if coverage_warns {
                                                colors::warn_orange()
                                            } else {
                                                colors::text_muted()
                                            })
                                            .child(line),
                                    )
                                }),
                        )
                    }),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn open_item_detail_dialog(
    window: &mut Window,
    cx: &mut App,
    i18n: &I18n,
    ok_text: &'static str,
    name: &str,
    description: &str,
    impact: Option<&'static str>,
    path: &Path,
    last_modified: Option<chrono::DateTime<chrono::Utc>>,
) {
    let name: SharedString = name.to_string().into();
    let description: SharedString = description.to_string().into();
    let impact: Option<SharedString> = impact.map(|text| text.to_string().into());
    let path: SharedString = path.display().to_string().into();
    let full_path_label = i18n.detail_full_path();
    let rule_label = i18n.detail_rule_desc();
    let impact_label = i18n.detail_rule_impact();
    let modified_label = i18n.detail_last_modified();
    let modified: SharedString = last_modified
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
        .into();
    window.open_alert_dialog(cx, move |alert, _window, _cx| {
        let mut body = v_flex()
            .gap(space::x3())
            .child(detail_field(rule_label, description.clone()));
        if let Some(impact) = impact.clone() {
            body = body.child(detail_field(impact_label, impact));
        }
        body = body
            .child(detail_field(modified_label, modified.clone()))
            .child(detail_field(full_path_label, path.clone()));
        alert
            .title(name.clone())
            .child(body)
            .button_props(DialogButtonProps::default().ok_text(ok_text))
            .on_ok(|_, _, _| true)
    });
}

fn detail_field(label: &'static str, value: SharedString) -> Div {
    v_flex()
        .gap(space::x1())
        .child(
            div()
                .text_size(crate::theme::font_meta())
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_muted())
                .child(label),
        )
        .child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_secondary())
                .child(value),
        )
}

/// Informational dialog listing the failed / OS-protected items of one cleanup
/// record, grouped by cause so each group carries one actionable hint.
///
/// `pub(crate)`: the History page reuses it for an older record, so a failure
/// list is never a dead end once the Clean page has moved on to a newer run.
pub(crate) fn open_failed_details_dialog(
    window: &mut Window,
    cx: &mut App,
    i18n: &I18n,
    record: &OperationRecord,
    elevated: bool,
    store: Entity<AppStore>,
) {
    let failed_count = record.failed_count;
    let protected_count = record.protected_count;
    // A run that only refused items (nothing was even attempted) has no
    // failure to report; naming its dialog after failures would contradict the
    // row that opened it.
    let title = if failed_count > 0 {
        i18n.cleanup_failed_details_title()
    } else {
        i18n.cleanup_skipped_details_title()
    };
    let ok_text = i18n.dialog_ok();
    let elevation_hint =
        (!elevated && record.elevation_required).then(|| i18n.cleanup_elevation_required_hint());
    let no_failures = i18n.cleanup_no_failures();
    // When the elevation line is shown it already carries the "restart as
    // administrator" advice and the link that performs it, so the permission
    // group must not repeat the same sentence a third time.
    let show_permission_hint = elevation_hint.is_none();
    // Resolved outside the dialog builder: `open_alert_dialog` requires a
    // `'static` closure, so it cannot borrow `i18n`.
    let relaunch_label = i18n.installer_cache_restart_elevated();
    let skipped_heading =
        (protected_count > 0).then(|| i18n.cleanup_protected_section(protected_count));
    // Some removed + some failed = partial success; say so instead of leading
    // with a bare failure count. The title already says "failure details", so
    // the no-success subtitle is count-only rather than a second verdict.
    let failed_heading = if record.success_count > 0 {
        i18n.cleanup_partial_summary(record.success_count, failed_count)
    } else {
        i18n.cleanup_failed_count(failed_count)
    };

    // Most actionable causes first. Records written before `reason_kind`
    // existed deserialize as `Other`, so re-classify those from the raw text
    // instead of dumping everything into one catch-all group.
    let failed_groups = group_failure_rows(
        record.failed.iter().map(|item| {
            let kind = if item.reason_kind == FailureReason::Other {
                FailureReason::classify(&item.path, &item.reason)
            } else {
                item.reason_kind
            };
            (kind, item.path.display().to_string(), item.reason.clone())
        }),
        i18n,
        show_permission_hint,
    );
    // Refusals happen before deletion and are a different thing from OS
    // failures: each one carries its own typed cause, so the dialog can name
    // the real reason (app-owned directory, recovery area, exclusion, ...)
    // instead of blaming macOS sandboxes on every platform.
    let skipped_groups = group_failure_rows(
        record.protected.iter().map(|item| {
            let reason = if matches!(
                item.kind,
                FailureReason::AppOwned
                    | FailureReason::RecoveryArea
                    | FailureReason::UserExcluded
                    | FailureReason::ProtectedLocation
            ) {
                String::new()
            } else {
                item.reason.clone()
            };
            (item.kind, item.path.display().to_string(), reason)
        }),
        i18n,
        // Same switch as the failed groups: when the elevation line and its
        // restart link are already on screen, a permission group must not repeat
        // the same advice a third time.
        show_permission_hint,
    );

    // `open_alert_dialog`'s builder is `Fn` (may run more than once), so the
    // body is rebuilt on each call instead of cloning a `Div` element.
    window.open_alert_dialog(cx, move |alert, _, _| {
        let mut body = v_flex().gap(space::x3());
        if failed_count > 0 {
            body = body.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors::text_primary())
                    .child(failed_heading.clone()),
            );
            for (group_title, hint, items) in &failed_groups {
                body = body.child(
                    v_flex()
                        .gap(space::x1())
                        .child(
                            div()
                                .text_size(crate::theme::font_body())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::warn_orange())
                                .child(group_title.clone()),
                        )
                        .when(!hint.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_size(crate::theme::font_meta())
                                    .text_color(colors::text_muted())
                                    .child(hint.clone()),
                            )
                        })
                        .children(items.iter().map(|(path, reason)| {
                            v_flex()
                                .gap(space::hairline())
                                .w_full()
                                .min_w_0()
                                // One line, tail pinned: the leaf name is what
                                // identifies the item, and wrapped paths break
                                // mid-component in the narrow dialog.
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .text_size(crate::theme::font_body())
                                        .text_color(colors::text_secondary())
                                        .child(ui::middle_ellipsis_path(path.clone(), 26)),
                                )
                                .when(!reason.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .text_size(crate::theme::font_meta())
                                            .text_color(colors::text_muted())
                                            .child(reason.clone()),
                                    )
                                })
                        })),
                );
            }
        }
        if protected_count > 0 {
            body = body.child(
                div()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::warn_orange())
                    .child(skipped_heading.clone().unwrap_or_default()),
            );
            // Old records only store the count; new ones also list the refused
            // paths and their causes.
            for (group_title, hint, items) in &skipped_groups {
                body = body.child(
                    v_flex()
                        .gap(space::x1())
                        .child(
                            div()
                                .text_size(crate::theme::font_body())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::text_secondary())
                                .child(group_title.clone()),
                        )
                        .when(!hint.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_size(crate::theme::font_meta())
                                    .text_color(colors::text_muted())
                                    .child(hint.clone()),
                            )
                        })
                        .children(items.iter().map(|(path, reason)| {
                            v_flex()
                                .gap(space::hairline())
                                .w_full()
                                .min_w_0()
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .text_size(crate::theme::font_body())
                                        .text_color(colors::text_secondary())
                                        .child(ui::middle_ellipsis_path(path.clone(), 26)),
                                )
                                .when(!reason.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .text_size(crate::theme::font_meta())
                                            .text_color(colors::text_muted())
                                            .child(reason.clone()),
                                    )
                                })
                        })),
                );
            }
        }
        if let Some(hint) = &elevation_hint {
            // Coloured like a link is not enough: this line tells the user to
            // restart elevated, so it *is* the action. Before, it was plain
            // text in `accent_text` — it looked clickable and did nothing.
            //
            // The link sits on its own line: CJK glyphs measure narrower than
            // they paint in this font stack, so an inline link ends up clipped
            // at the dialog edge instead of wrapping. `items_start` keeps the
            // link's hit area on the text rather than the full dialog width.
            let store = store.clone();
            body = body.child(
                v_flex()
                    .items_start()
                    .gap(space::x1())
                    .child(
                        div()
                            .text_size(crate::theme::font_body())
                            .text_color(colors::text_secondary())
                            .child(*hint),
                    )
                    .child(
                        ui::inline_link("failed-details-elevate", relaunch_label).on_click(
                            move |_, _, cx| {
                                store.update(cx, |store, cx| store.request_elevation(cx));
                            },
                        ),
                    ),
            );
        }
        if failed_count == 0 && protected_count == 0 {
            body = body.child(
                div()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::text_secondary())
                    .child(no_failures),
            );
        }
        alert
            .title(title)
            .child(body)
            .button_props(DialogButtonProps::default().ok_text(ok_text))
            .on_ok(|_, _, _| true)
    });
}

/// Order failure groups by how actionable the cause is, not alphabetically.
fn failure_kind_rank(kind: FailureReason) -> usize {
    match kind {
        FailureReason::PermissionDenied => 0,
        FailureReason::Busy => 1,
        FailureReason::Changed => 2,
        FailureReason::NotFound => 3,
        FailureReason::AppOwned => 4,
        FailureReason::RecoveryArea => 5,
        FailureReason::UserExcluded => 6,
        FailureReason::ProtectedLocation => 7,
        FailureReason::Protected => 8,
        FailureReason::Other => 9,
    }
}

/// Fold path/reason rows into one group per cause, each with the cause's
/// translated title and hint.
///
/// `show_permission_hint` is false when the dialog already shows the single
/// elevation hint + action: the permission group then keeps its title and
/// paths but drops a duplicate "restart as administrator" sentence.
fn group_failure_rows<I>(
    rows: I,
    i18n: &I18n,
    show_permission_hint: bool,
) -> Vec<(String, String, Vec<(String, String)>)>
where
    I: IntoIterator<Item = (FailureReason, String, String)>,
{
    let mut groups: Vec<(FailureReason, Vec<(String, String)>)> = Vec::new();
    for (kind, path, reason) in rows {
        match groups.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, items)) => items.push((path, reason)),
            None => groups.push((kind, vec![(path, reason)])),
        }
    }
    groups.sort_by_key(|(kind, _)| failure_kind_rank(*kind));
    groups
        .into_iter()
        .map(|(kind, items)| {
            let hint = if kind == FailureReason::PermissionDenied && !show_permission_hint {
                String::new()
            } else {
                i18n.cleanup_failure_hint(kind).to_string()
            };
            (
                i18n.cleanup_failure_group_title(kind, items.len()),
                hint,
                items,
            )
        })
        .collect()
}

/// Group skipped scan paths by cause so a large permission wall does not read
/// as random noise. Only the first 50 paths are listed; the total stays visible.
fn open_scan_skipped_dialog(
    window: &mut Window,
    cx: &mut App,
    i18n: &I18n,
    errors: &[clv_core::ScanError],
) {
    const MAX_LISTED: usize = 50;

    let title = i18n.scan_skipped_title();
    let ok_text = i18n.dialog_ok();
    let total = errors.len();
    let empty_label = i18n.scan_skipped_empty();
    let more_label = (total > MAX_LISTED).then(|| i18n.scan_skipped_more(MAX_LISTED, total));

    let labels = [
        i18n.scan_skipped_permission(),
        i18n.scan_skipped_io(),
        i18n.scan_skipped_other(),
    ];
    let mut groups: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for error in errors.iter().take(MAX_LISTED) {
        let slot = if error.raw_os_error == Some(5) || error.raw_os_error == Some(13) {
            0
        } else if error.kind.contains("read")
            || error.kind.contains("io")
            || error.kind.contains("metadata")
        {
            1
        } else {
            2
        };
        groups[slot].push(error.path.display().to_string());
    }

    window.open_alert_dialog(cx, move |alert, _, _| {
        let mut body = v_flex().gap(space::x3());
        if total == 0 {
            body = body.child(
                div()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::text_secondary())
                    .child(empty_label),
            );
        }
        for (index, entries) in groups.iter().enumerate() {
            if entries.is_empty() {
                continue;
            }
            body = body.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors::text_primary())
                    .child(format!("{} ({})", labels[index], entries.len())),
            );
            for path in entries {
                body = body.child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_secondary())
                        .child(path.clone()),
                );
            }
        }
        if let Some(more) = &more_label {
            body = body.child(
                div()
                    .text_size(crate::theme::font_meta())
                    .text_color(colors::text_muted())
                    .child(more.clone()),
            );
        }
        alert
            .title(title)
            .child(body)
            .button_props(DialogButtonProps::default().ok_text(ok_text))
            .on_ok(|_, _, _| true)
    });
}

fn cleanup_scan_prompt(store: &Entity<AppStore>, i18n: &I18n, cx: &App) -> Div {
    let store = store.clone();
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(space::x5())
        .py(space::x8())
        .child(
            div()
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui_kit::component::Icon::new(ui::EMPTY_SCAN)
                        .with_size(px(40.))
                        .text_color(colors::text_muted()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(space::x2())
                .child(ui::section_title(i18n.no_scan_results_title()))
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_secondary())
                        .child(i18n.no_scan_results_hint()),
                ),
        )
        .child(
            ui::action_button(
                "cleanup-first-scan",
                i18n.scan_now_short(),
                Some(ui::ACTION_SCAN),
                true,
                cx,
            )
            .on_click(move |_, _, cx| {
                store.update(cx, |s, cx| s.start_scan(cx));
            }),
        )
}

/// Compact clickable parent-path label for the row's second line. The full
/// path is still what gets opened / copied; only the label is abbreviated.
fn clickable_parent_path(
    id: impl Into<SharedString>,
    path: &Path,
    label: impl Into<SharedString>,
) -> impl IntoElement {
    let open_path = ui::folder_open_target(path);
    let label: SharedString = label.into();
    let id: SharedString = id.into();

    h_flex()
        .id(id)
        .flex_1()
        .min_w_0()
        .gap(space::x1())
        .items_center()
        .cursor_pointer()
        .on_click(move |_, _, _| {
            open::that(&open_path).ok();
        })
        .hover(|s| s.bg(colors::accent_blue_bg_hover().opacity(0.45)))
        .active(|s| s.bg(colors::accent_blue_bg_pressed().opacity(0.65)))
        .rounded(corner_sm())
        .child(
            Icon::new(ui::ACTION_OPEN_FOLDER)
                .with_size(px(14.))
                .text_color(colors::text_muted()),
        )
        .child(
            ui::middle_ellipsis_path(label, ui::PATH_TAIL_CHARS)
                .flex_1()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_secondary()),
        )
}

/// Replace the user's home prefix with `~` so the informative tail of a path
/// survives truncation. Scanned paths are almost always under the home dir.
fn abbreviate_home_path(path: &Path) -> String {
    let full = path.display().to_string();
    let Some(home) = clv_core::paths::user_home_dir() else {
        return full;
    };
    let home = home.display().to_string();
    if full == home {
        return "~".into();
    }
    let with_sep = format!("{home}{}", std::path::MAIN_SEPARATOR);
    full.strip_prefix(&with_sep)
        .map(|rest| format!("~{}{rest}", std::path::MAIN_SEPARATOR))
        .unwrap_or(full)
}

// -- Clean-page filter sidebar ----------------------------------------------

fn scope_label(i18n: &I18n, lang: Language, scope: CleanupScope) -> SharedString {
    let bucket = match scope {
        CleanupScope::All => return i18n.filter_all().into(),
        CleanupScope::ProjectBuildCache => CleanupBucket::ProjectBuildCache,
        CleanupScope::SharedToolCache => CleanupBucket::SharedToolCache,
        CleanupScope::DevEnvironment => CleanupBucket::DevEnvironment,
        CleanupScope::AiGenerated => CleanupBucket::AiGenerated,
        CleanupScope::SystemCache => CleanupBucket::SystemCache,
        CleanupScope::OrphanResidue => CleanupBucket::OrphanResidue,
        CleanupScope::InstallerCache => CleanupBucket::InstallerCache,
    };
    i18n::cleanup_bucket_label(lang, bucket).into()
}

fn filter_group_label(text: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .px(space::x2())
        .pt(space::x3())
        .pb(space::x1())
        .text_size(crate::theme::font_meta())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::text_muted())
        .child(text.into())
}

/// One-line notice: a small accent bar on the left plus tinted background.
/// Banners used to be full blocks with a large button, which competed with the
/// page's primary action; a trailing text action is enough.
fn notice_bar(text: impl Into<SharedString>) -> Div {
    h_flex()
        .w_full()
        .gap(space::x3())
        .items_center()
        .pl(space::x3())
        .pr(space::x2())
        .py(space::x2())
        .rounded(corner_sm())
        .bg(colors::accent_blue_bg())
        .child(
            div()
                .w(px(3.))
                .h(px(18.))
                .flex_shrink_0()
                .rounded(crate::theme::corner_pill())
                .bg(colors::accent_blue()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(crate::theme::font_meta())
                .text_color(colors::text_secondary())
                .child(text.into()),
        )
}

/// A single scope row. Counts sit on the right so labels stay scannable, and
/// the active row gets a tinted surface rather than a different button shape,
/// so the sidebar reads as one list, not eight competing pills.
fn filter_row(
    scope: CleanupScope,
    label: impl Into<SharedString>,
    count: usize,
    active: bool,
    store: &Entity<AppStore>,
    scroll_handle: &UniformListScrollHandle,
    focus: &gpui_kit::FocusHandle,
) -> Stateful<Div> {
    let id = eid(format!("filter-scope-{}", scope.index()));
    let label: SharedString = label.into();
    let store = store.clone();
    let handle = scroll_handle.clone();

    let label_color = if count == 0 {
        colors::text_muted()
    } else if active {
        colors::accent_blue()
    } else {
        colors::text_primary()
    };
    let count_color = if active {
        colors::accent_blue()
    } else {
        colors::text_muted()
    };

    let row = h_flex()
        .id(id)
        .w_full()
        .h(px(34.))
        .px(space::x3())
        .gap(space::x2())
        .items_center()
        .justify_between()
        .rounded(corner_sm())
        .cursor_pointer()
        .track_focus(focus)
        .focus(ui::focus_ring)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(crate::theme::font_body())
                .text_color(label_color)
                .when(active, |el| el.font_weight(FontWeight::SEMIBOLD))
                .child(label),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(crate::theme::font_body())
                .font_weight(FontWeight::MEDIUM)
                .text_color(count_color)
                .child(count.to_string()),
        )
        .hover(|s| s.bg(colors::accent_blue_bg_hover().opacity(0.55)))
        .active(|s| s.bg(colors::accent_blue_bg_pressed().opacity(0.75)))
        .on_click(move |_, _, cx| {
            store.update(cx, |s, cx| {
                s.cleanup_scope = scope;
                cx.notify();
            });
            handle.scroll_to_item(0, ScrollStrategy::Top);
        });

    if active {
        row.bg(colors::accent_blue_bg())
    } else {
        row
    }
}

/// Safety is a toggle, not a peer of the source scopes: it composes with
/// whichever scope is selected instead of replacing it.
#[allow(clippy::too_many_arguments)]
fn safety_toggle(
    i18n: &I18n,
    safe_only: bool,
    hidden_count: usize,
    hidden_bytes: u64,
    caution_count: usize,
    caution_bytes: u64,
    store: &Entity<AppStore>,
    scroll_handle: &UniformListScrollHandle,
) -> Div {
    let store = store.clone();
    let handle = scroll_handle.clone();

    // The sidebar carries exactly one muted line under this toggle (the
    // protected-items note, rendered by the caller). Everything else lives in
    // the switch tooltip: the hidden Caution pool and the "safe only" meaning.
    let mut tips: Vec<String> = vec![i18n.filter_safe_only_hint().to_string()];
    if safe_only && hidden_count > 0 {
        tips.push(i18n.safety_hidden_banner(hidden_count, &format_bytes(hidden_bytes)));
    } else if !safe_only && caution_count > 0 {
        tips.push(i18n.safety_included_banner(caution_count, &format_bytes(caution_bytes)));
    }
    if hidden_count > 0 {
        tips.push(i18n.filter_protected_hint().to_string());
    }
    let switch_tip: SharedString = tips.join(" · ").into();

    ui::soft_card().p(space::x3()).child(
        h_flex()
            .w_full()
            .gap(space::x2())
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::text_primary())
                    .child(i18n.filter_safe_only()),
            )
            .child(
                Switch::new("cleanup-safe-only")
                    .checked(safe_only)
                    .tooltip(switch_tip)
                    .cursor_pointer()
                    .on_click(move |checked, _, cx| {
                        let value = *checked;
                        store.update(cx, |s, cx| {
                            s.safe_only = value;
                            cx.notify();
                        });
                        handle.scroll_to_item(0, ScrollStrategy::Top);
                    }),
            ),
    )
}

/// Protected items are hidden outside expert mode by the scan predicate. Say
/// so instead of letting "All" quietly mean "all except a few". One muted line:
/// the way to reveal them lives in the tooltip.
fn protected_note(i18n: &I18n, count: usize) -> Div {
    let hint: SharedString = i18n.filter_protected_hint().into();
    v_flex()
        .px(space::x2())
        .pt(space::x3())
        .pb(space::x1())
        .child(
            div()
                .id("cleanup-protected-note")
                .text_size(crate::theme::font_meta())
                .text_color(colors::text_muted())
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .child(i18n.filter_protected_hidden(count)),
        )
}

/// Expert mode shows Protected rows, so "All" (16) vs "select all" (15) needs
/// an explanation right where the counts are.
fn protected_bulk_note(i18n: &I18n, count: usize) -> Div {
    v_flex()
        .px(space::x2())
        .pt(space::x3())
        .pb(space::x1())
        .child(
            div()
                .text_size(crate::theme::font_meta())
                .text_color(colors::text_muted())
                .child(i18n.protected_bulk_hint(count)),
        )
}

fn cleanup_empty_state(
    i18n: &I18n,
    has_query: bool,
    has_filters: bool,
    store: &Entity<AppStore>,
    cx: &Context<CleanupView>,
) -> Div {
    let (title, hint) = if has_query {
        (i18n.empty_search_title(), i18n.empty_search_hint())
    } else {
        (i18n.empty_filter_title(), i18n.empty_filter_hint())
    };
    v_flex()
        .items_center()
        .gap(space::x4())
        .child(ui::empty_state_hint(ui::EMPTY_SCAN, title, hint))
        .when(has_filters, |col| {
            let store = store.clone();
            col.child(
                div()
                    .id("cleanup-reset-empty")
                    .px(space::x4())
                    .py(space::x2())
                    .rounded(corner_sm())
                    .border_1()
                    .border_color(colors::border())
                    .bg(colors::bg_card())
                    .text_size(crate::theme::font_body())
                    .text_color(colors::accent_text())
                    .cursor_pointer()
                    .child(i18n.filter_reset_filters())
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.reset_filters(&store, cx);
                    })),
            )
        })
}

/// Shared confirmation for both cleanup entry points. `all` selects the
/// explicit "clean everything checked" action; the primary CTA always passes
/// `false` so it only ever removes rows visible in the current view.
///
/// The running-app hint needs a process snapshot, so the dialog opens one hop
/// later than the click: `open_alert_dialog`'s builder runs once per open and
/// the body cannot be updated afterwards, so the snapshot has to be in hand
/// before the body is built. Enumeration stays off the UI thread.
fn open_cleanup_confirmation(
    window: &mut Window,
    cx: &mut App,
    store: Entity<AppStore>,
    count: usize,
    bytes: u64,
    all: bool,
) {
    let window_handle = window.window_handle();
    let store_for_dialog = store.clone();
    store.update(cx, |_, cx| {
        cx.spawn(async move |_, cx| {
            let names = cx
                .background_spawn(async {
                    // One snapshot, taken now. `ProcessEnumerator::new()` is two
                    // full refreshes; the list call is the cheapest way to get
                    // names out of the public API.
                    ProcessEnumerator::new()
                        .list(ProcessSort::Name)
                        .into_iter()
                        .map(|process| process.name)
                        .collect::<Vec<String>>()
                })
                .await;
            let running = running_apps_in(&names);
            let _ = window_handle.update(cx, move |_, window, cx| {
                open_cleanup_dialog(window, cx, store_for_dialog, count, bytes, all, running);
            });
        })
        .detach();
    });
}

fn open_cleanup_dialog(
    window: &mut Window,
    cx: &mut App,
    store: Entity<AppStore>,
    count: usize,
    bytes: u64,
    all: bool,
    running: Vec<RunningApp>,
) {
    const MAX_IMPACT_NOTES: usize = 4;

    let i18n = store.read(cx).i18n();
    let lang = store.read(cx).language();
    let settings = store.read(cx).settings.clone();
    let soft_delete = settings.soft_delete;
    let days = settings.soft_delete_days;
    let ok_text = if soft_delete {
        i18n.cleanup_ok_soft()
    } else {
        i18n.cleanup_ok_permanent()
    };
    let ok_variant = if !soft_delete {
        ButtonVariant::Danger
    } else {
        ButtonVariant::Primary
    };
    let body_text = if all {
        i18n.confirm_cleanup_all_body(count, bytes, soft_delete, days)
    } else {
        i18n.confirm_cleanup_body(count, bytes, soft_delete, days)
    };
    let mut impacts: Vec<&'static str> = Vec::new();
    for description in store.read(cx).cleanup_impact_descriptions(all) {
        if let Some(text) = i18n::rule_impact_label(lang, description) {
            if !impacts.contains(&text) {
                impacts.push(text);
            }
        }
    }
    let shown_impacts: Vec<&'static str> = impacts.iter().copied().take(MAX_IMPACT_NOTES).collect();
    let more_impacts = impacts.len().saturating_sub(MAX_IMPACT_NOTES);
    let more_label = (more_impacts > 0).then(|| i18n.more_impact_notes(more_impacts));
    let impact_label = i18n.detail_rule_impact();
    // One line, only when a known app was actually found: naming it is the
    // actionable part, and "nothing detected" would be noise. Without Restart
    // Manager / lsof we cannot say which file is held, so the sentence stays at
    // "files it holds" and never doubles as a failure reason.
    let running_hint = running
        .first()
        .map(|app| i18n.cleanup_running_apps_hint(app.display_name(), running.len()));
    window.open_alert_dialog(cx, move |alert, _, _| {
        // The dialog builder is an `Fn` (it may run on every open), so the
        // entity has to be cloned inside it before moving into `on_ok`.
        let confirm_store = store.clone();
        let mut body = v_flex()
            .gap(space::x3())
            .child(div().child(body_text.clone()));
        if let Some(hint) = &running_hint {
            body = body.child(
                div()
                    .text_size(crate::theme::font_meta())
                    .text_color(colors::text_muted())
                    .child(hint.clone()),
            );
        }
        if !shown_impacts.is_empty() {
            let mut notes = v_flex().gap(space::x1()).child(
                div()
                    .text_size(crate::theme::font_meta())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::text_muted())
                    .child(impact_label),
            );
            for note in &shown_impacts {
                notes = notes.child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_secondary())
                        .child(*note),
                );
            }
            if let Some(more) = &more_label {
                notes = notes.child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_muted())
                        .child(more.clone()),
                );
            }
            body = body.child(notes);
        }
        alert
            .title(i18n.confirm_cleanup_title())
            .child(body)
            // `button_props` must precede `on_ok` (gpui-kit resets callbacks).
            .button_props(
                DialogButtonProps::default()
                    .ok_text(ok_text)
                    .ok_variant(ok_variant)
                    .cancel_text(i18n.dialog_cancel())
                    .show_cancel(true),
            )
            .on_ok(move |_, _, cx| {
                confirm_store.update(cx, |s, cx| {
                    if all {
                        s.run_cleanup_all(cx);
                    } else {
                        s.run_cleanup(cx);
                    }
                });
                true
            })
    });
}

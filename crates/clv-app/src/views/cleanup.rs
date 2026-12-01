use crate::app::state::{AppStore, CleanupScope, CleanupViewStats};
use crate::i18n::{self, I18n};
use crate::prelude::*;
use crate::theme::{colors, corner_md, corner_sm};
use crate::ui::SearchInput;
use clv_core::{
    CleanupBucket, CleanupHistoryRecord, InstallerCacheSkipReason, Language, ScanItem, format_bytes,
};
use gpui_kit::component::Icon;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::InputState;
use gpui_kit::{ScrollStrategy, Stateful, UniformListScrollHandle};
use std::path::Path;

/// Virtualized row slot — card body + gap between rows.
///
/// `uniform_list` needs a fixed row height, so the numbers have to fit the
/// tallest real content: `p_4` (32) + path/size line (36) + `gap_1` (4) +
/// risk/meta line (~26) = ~98. The old 96 card clipped the meta line by a
/// couple of pixels once the compact risk badge landed.
const CLEANUP_ROW_H: f32 = 124.;
const CLEANUP_CARD_H: f32 = 112.;
const CLEANUP_PATH_ROW_H: f32 = 26.;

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
        _expert: bool,
        i18n: &I18n,
        lang: clv_core::Language,
        store: Entity<AppStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // Line 2 priority is parent path > idle days > rule description, so
        // the description is the first thing to disappear on narrow windows
        // instead of squeezing the path to "E:\Proj…".
        let show_description = window.viewport_size().width >= px(1150.);
        let id = item.id.clone();
        let selected = store.read(cx).is_item_selected(&id);
        let path_display = item.path.display().to_string();
        let item_path = item.path.clone();
        let item_name = item.name.clone();
        let item_description = i18n::rule_description_label(lang, item.description);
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

        div().w_full().h(px(CLEANUP_ROW_H)).pb_3().child(
            ui::ctx_menu(
                ui::card()
                    .id(row_id)
                    .w_full()
                    .h(px(CLEANUP_CARD_H))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_1(),
                &item_path,
                i18n,
            )
            .child(
                h_flex()
                    .size_full()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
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
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            // Line 1: folder name, risk, size. The name is the
                            // part users recognise; the full path moves below.
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_h(px(CLEANUP_PATH_ROW_H))
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_2()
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
                                                    .text_base()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(colors::text_primary())
                                                    .child(item_name.clone()),
                                            ),
                                    )
                                    .child(ui::risk_badge(item.risk, lang))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_base()
                                            .text_color(colors::accent_blue())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(item.size_human()),
                                    ),
                            )
                            // Line 2: parent path first (highest priority),
                            // then idle days, then the rule description, which
                            // yields width first when the row gets narrow.
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap_3()
                                    .items_center()
                                    .child(clickable_parent_path(path_id, &item_path, parent_path))
                                    .when_some(idle, |row, idle| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_sm()
                                                .text_color(colors::warn_orange())
                                                .child(idle),
                                        )
                                    })
                                    .when(show_description, |row| {
                                        row.child(
                                            div()
                                                .max_w(px(240.))
                                                .min_w_0()
                                                .truncate()
                                                .text_sm()
                                                .text_color(colors::text_muted())
                                                .child(item_description),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                ui::std_button(Button::new(exp_id).ghost().label(i18n.details()))
                                    .on_click(cx.listener({
                                        let ok_text = i18n.dialog_ok();
                                        let detail_i18n = *i18n;
                                        let detail_path = item_path.clone();
                                        let detail_name = item_name.clone();
                                        let detail_description = item_description;
                                        let detail_modified = item.last_modified;
                                        move |_, _, window, cx| {
                                            open_item_detail_dialog(
                                                window,
                                                cx,
                                                &detail_i18n,
                                                ok_text,
                                                &detail_name,
                                                detail_description,
                                                &detail_path,
                                                detail_modified,
                                            );
                                        }
                                    })),
                            )
                            // Visible entry point for Open Location / Copy Path;
                            // right-click still works, but nothing advertised it.
                            .child(ui::row_actions_menu(
                                eid(format!("more-{id}")),
                                &item_path,
                                i18n,
                            )),
                    ),
            ),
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
        let dry_run = store_ref.settings.dry_run;
        let soft_delete = store_ref.settings.soft_delete;
        let sizes_truncated = store_ref
            .last_report
            .as_ref()
            .is_some_and(|r| r.sizes_truncated);
        // A budget-limited report is deliberately incomplete; surface it next
        // to the truncated-size hint instead of only in the transient status.
        let budget_exceeded = store_ref
            .last_report
            .as_ref()
            .is_some_and(|r| r.budget_exceeded);
        // Most recent cleanup record drives the "view failure details" entry.
        let last_failure = store_ref.cleanup_history.records.last().cloned();
        let has_failure_details = last_failure
            .as_ref()
            .is_some_and(|r| r.failed_count > 0 || r.protected_count > 0);
        let elevated = store_ref.elevated;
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
                    .p_3()
                    .gap_1()
                    .bg(colors::bg_sidebar())
                    .child(
                        h_flex()
                            .w_full()
                            .px_2()
                            .pb_2()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors::text_muted())
                                    .child(i18n.filter_label()),
                            )
                            .when(has_active_filters, |row| {
                                let store = store.clone();
                                row.child(
                                    div()
                                        .id("filter-reset")
                                        .px_1()
                                        .text_xs()
                                        .text_color(colors::accent_blue())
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
                            .gap_1()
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
                            .p_4()
                            .gap_3()
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_3()
                                    .items_center()
                                    .justify_between()
                                    .flex_wrap()
                                    .child(
                                        h_flex()
                                            .gap_2()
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
                                            .gap_2()
                                            .flex_shrink_0()
                                            .child(
                                                ui::ghost_pill(
                                                    "cleanup-dry-run-toggle",
                                                    i18n.dry_run_toggle(dry_run),
                                                    dry_run,
                                                    cx,
                                                )
                                                .on_click({
                                                    let store = store.clone();
                                                    move |_, _, cx| {
                                                        let next = !dry_run;
                                                        store.update(cx, |s, cx| {
                                                            s.update_settings(
                                                                |settings| settings.dry_run = next,
                                                                cx,
                                                            );
                                                        });
                                                    }
                                                }),
                                            )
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
                                                    if dry_run {
                                                        i18n.preview_selected()
                                                    } else {
                                                        i18n.clean_selected()
                                                    },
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
                            .when(dry_run, |header| {
                                header.child(
                                    h_flex()
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .gap_3()
                                        .items_center()
                                        .rounded(corner_sm())
                                        .bg(colors::accent_blue_bg())
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .text_color(colors::text_secondary())
                                                .child(i18n.dry_run_banner()),
                                        )
                                        .child(
                                            ui::std_button(
                                                Button::new("cleanup-disable-dry-run")
                                                    .label(i18n.disable_dry_run_and_clean()),
                                            )
                                            .flex_shrink_0()
                                            .disabled(
                                                selected_count == 0 || cleaning || !has_report,
                                            )
                                            .on_click(
                                                {
                                                    let store = store.clone();
                                                    move |_, window, cx| {
                                                        // Leave preview mode before opening
                                                        // the dialog so it describes a real
                                                        // cleanup, not another dry run.
                                                        store.update(cx, |s, cx| {
                                                            s.update_settings(
                                                                |settings| settings.dry_run = false,
                                                                cx,
                                                            );
                                                        });
                                                        open_cleanup_confirmation(
                                                            window,
                                                            cx,
                                                            store.clone(),
                                                            selected_count,
                                                            selected_bytes,
                                                            false,
                                                        );
                                                    }
                                                },
                                            ),
                                        ),
                                )
                            })
                            .child(div().w_full().child(ui::search_field(&search_input)))
                            .child({
                                // The filtered count lives here instead of
                                // the pill row: at 1024 the button group
                                // left it truncated to "当前筛选 16…".
                                let mut row = h_flex().w_full().gap_3().items_center().child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::text_secondary())
                                        .child(if has_report {
                                            i18n.items_filtered_summary(count)
                                        } else {
                                            i18n.not_scanned_yet().to_string()
                                        }),
                                );
                                if let Some((time, roots, duration, skipped, errors)) = scan_meta {
                                    let summary =
                                        i18n.scan_summary(&time, roots, &duration, skipped);
                                    row = row.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .text_color(colors::text_muted())
                                            .child(summary),
                                    );
                                    if skipped > 0 {
                                        row = row.child(
                                            div()
                                                .id("cleanup-skipped")
                                                .flex_shrink_0()
                                                .text_xs()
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
                                header.child(
                                    h_flex()
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .items_center()
                                        .rounded(corner_sm())
                                        .bg(colors::accent_blue_bg())
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(colors::text_secondary())
                                                .child(scope_hint.unwrap_or_default()),
                                        ),
                                )
                            })
                            .when(
                                installer_skipped == Some(InstallerCacheSkipReason::NotElevated),
                                |header| {
                                    header.child(
                                        h_flex()
                                            .w_full()
                                            .px_3()
                                            .py_2()
                                            .gap_3()
                                            .items_center()
                                            .rounded(corner_sm())
                                            .bg(colors::accent_blue_bg())
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_xs()
                                                    .text_color(colors::text_secondary())
                                                    .child(i18n.installer_cache_not_elevated()),
                                            )
                                            .child(
                                                ui::std_button(
                                                    Button::new("installer-restart-elevated")
                                                        .label(
                                                            i18n.installer_cache_restart_elevated(),
                                                        ),
                                                )
                                                .flex_shrink_0()
                                                .on_click({
                                                    let store = store.clone();
                                                    move |_, _, cx| {
                                                        store.update(cx, |s, cx| {
                                                            s.request_elevation(cx);
                                                        });
                                                    }
                                                }),
                                            ),
                                    )
                                },
                            )
                            .when_some(elevation_banner_text, |header, text| {
                                let store = store.clone();
                                header.child(
                                    h_flex()
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .gap_3()
                                        .items_center()
                                        .rounded(corner_sm())
                                        .bg(colors::accent_blue_bg())
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .text_color(colors::text_secondary())
                                                .child(text),
                                        )
                                        .child(
                                            ui::std_button(
                                                Button::new("cleanup-restart-elevated")
                                                    .label(i18n.installer_cache_restart_elevated()),
                                            )
                                            .flex_shrink_0()
                                            .on_click(
                                                move |_, _, cx| {
                                                    store.update(cx, |s, cx| {
                                                        s.request_elevation(cx);
                                                    });
                                                },
                                            ),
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
                                    header.child(
                                        h_flex()
                                            .w_full()
                                            .px_3()
                                            .py_2()
                                            .items_center()
                                            .rounded(corner_sm())
                                            .bg(colors::accent_blue_bg())
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(colors::warn_orange())
                                                    .child(if installer_busy {
                                                        i18n.installer_cache_busy()
                                                    } else {
                                                        i18n.installer_cache_incomplete()
                                                    }),
                                            ),
                                    )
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
                                            .px_3()
                                            .py_1()
                                            .text_xs()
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
                            .p_4()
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
                    .child(ui::panel_divider())
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .p_4()
                            .gap_3()
                            .items_start()
                            .justify_between()
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(
                                        div().text_sm().text_color(colors::text_secondary()).child(
                                            i18n.selected_summary(
                                                selected_count,
                                                selected_bytes,
                                                dry_run,
                                                soft_delete,
                                            ),
                                        ),
                                    )
                                    .when(has_failure_details, |col| {
                                        let Some(record) = last_failure.clone() else {
                                            return col;
                                        };
                                        col.child(
                                            div()
                                                .id("cleanup-view-failed")
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::accent_blue())
                                                .cursor_pointer()
                                                .child(i18n.view_failed_details())
                                                .on_click(move |_, window, cx| {
                                                    open_failed_details_dialog(
                                                        window, cx, &i18n, &record, elevated,
                                                    );
                                                }),
                                        )
                                    })
                                    .when(
                                        hidden_selected_count > 0 && cleanable_all_count > 0,
                                        |col| {
                                            col.child(
                                                h_flex()
                                                    .gap_2()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(colors::warn_orange())
                                                            .child(i18n.hidden_selection_hint(
                                                                hidden_selected_count,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("cleanup-all-selected")
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(colors::accent_blue())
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
                            .when(budget_exceeded, |col| {
                                col.child(
                                    div()
                                        .text_sm()
                                        .text_color(colors::warn_orange())
                                        .child(i18n.scan_budget_exceeded()),
                                )
                            })
                            .when(sizes_truncated, |row| {
                                row.child(
                                    div()
                                        .text_sm()
                                        .text_color(colors::warn_orange())
                                        .child(i18n.sizes_truncated_hint()),
                                )
                            }),
                    ),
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
    path: &Path,
    last_modified: Option<chrono::DateTime<chrono::Utc>>,
) {
    let name: SharedString = name.to_string().into();
    let description: SharedString = description.to_string().into();
    let path: SharedString = path.display().to_string().into();
    let full_path_label = i18n.detail_full_path();
    let rule_label = i18n.detail_rule_desc();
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
        alert
            .title(name.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(detail_field(rule_label, description.clone()))
                    .child(detail_field(modified_label, modified.clone()))
                    .child(detail_field(full_path_label, path.clone())),
            )
            .button_props(DialogButtonProps::default().ok_text(ok_text))
            .on_ok(|_, _, _| true)
    });
}

fn detail_field(label: &'static str, value: SharedString) -> Div {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_muted())
                .child(label),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors::text_secondary())
                .child(value),
        )
}

/// Informational dialog listing the failed / OS-protected items of the most
/// recent cleanup, so a one-line "N failed" status can be diagnosed.
fn open_failed_details_dialog(
    window: &mut Window,
    cx: &mut App,
    i18n: &I18n,
    record: &CleanupHistoryRecord,
    elevated: bool,
) {
    let title = i18n.cleanup_failed_details_title();
    let ok_text = i18n.dialog_ok();
    let failed_section = i18n.cleanup_failed_section(record.failed_count);
    let protected_section = i18n.cleanup_protected_section(record.protected_count);
    let elevation_hint =
        (!elevated && record.elevation_required).then(|| i18n.cleanup_elevation_required_hint());
    let no_failures = i18n.cleanup_no_failures();
    let failed: Vec<(String, String)> = record
        .failed
        .iter()
        .map(|item| (item.path.display().to_string(), item.reason.clone()))
        .collect();
    let failed_count = record.failed_count;
    let protected_count = record.protected_count;

    // `open_alert_dialog`'s builder is `Fn` (may run more than once), so the
    // body is rebuilt on each call instead of cloning a `Div` element.
    window.open_alert_dialog(cx, move |alert, _, _| {
        let mut body = v_flex().gap_3();
        if failed_count > 0 {
            body = body.child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors::text_primary())
                    .child(failed_section.clone()),
            );
            for (path, reason) in &failed {
                body = body.child(
                    v_flex()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors::text_secondary())
                                .child(path.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors::text_muted())
                                .child(reason.clone()),
                        ),
                );
            }
        }
        if protected_count > 0 {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(colors::warn_orange())
                    .child(protected_section.clone()),
            );
        }
        if let Some(hint) = &elevation_hint {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(colors::accent_blue())
                    .child(*hint),
            );
        }
        if failed_count == 0 && protected_count == 0 {
            body = body.child(
                div()
                    .text_sm()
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
        let mut body = v_flex().gap_3();
        if total == 0 {
            body = body.child(
                div()
                    .text_sm()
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
                        .text_sm()
                        .text_color(colors::text_secondary())
                        .child(path.clone()),
                );
            }
        }
        if let Some(more) = &more_label {
            body = body.child(
                div()
                    .text_xs()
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
        .gap_5()
        .py_12()
        .child(
            div()
                .size(px(72.))
                .rounded(corner_md())
                .bg(colors::accent_blue_bg())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui_kit::component::Icon::new(ui::EMPTY_SCAN)
                        .with_size(px(36.))
                        .text_color(colors::accent_blue()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors::text_primary())
                        .child(i18n.no_scan_results_title()),
                )
                .child(
                    div()
                        .text_base()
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
        .gap_1()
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
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .text_color(colors::text_muted())
                .child(label),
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

// ── Clean-page filter sidebar ──────────────────────────────────────────────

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
        .px_2()
        .pt_3()
        .pb_1()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::text_muted())
        .child(text.into())
}

/// A single scope row. Counts sit on the right so labels stay scannable, and
/// the active row gets a tinted surface rather than a different button shape —
/// the sidebar reads as one list, not eight competing pills.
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
        .px(px(10.))
        .gap_2()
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
                .text_base()
                .text_color(label_color)
                .when(active, |el| el.font_weight(FontWeight::SEMIBOLD))
                .child(label),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_sm()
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
    let view_store = store.clone();
    let view_handle = handle.clone();

    let banner = if safe_only && hidden_count > 0 {
        let size = format_bytes(hidden_bytes);
        Some(
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(colors::warn_orange())
                        .child(i18n.safety_hidden_banner(hidden_count, &size)),
                )
                .child(
                    div()
                        .id("safety-show-hidden")
                        .flex_shrink_0()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::accent_blue())
                        .cursor_pointer()
                        .child(i18n.view_action())
                        .on_click(move |_, _, cx| {
                            view_store.update(cx, |s, cx| {
                                s.safe_only = false;
                                cx.notify();
                            });
                            view_handle.scroll_to_item(0, ScrollStrategy::Top);
                        }),
                ),
        )
    } else if !safe_only && caution_count > 0 {
        let size = format_bytes(caution_bytes);
        Some(
            div()
                .w_full()
                .text_xs()
                .text_color(colors::text_muted())
                .child(i18n.safety_included_banner(caution_count, &size)),
        )
    } else {
        None
    };

    ui::soft_card()
        .p_3()
        .child(
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_base()
                        .text_color(colors::text_primary())
                        .child(i18n.filter_safe_only()),
                )
                .child(
                    Switch::new("cleanup-safe-only")
                        .checked(safe_only)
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
        .child(
            div()
                .pt_2()
                .text_xs()
                .text_color(colors::text_muted())
                .child(i18n.filter_safe_only_hint()),
        )
        .when_some(banner, |card, banner| {
            card.child(div().pt_2().child(banner))
        })
}

/// Protected items are hidden outside expert mode by the scan predicate. Say
/// so instead of letting "All" quietly mean "all except a few".
fn protected_note(i18n: &I18n, count: usize) -> Div {
    v_flex()
        .px_2()
        .pt_3()
        .pb_1()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::text_secondary())
                .child(i18n.filter_protected_hidden(count)),
        )
        .child(
            div()
                .text_xs()
                .text_color(colors::text_muted())
                .child(i18n.filter_protected_hint()),
        )
}

/// Expert mode shows Protected rows, so "All" (16) vs "select all" (15) needs
/// an explanation right where the counts are.
fn protected_bulk_note(i18n: &I18n, count: usize) -> Div {
    v_flex().px_2().pt_3().pb_1().child(
        div()
            .text_xs()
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
        .gap_4()
        .child(ui::empty_state(ui::EMPTY_SCAN, title, hint))
        .when(has_filters, |col| {
            let store = store.clone();
            col.child(
                div()
                    .id("cleanup-reset-empty")
                    .px(px(16.))
                    .py(px(8.))
                    .rounded(corner_sm())
                    .border_1()
                    .border_color(colors::border())
                    .bg(colors::bg_card())
                    .text_base()
                    .text_color(colors::accent_blue())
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
fn open_cleanup_confirmation(
    window: &mut Window,
    cx: &mut App,
    store: Entity<AppStore>,
    count: usize,
    bytes: u64,
    all: bool,
) {
    let i18n = store.read(cx).i18n();
    let settings = store.read(cx).settings.clone();
    let dry_run = settings.dry_run;
    let soft_delete = settings.soft_delete;
    let days = settings.soft_delete_days;
    let ok_text = if dry_run {
        i18n.cleanup_ok_dry_run()
    } else if soft_delete {
        i18n.cleanup_ok_soft()
    } else {
        i18n.cleanup_ok_permanent()
    };
    let ok_variant = if !dry_run && !soft_delete {
        ButtonVariant::Danger
    } else {
        ButtonVariant::Primary
    };
    window.open_alert_dialog(cx, move |alert, _, _| {
        // The dialog builder is an `Fn` (it may run on every open), so the
        // entity has to be cloned inside it before moving into `on_ok`.
        let confirm_store = store.clone();
        alert
            .title(i18n.confirm_cleanup_title())
            .child(if all {
                i18n.confirm_cleanup_all_body(count, bytes, dry_run, soft_delete, days)
            } else {
                i18n.confirm_cleanup_body(count, bytes, dry_run, soft_delete, days)
            })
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

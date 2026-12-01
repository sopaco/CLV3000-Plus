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
const CLEANUP_ROW_H: f32 = 112.;
const CLEANUP_CARD_H: f32 = 100.;
const CLEANUP_PATH_ROW_H: f32 = 36.;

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
        let store = self.store.clone();
        ui::ensure_search_input(
            &mut self.search_input,
            placeholder,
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

    fn render_row(
        &self,
        item: &ScanItem,
        _expert: bool,
        i18n: &I18n,
        lang: clv_core::Language,
        store: Entity<AppStore>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = item.id.clone();
        let selected = store.read(cx).is_item_selected(&id);
        let path_display = item.path.display().to_string();
        let item_path = item.path.clone();
        let item_name = item.name.clone();
        let item_description = i18n::rule_description_label(lang, item.description);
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
                    .gap_2(),
                &item_path,
                i18n,
            )
            .child(
                h_flex()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .h(px(CLEANUP_PATH_ROW_H))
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
                            .child(
                                h_flex()
                                    .min_h(px(CLEANUP_PATH_ROW_H))
                                    .items_center()
                                    .gap_3()
                                    .child(clickable_folder_path(path_id, &item_path, path_display))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_base()
                                            .text_color(colors::accent_blue())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(item.size_human()),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(ui::risk_badge(item.risk, lang))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_base()
                                            .text_color(colors::text_muted())
                                            .truncate()
                                            .child(i18n::tech_stack_label(lang, item.stack)),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_base()
                                            .text_color(colors::text_muted())
                                            .truncate()
                                            .child(i18n::scan_category_label(lang, item.category)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .h(px(CLEANUP_PATH_ROW_H))
                            .child(
                                ui::std_button(Button::new(exp_id).ghost().label(i18n.details()))
                                    .on_click(cx.listener({
                                        let ok_text = i18n.dialog_ok();
                                        let detail_path = item_path.clone();
                                        move |_, _, window, cx| {
                                            open_item_detail_dialog(
                                                window,
                                                cx,
                                                ok_text,
                                                &item_name,
                                                &item_description,
                                                &detail_path,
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
        } = store_ref.cleanup_view_stats();
        let has_active_filters = store_ref.has_active_cleanup_filters();
        let cleanable_all_count = store_ref.cleanable_selected_summary().0;
        let has_query = !store_ref.search_query.trim().is_empty();
        let active_scope = store_ref.cleanup_scope;
        let safe_only = store_ref.safe_only;
        let has_report = store_ref.last_report.is_some();
        let scanning = store_ref.scanning;
        let cleaning = store_ref.cleaning;
        let expert = store_ref.settings.expert_mode;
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
                    .overflow_y_scrollbar()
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
                    )
                    .child(filter_group_label(i18n.filter_safety_label()))
                    .child(safety_toggle(&i18n, safe_only, &store, &scroll_handle))
                    .child(div().flex_1().min_h(px(12.)))
                    .when(protected_hidden_count > 0, |sidebar| {
                        sidebar.child(protected_note(&i18n, protected_hidden_count))
                    }),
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
                                            )
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex_1()
                                                    .text_base()
                                                    .text_color(colors::text_secondary())
                                                    .truncate()
                                                    .child(if has_report {
                                                        i18n.items_selected_summary(
                                                            count,
                                                            selected_count,
                                                        )
                                                    } else {
                                                        i18n.not_scanned_yet().to_string()
                                                    }),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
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
                                                    true,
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
                            .child(
                                div()
                                    .w_full()
                                    .child(ui::search_field(&search_input)),
                            )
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
                                                .on_click(|_, _, _| {
                                                    let _ = clv_platform::relaunch_elevated();
                                                }),
                                            ),
                                    )
                                },
                            )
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
                                let i18n = i18n;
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
                                            i18n.selected_summary(selected_count, selected_bytes),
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
                                                        window, cx, &i18n, &record,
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

fn open_item_detail_dialog(
    window: &mut Window,
    cx: &mut App,
    ok_text: &'static str,
    name: &str,
    description: &str,
    path: &Path,
) {
    let name: SharedString = name.to_string().into();
    let description: SharedString = description.to_string().into();
    let path: SharedString = path.display().to_string().into();
    window.open_alert_dialog(cx, move |alert, _window, _cx| {
        alert
            .title(name.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .text_color(colors::text_secondary())
                            .child(description.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors::text_muted())
                            .child(path.clone()),
                    ),
            )
            .button_props(DialogButtonProps::default().ok_text(ok_text))
            .on_ok(|_, _, _| true)
    });
}

/// Informational dialog listing the failed / OS-protected items of the most
/// recent cleanup, so a one-line "N failed" status can be diagnosed.
fn open_failed_details_dialog(
    window: &mut Window,
    cx: &mut App,
    i18n: &I18n,
    record: &CleanupHistoryRecord,
) {
    let title = i18n.cleanup_failed_details_title();
    let ok_text = i18n.dialog_ok();
    let failed_section = i18n.cleanup_failed_section(record.failed_count);
    let protected_section = i18n.cleanup_protected_section(record.protected_count);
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

fn clickable_folder_path(
    id: impl Into<SharedString>,
    path: &Path,
    label: impl Into<SharedString>,
) -> impl IntoElement {
    let open_path = ui::folder_open_target(path);
    let label: SharedString = label.into();
    let id: SharedString = id.into();

    h_flex()
        .id(id)
        .gap_2()
        .items_center()
        .flex_1()
        .min_w_0()
        .cursor_pointer()
        .on_click(move |_, _, _| {
            open::that(&open_path).ok();
        })
        .hover(|s| s.bg(colors::accent_blue_bg_hover().opacity(0.45)))
        .active(|s| s.bg(colors::accent_blue_bg_pressed().opacity(0.65)))
        .rounded(corner_md())
        .px_2()
        .py_1()
        .child(
            Icon::new(ui::ACTION_OPEN_FOLDER)
                .with_size(px(18.))
                .text_color(colors::accent_blue()),
        )
        .child(ui::middle_truncated_path(label))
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
fn safety_toggle(
    i18n: &I18n,
    safe_only: bool,
    store: &Entity<AppStore>,
    scroll_handle: &UniformListScrollHandle,
) -> Div {
    let store = store.clone();
    let handle = scroll_handle.clone();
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
    window.open_alert_dialog(cx, move |alert, _, _| {
        // The dialog builder is an `Fn` (it may run on every open), so the
        // entity has to be cloned inside it before moving into `on_ok`.
        let confirm_store = store.clone();
        alert
            .title(i18n.confirm_cleanup_title())
            .child(if all {
                i18n.confirm_cleanup_all_body(count, bytes)
            } else {
                i18n.confirm_cleanup_body(count, bytes)
            })
            // `button_props` must precede `on_ok` (gpui-kit resets callbacks).
            .button_props(
                DialogButtonProps::default()
                    .ok_text(i18n.dialog_ok())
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

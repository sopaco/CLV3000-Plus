use crate::app::state::AppStore;
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, space};
use clv_core::{
    CleanupCategory, LargeFileEntry, RiskLevel, RuleDescription, ScanItem, TechStack, format_bytes,
};
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use std::collections::HashSet;

/// Stable selection key for a large-file row (its absolute path).
fn file_key(path: &std::path::Path) -> String {
    path.display().to_string()
}

/// Label for the threshold chip and the empty hint. Taken from the report that
/// produced the list, so a stored 1 MB scan is not labelled with the 100 MB
/// setting the user has since changed.
fn threshold_label(report_mb: Option<u64>, setting_mb: u64) -> String {
    format_bytes(report_mb.unwrap_or(setting_mb).saturating_mul(1024 * 1024))
}

/// The one place both this page and the dashboard tile read the threshold
/// from. The tile used to print the *current setting* next to a count from the
/// old report, which is the same mismatch the page chip had: two numbers, one
/// of them wrong.
pub(crate) fn large_file_threshold_label(
    report: Option<&clv_core::ScanReport>,
    setting_mb: u64,
) -> String {
    threshold_label(report.and_then(|r| r.large_file_threshold_mb), setting_mb)
}

pub struct LargeFilesView {
    store: Entity<AppStore>,
    /// Paths checked for a batch delete. Kept in the view, separate from the
    /// global cleanup selection namespace.
    selected: HashSet<String>,
}

impl LargeFilesView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            selected: HashSet::new(),
        }
    }
}

impl Render for LargeFilesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let i18n = store.i18n();
        let files: Vec<LargeFileEntry> = store
            .last_report
            .as_ref()
            .map(|r| r.large_files.clone())
            .unwrap_or_default();
        // The number that matters is the one that produced this list, not the
        // current setting: after raising or lowering the threshold the stored
        // report still holds the old items. Reports written before the field
        // existed fall back to the setting.
        let threshold = large_file_threshold_label(
            store.last_report.as_ref(),
            store.settings.large_file_threshold_mb,
        );
        let store_entity = self.store.clone();
        let view_entity = cx.entity();
        let selected = self.selected.clone();
        let selected_count = files
            .iter()
            .filter(|f| selected.contains(&file_key(&f.path)))
            .count();
        let all_selected = !files.is_empty() && selected_count == files.len();

        // `file_row` takes only owned / Copy values: under edition 2024 an
        // `&mut Context` argument would be captured by the `impl IntoElement`
        // return type and clash with the select-all / batch-delete listeners.
        let mut rows = Vec::new();
        for file in &files {
            let key = file_key(&file.path);
            let is_selected = selected.contains(&key);
            rows.push(file_row(
                file.clone(),
                i18n,
                store_entity.clone(),
                is_selected,
                view_entity.clone(),
            ));
        }

        let keys: Vec<String> = files.iter().map(|f| file_key(&f.path)).collect();
        let files_for_batch = files.clone();
        let selected_for_batch = selected.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(ui::scroll_y(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::x5())
                    .child(
                        h_flex()
                            .items_center()
                            .gap(space::x3())
                            .child(ui::page_header(
                                i18n.large_files_title(),
                                None::<SharedString>,
                            ))
                            .child(ui::chip(i18n.large_files_threshold_chip(&threshold))),
                    )
                    .child(if files.is_empty() {
                        let has_report = store.last_report.is_some();
                        let (title, hint) = if has_report {
                            (
                                i18n.large_files_empty_after_scan_title(),
                                i18n.large_files_empty_after_scan_hint(),
                            )
                        } else {
                            (
                                i18n.large_files_empty_title(),
                                i18n.large_files_empty_hint().to_string(),
                            )
                        };
                        ui::empty_state_hint(IconName::Inbox, title, hint)
                            // The empty state used to be a dead end: it explained
                            // why the list was empty but offered no way to fill it.
                            .child(
                                ui::action_button(
                                    "lf-rescan",
                                    i18n.rescan(),
                                    Some(ui::ACTION_SCAN),
                                    true,
                                    cx,
                                )
                                .on_click({
                                    let store = store_entity.clone();
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| s.start_scan(cx));
                                    }
                                }),
                            )
                            .into_any_element()
                    } else {
                        ui::glass_card()
                            .p(space::x4())
                            .flex()
                            .flex_col()
                            .gap(space::x2())
                            .child(
                                h_flex()
                                    .gap(space::x2())
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        ui::ghost_pill(
                                            "lf-select-all",
                                            i18n.large_files_select_all(),
                                            all_selected,
                                            cx,
                                        )
                                        .on_click(
                                            cx.listener({
                                                let keys = keys.clone();
                                                move |view, _, _, cx| {
                                                    if all_selected {
                                                        for key in &keys {
                                                            view.selected.remove(key);
                                                        }
                                                    } else {
                                                        view.selected.extend(keys.iter().cloned());
                                                    }
                                                    cx.notify();
                                                }
                                            }),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .text_size(crate::theme::font_body())
                                            .text_color(colors::text_secondary())
                                            .child(i18n.large_files_selected(selected_count)),
                                    )
                                    .child(
                                        ui::danger_cta(
                                            "lf-batch-delete",
                                            i18n.large_files_delete_selected(),
                                            selected_count > 0,
                                        )
                                        .on_click(
                                            cx.listener({
                                                let store = store_entity.clone();
                                                let selected = selected_for_batch;
                                                let files = files_for_batch;
                                                move |_view, _, window, cx| {
                                                    let items: Vec<ScanItem> = files
                                                        .iter()
                                                        .filter(|f| {
                                                            selected.contains(&file_key(&f.path))
                                                        })
                                                        .map(large_file_as_item)
                                                        .collect();
                                                    let count = items.len();
                                                    if count == 0 {
                                                        return;
                                                    }
                                                    let title = i18n.confirm_delete_files_title();
                                                    let body =
                                                        i18n.confirm_delete_files_body(count);
                                                    let ok_text = i18n.dialog_ok();
                                                    let cancel_text = i18n.dialog_cancel();
                                                    let view_entity = cx.entity();
                                                    let store_ok = store.clone();
                                                    window.open_alert_dialog(
                                                        cx,
                                                        move |alert, _, _| {
                                                            let items = items.clone();
                                                            let store_ok = store_ok.clone();
                                                            let view_entity = view_entity.clone();
                                                            alert
                                                                .title(title)
                                                                .child(body.clone())
                                                                .button_props(
                                                                    DialogButtonProps::default()
                                                                        .ok_variant(
                                                                            ButtonVariant::Danger,
                                                                        )
                                                                        .ok_text(ok_text)
                                                                        .cancel_text(cancel_text)
                                                                        .show_cancel(true),
                                                                )
                                                                .on_ok(move |_, _, cx| {
                                                                    store_ok.update(cx, |s, cx| {
                                                                        s.cleanup_paths(
                                                                            items.clone(),
                                                                            cx,
                                                                        );
                                                                    });
                                                                    view_entity.update(
                                                                    cx,
                                                                    |view: &mut LargeFilesView,
                                                                     cx| {
                                                                        view.selected.clear();
                                                                        cx.notify();
                                                                    },
                                                                );
                                                                    true
                                                                })
                                                        },
                                                    );
                                                }
                                            }),
                                        ),
                                    ),
                            )
                            .child(v_flex().w_full().children(rows))
                            .into_any_element()
                    }),
            ))
    }
}

/// All arguments are owned / `Copy`, so the returned element is `'static`.
/// Passing `&mut Context` here would make edition 2024 capture that borrow in
/// the `impl IntoElement` return type and clash with the caller's other `cx`
/// uses (select-all / batch-delete listeners).
fn file_row(
    file: LargeFileEntry,
    i18n: I18n,
    store: Entity<AppStore>,
    is_selected: bool,
    view_entity: Entity<LargeFilesView>,
) -> impl IntoElement {
    let path = file.path.clone();
    let entry = file.clone();
    let row_id = eid(format!("row-{}", file.path.display()));
    let key = file_key(&file.path);
    let row = if is_selected {
        ui::row_selected(ui::list_row())
    } else {
        ui::list_row()
    };
    ui::ctx_menu(
        // Flat table row with a hairline seam — the same shape as the cleanup,
        // analysis and process lists — instead of one card per file.
        row.w_full()
            .flex()
            .py(space::x3())
            .px(space::x2())
            .justify_between()
            .items_center()
            .gap(space::x4())
            .id(row_id),
        &path,
        &i18n,
    )
    .child(
        Checkbox::new(eid(format!("lf-sel-{}", file.path.display())))
            .checked(is_selected)
            .cursor_pointer()
            .on_click({
                let view_entity = view_entity.clone();
                let key = key.clone();
                move |checked, _, cx| {
                    view_entity.update(cx, |view: &mut LargeFilesView, cx| {
                        if *checked {
                            view.selected.insert(key.clone());
                        } else {
                            view.selected.remove(&key);
                        }
                        cx.notify();
                    });
                }
            }),
    )
    .child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap(space::x1())
            .child(
                div()
                    .text_size(crate::theme::font_title())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors::text_primary())
                    .child(file.name.clone()),
            )
            .child(
                ui::middle_ellipsis_path(path.display().to_string(), ui::PATH_TAIL_CHARS)
                    .w_full()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::text_secondary()),
            ),
    )
    .child(
        div()
            .text_size(crate::theme::font_body())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors::text_primary())
            .child(file.size_human()),
    )
    .child(ui::open_path_button(
        SharedString::from(format!("open-{}", file.path.display())),
        &path,
        &i18n,
    ))
    .child(
        ui::danger_row(
            SharedString::from(format!("del-{}", file.path.display())),
            i18n.delete_file(),
        )
        .on_click({
            let store = store.clone();
            let i18n_title = i18n.confirm_delete_file_title();
            let i18n_cancel = i18n.dialog_cancel();
            let body = i18n.confirm_delete_file_body(&entry.name, &entry.size_human());
            move |_, window, cx| {
                let store_ok = store.clone();
                let item = large_file_as_item(&entry);
                let i18n_ok = i18n.dialog_ok();
                let body = body.clone();
                window.open_alert_dialog(cx, move |alert, _, _| {
                    alert
                        .title(i18n_title)
                        .child(body.clone())
                        .button_props(
                            DialogButtonProps::default()
                                .ok_variant(ButtonVariant::Danger)
                                .ok_text(i18n_ok)
                                .cancel_text(i18n_cancel)
                                .show_cancel(true),
                        )
                        .on_ok({
                            let store = store_ok.clone();
                            let item = item.clone();
                            move |_, _, cx| {
                                store.update(cx, |s, cx| {
                                    s.cleanup_paths(vec![item.clone()], cx);
                                });
                                true
                            }
                        })
                });
            }
        }),
    )
}

fn large_file_as_item(file: &LargeFileEntry) -> ScanItem {
    ScanItem {
        id: format!("large-file-{}", file.path.display()),
        path: file.path.clone(),
        name: file.name.clone(),
        size_bytes: file.size_bytes,
        stack: TechStack::Other,
        risk: RiskLevel::Caution,
        category: CleanupCategory::TempFiles,
        description: RuleDescription::R016,
        project_root: file.path.parent().map(std::path::Path::to_path_buf),
        last_modified: file.last_modified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chip and the empty hint must name the threshold that produced the
    /// list. A report scanned at 1 MB used to be labelled "> 100 MB" because the
    /// page read a compile-time constant instead.
    #[test]
    fn the_chip_names_the_threshold_that_produced_the_list() {
        assert_eq!(threshold_label(Some(1), 100), "1.0 MB");
        assert_eq!(threshold_label(Some(100), 1), "100.0 MB");
        // Reports written before the field existed fall back to the setting.
        assert_eq!(threshold_label(None, 100), "100.0 MB");
    }

    /// The dashboard tile uses the same getter, so its count (from the report)
    /// and its threshold can never come from two different scans.
    #[test]
    fn the_dashboard_tile_reads_the_threshold_from_the_report() {
        let report = clv_core::ScanReport {
            large_file_threshold_mb: Some(1),
            ..Default::default()
        };
        assert_eq!(large_file_threshold_label(Some(&report), 100), "1.0 MB");
        assert_eq!(large_file_threshold_label(None, 100), "100.0 MB");
    }
}

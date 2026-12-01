use crate::app::state::AppStore;
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, corner};
use clv_core::{
    CleanupCategory, LARGE_FILE_THRESHOLD_BYTES, LargeFileEntry, RiskLevel, RuleDescription,
    ScanItem, TechStack, format_bytes,
};
use gpui_kit::component::dialog::DialogButtonProps;
use std::collections::HashSet;

/// Stable selection key for a large-file row (its absolute path).
fn file_key(path: &std::path::Path) -> String {
    path.display().to_string()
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
        let threshold = format_bytes(LARGE_FILE_THRESHOLD_BYTES);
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
                    .gap_5()
                    .child(ui::page_header(
                        i18n.large_files_title(),
                        i18n.large_files_subtitle(&threshold),
                    ))
                    .child(if files.is_empty() {
                        let has_report = store.last_report.is_some();
                        let (title, hint) = if has_report {
                            (
                                i18n.large_files_empty_after_scan_title(),
                                i18n.large_files_empty_after_scan_hint(&threshold),
                            )
                        } else {
                            (
                                i18n.large_files_empty_title(),
                                i18n.large_files_empty_hint().to_string(),
                            )
                        };
                        ui::empty_state(IconName::Inbox, title, hint)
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
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                h_flex()
                                    .gap_2()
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
                                            .text_sm()
                                            .text_color(colors::text_secondary())
                                            .child(i18n.large_files_selected(selected_count)),
                                    )
                                    .child(
                                        ui::std_button(
                                            Button::new("lf-batch-delete")
                                                .label(i18n.large_files_delete_selected())
                                                .danger(),
                                        )
                                        .disabled(selected_count == 0)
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
                                                    let mut body =
                                                        i18n.confirm_delete_files_body(count);
                                                    // The executor honours the global dry-run
                                                    // mode; keep this confirmation honest.
                                                    let dry_run = store.read(cx).settings.dry_run;
                                                    if dry_run {
                                                        body.push_str("\n\n");
                                                        body.push_str(i18n.dry_run_banner());
                                                    }
                                                    let ok_text = if dry_run {
                                                        i18n.cleanup_ok_dry_run()
                                                    } else {
                                                        i18n.dialog_ok()
                                                    };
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
                            .children(rows)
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
    ui::ctx_menu(
        h_flex()
            .id(row_id)
            .w_full()
            .p_3()
            .rounded(corner())
            .border_1()
            .border_color(colors::glass_border())
            .bg(colors::glass_bg_soft())
            .justify_between()
            .items_center()
            .gap_4(),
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
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::text_primary())
                    .child(file.name.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors::text_muted())
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(path.display().to_string()),
            ),
    )
    .child(
        div()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors::warn_orange())
            .child(file.size_human()),
    )
    .child(ui::open_path_button(
        SharedString::from(format!("open-{}", file.path.display())),
        &path,
        &i18n,
    ))
    .child(
        ui::std_button(
            Button::new(SharedString::from(format!("del-{}", file.path.display())))
                .danger()
                .label(i18n.delete_file()),
        )
        .on_click({
            let store = store.clone();
            let i18n_title = i18n.confirm_delete_file_title();
            let i18n_cancel = i18n.dialog_cancel();
            let body = i18n.confirm_delete_file_body(&entry.name, &entry.size_human());
            move |_, window, cx| {
                let store_ok = store.clone();
                let item = large_file_as_item(&entry);
                let dry_run = store.read(cx).settings.dry_run;
                let i18n_ok = if dry_run {
                    i18n.cleanup_ok_dry_run()
                } else {
                    i18n.dialog_ok()
                };
                let mut body = body.clone();
                if dry_run {
                    body.push_str("\n\n");
                    body.push_str(i18n.dry_run_banner());
                }
                window.open_alert_dialog(cx, move |alert, _, _| {
                    alert
                        .title(i18n_title)
                        .child(body.clone())
                        .button_props(
                            DialogButtonProps::default()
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

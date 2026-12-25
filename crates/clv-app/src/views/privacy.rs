//! Privacy traces: what this machine remembers about the user.
//!
//! The page scans a narrow, named set of locations (see `clv_core::privacy`),
//! lets the user pick traces and deletes them outright. There is deliberately
//! no recovery area, no "undo" and no retention setting: the whole point is
//! that the file is gone. The confirmation dialog is the only gate, and it is
//! the only place that says the operation is irreversible.

use crate::actions::PrivacyEnterCancel;
use crate::app::state::AppStore;
use crate::prelude::*;
use crate::theme::{colors, space};
use clv_core::{
    OperationHistory, PrivacyKind, PrivacyRoots, PrivacyTrace, format_bytes, scan_privacy,
};
use gpui_kit::AnyElement;
use std::collections::HashSet;

/// One area's traces, in the order the page renders them.
struct KindGroup {
    kind: PrivacyKind,
    traces: Vec<PrivacyTrace>,
}

fn group_by_kind(traces: &[PrivacyTrace]) -> Vec<KindGroup> {
    let mut groups = Vec::new();
    for kind in PrivacyKind::ALL {
        let rows: Vec<PrivacyTrace> = traces
            .iter()
            .filter(|trace| trace.kind == kind)
            .cloned()
            .collect();
        if !rows.is_empty() {
            groups.push(KindGroup { kind, traces: rows });
        }
    }
    groups
}

pub struct PrivacyView {
    store: Entity<AppStore>,
    /// `None` until the first scan finishes; `Some(vec![])` is an honest empty
    /// result and reads differently from "not scanned yet".
    traces: Option<Vec<PrivacyTrace>>,
    selected: HashSet<String>,
    scanning: bool,
    deleting: bool,
    /// A page entry should not leave the list empty until the user presses a
    /// button, but it also must not rescan on every re-render.
    started: bool,
}

impl PrivacyView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            traces: None,
            selected: HashSet::new(),
            scanning: false,
            deleting: false,
            started: false,
        }
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning || self.deleting {
            return;
        }
        self.scanning = true;
        self.traces = None;
        self.selected.clear();
        let settings = self.store.read(cx).settings.clone();
        cx.spawn(async move |weak, cx| {
            let traces = cx
                .background_spawn(async move {
                    match PrivacyRoots::from_environment() {
                        Some(roots) => scan_privacy(&roots, &settings.exclude_paths),
                        // No home directory: nothing to offer, not an error.
                        None => Vec::new(),
                    }
                })
                .await;
            weak.update(cx, |view, cx| {
                view.scanning = false;
                // Default to everything found. The user opened this page to
                // remove traces; the dialog, not the checkboxes, is the gate.
                view.selected = traces.iter().map(|trace| trace.id.clone()).collect();
                view.traces = Some(traces);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn delete(&mut self, traces: Vec<PrivacyTrace>, cx: &mut Context<Self>) {
        if traces.is_empty() || self.deleting {
            return;
        }
        // The cleanup worker writes its own history record from a background
        // thread; starting a privacy delete on top of it would make one of the
        // two whole-file writes lose the other.
        if self
            .store
            .update(cx, |store, cx| store.privacy_busy_with_cleanup(cx))
        {
            return;
        }
        self.deleting = true;
        let settings = self.store.read(cx).settings.clone();
        let store = self.store.clone();
        cx.spawn(async move |weak, cx| {
            let (report, remaining) = cx
                .background_spawn(async move {
                    // The same helper the Clean page uses: privacy may delete
                    // under the configured scan roots and the per-user roots,
                    // and nowhere else.
                    let allowed = clv_core::cleanup_allowed_roots(&settings);
                    let executor =
                        clv_core::PrivacyExecutor::new(settings).with_allowed_roots(allowed);
                    let report = executor.execute(&traces, |_| {});
                    // A privacy record is audit-only: it must never contain
                    // recovery-area entries, so it is persisted here rather
                    // than through the cleanup history writer.
                    let mut history = OperationHistory::load();
                    history.append(
                        clv_core::OperationRecord::privacy(&report),
                        clv_platform::trash_volumes().as_ref(),
                    );
                    if let Err(error) = history.save() {
                        tracing::warn!("privacy history could not be saved: {error}");
                    }
                    let removed = removed_ids(&traces);
                    (report, removed)
                })
                .await;

            if let Some(weak_view) = weak.upgrade() {
                weak_view.update(cx, |view, cx| {
                    view.deleting = false;
                    if let Some(traces) = &mut view.traces {
                        traces.retain(|trace| !remaining.contains(&trace.id));
                    }
                    view.selected.clear();
                    store.update(cx, |store, cx| {
                        store.note_privacy_run(&report, cx);
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

/// Which traces this run actually removed: the ones whose file is gone. A
/// refusal leaves the file in place, and so does a cancellation; both stay on
/// the page instead of disappearing as if they had been deleted.
fn removed_ids(traces: &[PrivacyTrace]) -> HashSet<String> {
    traces
        .iter()
        .filter(|trace| !trace.path.exists())
        .map(|trace| trace.id.clone())
        .collect()
}

impl Render for PrivacyView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.started {
            self.started = true;
            self.scan(cx);
        }

        let store = self.store.read(cx);
        let i18n = store.i18n();
        let traces = self.traces.clone().unwrap_or_default();
        let selected = self.selected.clone();
        let selected_traces: Vec<PrivacyTrace> = traces
            .iter()
            .filter(|trace| selected.contains(&trace.id))
            .cloned()
            .collect();
        let selected_bytes: u64 = selected_traces.iter().map(|trace| trace.bytes).sum();
        let selected_count = selected_traces.len();
        let all_selected = !traces.is_empty() && selected_count == traces.len();
        let scanning = self.scanning;
        let deleting = self.deleting;
        let has_result = self.traces.is_some();

        let groups = group_by_kind(&traces);
        let all_ids: Vec<String> = traces.iter().map(|trace| trace.id.clone()).collect();
        // The delete CTA lives in a bottom bar, not at the end of the scroll
        // content, so it is built here and mounted below the list.
        let mut delete_button: Option<Button> = None;

        let mut content = div().flex().flex_col().gap(space::x5()).child(
            v_flex()
                .gap(space::x2())
                .child(
                    h_flex()
                        .items_center()
                        .gap(space::x3())
                        .child(ui::page_header(i18n.privacy_title(), None::<SharedString>))
                        .child(ui::chip(i18n.privacy_irreversible_note())),
                )
                .child(ui::page_subtitle(i18n.privacy_subtitle())),
        );

        if scanning {
            content = content.child(ui::empty_state_loading(
                i18n.privacy_scanning(),
                i18n.privacy_subtitle(),
            ));
        } else if !has_result || traces.is_empty() {
            content = content.child(
                ui::empty_state(IconName::EyeOff, i18n.privacy_empty_title()).child(
                    ui::action_button(
                        "privacy-rescan",
                        i18n.privacy_scan_again(),
                        Some(ui::ACTION_SCAN),
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|view, _, _, cx| view.scan(cx))),
                ),
            );
        } else {
            content = content.child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(space::x3())
                    .child(
                        ui::ghost_pill(
                            "privacy-select-all",
                            i18n.large_files_select_all(),
                            all_selected,
                            cx,
                        )
                        .on_click(cx.listener({
                            let ids = all_ids.clone();
                            move |view, _, _, cx| {
                                let all_on = view.traces.as_ref().is_some_and(|t| {
                                    !t.is_empty() && t.iter().all(|x| view.selected.contains(&x.id))
                                });
                                if all_on {
                                    view.selected.clear();
                                } else {
                                    view.selected.extend(ids.iter().cloned());
                                }
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        div()
                            .text_size(crate::theme::font_body())
                            .text_color(colors::text_secondary())
                            .child(
                                i18n.privacy_selected(
                                    selected_count,
                                    &format_bytes(selected_bytes),
                                ),
                            ),
                    )
                    .child(
                        h_flex().gap(space::x2()).items_center().child(
                            ui::std_button(
                                Button::new("privacy-rescan").label(i18n.privacy_scan_again()),
                            )
                            .disabled(deleting)
                            .on_click(cx.listener(|view, _, _, cx| view.scan(cx))),
                        ),
                    ),
            );

            for group in &groups {
                let rows = group
                    .traces
                    .iter()
                    .map(|trace| trace_row(trace, selected.contains(&trace.id), cx.entity()))
                    .collect::<Vec<_>>();
                content = content.child(
                    ui::glass_card()
                        .p(space::x4())
                        .flex()
                        .flex_col()
                        .gap(space::x3())
                        .child(ui::section_title(i18n.privacy_kind_label(group.kind)))
                        .children(rows),
                );
            }

            let button = ui::danger_cta(
                "privacy-delete",
                i18n.privacy_delete(selected_count),
                selected_count > 0 && !deleting,
            )
            .on_click(cx.listener({
                let selected_traces = selected_traces.clone();
                move |view, _, window, cx| {
                    if selected_traces.is_empty() || view.deleting {
                        return;
                    }
                    let count = selected_traces.len();
                    let bytes: u64 = selected_traces.iter().map(|trace| trace.bytes).sum();
                    let title = i18n.privacy_confirm_title();
                    let body = i18n.privacy_confirm_body(count, &format_bytes(bytes));
                    let ok_text = i18n.privacy_confirm_action();
                    let cancel_text = i18n.dialog_cancel();
                    let traces = selected_traces.clone();
                    // Default focus and Enter both land on Cancel: the primary
                    // footer button is first in tab order and the dialog's own
                    // Enter binding is shadowed by `PrivacyEnterCancel`.
                    let cancel_focus = cx.focus_handle();
                    let view_entity = cx.entity();
                    window.open_alert_dialog(cx, move |alert, _, _| {
                        // `Fn`, not `FnOnce`: every value the buttons use is
                        // cloned per build.
                        let cancel_focus = cancel_focus.clone();
                        let body = body.clone();
                        let traces = traces.clone();
                        let view_entity = view_entity.clone();
                        // A custom footer, not `button_props`: this is the one
                        // dialog whose Enter key must cancel, and the built-in
                        // footer only renders the default action buttons.
                        alert.title(title).child(body).footer(
                            h_flex()
                                .w_full()
                                .justify_end()
                                .gap(space::x2())
                                .key_context("PrivacyDialog")
                                .on_action(|_: &PrivacyEnterCancel, window, cx| {
                                    window.close_dialog(cx);
                                })
                                .child(
                                    // Cancel keeps initial focus and is first in
                                    // tab order: the destructive action must
                                    // never be the one a stray Enter triggers.
                                    ui::dialog_button(
                                        Button::new("privacy-confirm-cancel")
                                            .label(cancel_text)
                                            .track_focus(&cancel_focus)
                                            .on_click(move |_, window, cx| {
                                                window.close_dialog(cx);
                                            }),
                                    ),
                                )
                                .child(ui::dialog_button(
                                    Button::new("privacy-confirm-delete")
                                        .label(ok_text)
                                        .danger()
                                        .on_click(move |_, window, cx| {
                                            view_entity.update(cx, |view, cx| {
                                                view.delete(traces.clone(), cx);
                                            });
                                            window.close_dialog(cx);
                                        }),
                                )),
                        )
                    });
                }
            }));
            delete_button = Some(button);
        }

        let footer = delete_button.map(|button| {
            h_flex()
                .w_full()
                .flex_shrink_0()
                .justify_end()
                .px(space::x6())
                .py(space::x3())
                .border_t_1()
                .border_color(colors::border())
                .bg(colors::bg_app())
                .child(button)
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(ui::scroll_y(content))
            .when_some(footer, |el, footer| el.child(footer))
    }
}

fn trace_row(trace: &PrivacyTrace, checked: bool, view_entity: Entity<PrivacyView>) -> AnyElement {
    let id = trace.id.clone();
    let key = trace.id.clone();
    let parent = trace
        .path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let name = trace
        .path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| trace.path.display().to_string());

    h_flex()
        .w_full()
        .items_center()
        .gap(space::x3())
        .py(space::x1())
        .child(
            Checkbox::new(eid(format!("privacy-cb-{key}")))
                .checked(checked)
                .cursor_pointer()
                .on_click(move |new_checked, _, cx| {
                    // The checkbox owns its own state; the view only mirrors
                    // it. Keeping the id list in the view is what lets the
                    // delete button sum bytes without re-reading rows.
                    let selected = *new_checked;
                    view_entity.update(cx, |view, cx| {
                        if selected {
                            view.selected.insert(id.clone());
                        } else {
                            view.selected.remove(&id);
                        }
                        cx.notify();
                    });
                }),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0()
                .child(
                    div()
                        .truncate()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_primary())
                        .child(name),
                )
                .child(
                    ui::middle_ellipsis_path(parent, ui::PATH_TAIL_CHARS)
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_muted()),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(crate::theme::font_meta())
                .text_color(colors::text_secondary())
                .child(format_bytes(trace.bytes)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn trace(id: &str, path: &str) -> PrivacyTrace {
        PrivacyTrace {
            id: id.into(),
            kind: PrivacyKind::TerminalHistory,
            path: PathBuf::from(path),
            bytes: 10,
        }
    }

    /// The page drops a row only when the file is really gone. A refusal or a
    /// cancelled run leaves the row in place, so the list never claims a
    /// deletion that did not happen.
    #[test]
    fn only_files_that_disappeared_leave_the_page() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let removed = kept.with_extension("definitely-missing");
        assert!(kept.exists());
        assert!(!removed.exists());
        // A missing path is what the worker leaves behind after a successful
        // unlink; a refusal leaves the file in place.
        let gone = removed_ids(&[
            trace("gone", &removed.display().to_string()),
            trace("kept", &kept.display().to_string()),
        ]);
        assert!(gone.contains("gone"));
        assert!(!gone.contains("kept"));
    }
}

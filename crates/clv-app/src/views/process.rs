use crate::app::state::{AppPage, AppStore};
use crate::i18n::{self, I18n};
use crate::prelude::*;
use crate::theme::{colors, space};
use crate::ui::SearchInput;
use clv_core::format_bytes;
use clv_platform::{ProcessEnumerator, ProcessInfo, ProcessSort};
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::InputState;
use gpui_kit::{ScrollStrategy, Subscription, UniformListScrollHandle};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Process rows use the shared list-row height so a row is the same height on
/// every page (the table used to be 52px, 4px shorter than the analysis list).
fn process_row_height() -> gpui_kit::Pixels {
    crate::theme::control::row_height()
}

const DEFAULT_MAX_PROCESSES: usize = 50;
const SEARCH_MAX_PROCESSES: usize = 200;

pub struct ProcessView {
    store: Entity<AppStore>,
    #[allow(dead_code)]
    _store_subscription: Subscription,
    all_processes: Vec<ProcessInfo>,
    search_query: String,
    search_input: Option<SearchInput>,
    sort: ProcessSort,
    scroll_handle: UniformListScrollHandle,
    poll_generation: u64,
    visible: bool,
    enumerator: Option<Arc<Mutex<ProcessEnumerator>>>,
    last_process_refresh_trigger: u64,
    /// PIDs checked for a batch terminate, kept in the view.
    selected: HashSet<u32>,
}

impl ProcessView {
    pub fn new(store: Entity<AppStore>, cx: &mut Context<Self>) -> Self {
        let store_subscription = cx.observe(&store, |view, store, cx| {
            let trigger = store.read(cx).process_refresh_trigger;
            if trigger != view.last_process_refresh_trigger {
                view.last_process_refresh_trigger = trigger;
                if view.visible {
                    view.refresh_now(cx);
                }
            }

            let active = store.read(cx).page == AppPage::Process;
            if active && !view.visible {
                view.on_show(cx);
            } else if !active && view.visible {
                view.on_hide(cx);
            }
        });

        let mut view = Self {
            store,
            _store_subscription: store_subscription,
            all_processes: Vec::new(),
            search_query: String::new(),
            search_input: None,
            sort: ProcessSort::Memory,
            scroll_handle: UniformListScrollHandle::new(),
            poll_generation: 0,
            visible: false,
            enumerator: None,
            last_process_refresh_trigger: 0,
            selected: HashSet::new(),
        };
        if view.store.read(cx).page == AppPage::Process {
            view.on_show(cx);
        }
        view
    }

    fn processes_from_enumerator(
        enumerator: &Arc<Mutex<ProcessEnumerator>>,
        sort: ProcessSort,
    ) -> Vec<ProcessInfo> {
        enumerator
            .lock()
            .expect("process enumerator lock")
            .list(sort)
    }

    /// Adopt an enumeration result and prune selections for PIDs that no
    /// longer exist.
    ///
    /// The process list refreshes every 2s; without this a process that exits
    /// on its own stays "selected" and the batch kill would keep targeting a
    /// dead PID.
    fn adopt_processes(&mut self, processes: Vec<ProcessInfo>) {
        let live: HashSet<u32> = processes.iter().map(|proc| proc.pid).collect();
        self.selected.retain(|pid| live.contains(pid));
        self.all_processes = processes;
    }

    fn filtered_processes(&self) -> Vec<ProcessInfo> {
        let query = self.search_query.trim().to_lowercase();
        if query.is_empty() {
            return self
                .all_processes
                .iter()
                .take(DEFAULT_MAX_PROCESSES)
                .cloned()
                .collect();
        }

        self.all_processes
            .iter()
            .filter(|proc| {
                proc.name.to_lowercase().contains(&query)
                    || proc.pid.to_string().contains(&query)
                    || i18n::process_category_matches_query(&proc.category, &query)
            })
            .take(SEARCH_MAX_PROCESSES)
            .cloned()
            .collect()
    }

    fn ensure_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let i18n = self.store.read(cx).i18n();
        let placeholder = i18n.process_search_placeholder();
        let lang = i18n.lang;
        ui::ensure_search_input(
            &mut self.search_input,
            placeholder,
            "",
            lang,
            window,
            cx,
            |view, value, _cx| {
                view.search_query = value;
                view.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
            },
        )
    }

    pub fn on_show(&mut self, cx: &mut Context<Self>) {
        if self.visible {
            return;
        }
        self.visible = true;
        self.poll_generation = self.poll_generation.wrapping_add(1);
        let poll_gen = self.poll_generation;
        let sort = self.sort;
        cx.spawn(async move |weak, cx| {
            let enumerator = cx
                .background_spawn(async { Arc::new(Mutex::new(ProcessEnumerator::new())) })
                .await;
            let enumerator_for_list = enumerator.clone();
            let processes = cx
                .background_spawn(async move {
                    Self::processes_from_enumerator(&enumerator_for_list, sort)
                })
                .await;
            weak.update(cx, |view, cx| {
                if view.poll_generation != poll_gen || !view.visible {
                    return;
                }
                view.enumerator = Some(enumerator);
                view.adopt_processes(processes);
                cx.notify();
                view.spawn_poll_loop(cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn on_hide(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.poll_generation = self.poll_generation.wrapping_add(1);
        self.enumerator = None;
        cx.notify();
    }

    fn refresh_now(&mut self, cx: &mut Context<Self>) {
        let Some(enumerator) = self.enumerator.clone() else {
            return;
        };
        let poll_gen = self.poll_generation;
        let sort = self.sort;
        cx.spawn(async move |weak, cx| {
            let processes = cx
                .background_spawn(async move { Self::processes_from_enumerator(&enumerator, sort) })
                .await;
            weak.update(cx, |view, cx| {
                if view.poll_generation != poll_gen || !view.visible {
                    return;
                }
                view.adopt_processes(processes);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn spawn_poll_loop(&mut self, cx: &mut Context<Self>) {
        let poll_gen = self.poll_generation;
        let Some(enumerator) = self.enumerator.clone() else {
            return;
        };
        cx.spawn(async move |weak, cx| {
            loop {
                // 2s instead of 1s: `refresh_all` re-enumerates every process,
                // so halving the poll rate cuts that cost without a visible lag.
                cx.background_executor().timer(Duration::from_secs(2)).await;

                let should_continue = weak
                    .read_with(cx, |view, _| {
                        view.visible && view.poll_generation == poll_gen
                    })
                    .unwrap_or(false);
                if !should_continue {
                    break;
                }

                let sort = weak
                    .read_with(cx, |view, _| view.sort)
                    .unwrap_or(ProcessSort::Memory);
                let enumerator = enumerator.clone();
                let processes = cx
                    .background_spawn(
                        async move { Self::processes_from_enumerator(&enumerator, sort) },
                    )
                    .await;

                let still_valid = weak
                    .update(cx, |view, cx| {
                        if !view.visible || view.poll_generation != poll_gen {
                            false
                        } else {
                            view.adopt_processes(processes);
                            cx.notify();
                            true
                        }
                    })
                    .unwrap_or(false);
                if !still_valid {
                    break;
                }
            }
        })
        .detach();
    }

    fn set_sort(&mut self, sort: ProcessSort, cx: &mut Context<Self>) {
        if self.sort == sort {
            return;
        }
        self.sort = sort;
        self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
        self.refresh_now(cx);
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        ix: usize,
        processes: &[ProcessInfo],
        i18n: &I18n,
        lang: clv_core::Language,
        store: Entity<AppStore>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(proc) = processes.get(ix) else {
            return div().h(process_row_height());
        };

        let pid = proc.pid;
        let name = proc.name.clone();
        let mem = format_bytes(proc.memory_bytes);
        let cpu = format!("{:.1}%", proc.cpu_percent);
        let cat = i18n::process_category_label(lang, &proc.category);
        let kill_id = eid(format!("kill-{pid}"));

        // Flat table row, not a card: same baseline as the analysis / cleanup /
        // large-file lists (hairline underneath, page showing through). A card
        // per row turned a 12-row table into 12 stacked tiles.
        let mut row = ui::list_row().h(process_row_height()).px(space::x4());
        if self.selected.contains(&pid) {
            row = ui::row_selected(row);
        }
        row.child(
            h_flex()
                .size_full()
                .items_center()
                .gap(space::x4())
                .child(
                    div()
                        .w(px(28.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Checkbox::new(eid(format!("proc-sel-{pid}")))
                                .checked(self.selected.contains(&pid))
                                .cursor_pointer()
                                .on_click(cx.listener({
                                    move |view, checked, _, cx| {
                                        if *checked {
                                            view.selected.insert(pid);
                                        } else {
                                            view.selected.remove(&pid);
                                        }
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(space::x4())
                        .items_center()
                        .child(cell(pid.to_string(), px(60.), colors::text_muted()))
                        .child(name_cell(name.clone(), colors::text_primary()))
                        .child(cell(cpu, px(80.), colors::text_primary()))
                        .child(cell(mem, px(100.), colors::text_secondary()))
                        .child(cell(cat.to_string(), px(80.), colors::text_muted())),
                )
                .child(
                    ui::danger_row(kill_id, i18n.kill_process()).on_click(cx.listener({
                        let store = store.clone();
                        let proc_name = name.clone();
                        move |this, _, window, cx| {
                            let i18n = this.store.read(cx).i18n();
                            let store = store.clone();
                            let proc_name = proc_name.clone();
                            window.open_alert_dialog(cx, move |alert, _, _| {
                                alert
                                    .title(i18n.confirm_kill_title())
                                    .child(i18n.confirm_kill_body(&proc_name, pid))
                                    .button_props(
                                        DialogButtonProps::default()
                                            .ok_variant(ButtonVariant::Danger)
                                            .ok_text(i18n.confirm_end_process_ok())
                                            .cancel_text(i18n.dialog_cancel())
                                            .show_cancel(true),
                                    )
                                    .on_ok({
                                        let store = store.clone();
                                        move |_, _, cx| {
                                            store.update(cx, |s, cx| {
                                                s.kill_process_pid(pid, cx);
                                            });
                                            true
                                        }
                                    })
                            });
                        }
                    })),
                ),
        )
    }
}

impl Render for ProcessView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i18n = self.store.read(cx).i18n();
        let lang = self.store.read(cx).language();
        let search_input = self.ensure_search_input(window, cx);
        let sort = self.sort;
        let processes = self.filtered_processes();
        let count = processes.len();
        let total = self.all_processes.len();
        let scroll_handle = self.scroll_handle.clone();
        let searching = !self.search_query.trim().is_empty();
        let store = self.store.clone();
        let selected_count = self.selected.len();
        let visible_pids: Vec<u32> = processes.iter().map(|p| p.pid).collect();

        div()
            .id("process-view")
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .flex_shrink_0()
                    .px(space::x6())
                    .pt(space::x6())
                    .pb(space::x4())
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(ui::page_header(
                                i18n.process_page_title(),
                                Some(if searching {
                                    i18n.process_search_found(count, total)
                                } else {
                                    i18n.process_list_summary(DEFAULT_MAX_PROCESSES, total)
                                }),
                            ))
                            .child(
                                h_flex()
                                    .gap(space::x2())
                                    .child(div().w(px(240.)).child(ui::search_field(&search_input)))
                                    .child(sort_button(
                                        "sort-mem",
                                        i18n.sort_by_memory(),
                                        ProcessSort::Memory,
                                        sort,
                                        cx,
                                    ))
                                    .child(sort_button(
                                        "sort-cpu",
                                        i18n.sort_by_cpu(),
                                        ProcessSort::Cpu,
                                        sort,
                                        cx,
                                    ))
                                    .child(sort_button(
                                        "sort-name",
                                        i18n.sort_by_name(),
                                        ProcessSort::Name,
                                        sort,
                                        cx,
                                    ))
                                    .child(
                                        ui::action_button(
                                            "proc-refresh",
                                            i18n.refresh(),
                                            None,
                                            false,
                                            cx,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.refresh_now(cx);
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
            .child(
                div().flex_shrink_0().px(space::x6()).pb(space::x3()).child(
                    h_flex()
                        .gap(space::x2())
                        .items_center()
                        .child(
                            ui::ghost_pill("proc-select-all", i18n.process_select_all(), false, cx)
                                .on_click(cx.listener({
                                    let visible_pids = visible_pids.clone();
                                    move |view, _, _, cx| {
                                        let all = !visible_pids.is_empty()
                                            && visible_pids
                                                .iter()
                                                .all(|pid| view.selected.contains(pid));
                                        if all {
                                            for pid in &visible_pids {
                                                view.selected.remove(pid);
                                            }
                                        } else {
                                            view.selected.extend(visible_pids.iter().copied());
                                        }
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            div()
                                .text_size(crate::theme::font_body())
                                .text_color(colors::text_secondary())
                                .child(i18n.process_selected_count(selected_count)),
                        )
                        .child(
                            ui::danger_cta(
                                "proc-batch-kill",
                                i18n.process_kill_selected(),
                                selected_count > 0,
                            )
                            .on_click(cx.listener({
                                let store = store.clone();
                                move |view, _, window, cx| {
                                    let pids: Vec<u32> = view.selected.iter().copied().collect();
                                    let count = pids.len();
                                    if count == 0 {
                                        return;
                                    }
                                    let title = i18n.confirm_kill_selected_title();
                                    let body = i18n.confirm_kill_selected_body(count);
                                    let ok_text = i18n.confirm_end_process_ok();
                                    let cancel_text = i18n.dialog_cancel();
                                    let view_entity = cx.entity();
                                    let store_ok = store.clone();
                                    window.open_alert_dialog(cx, move |alert, _, _| {
                                        let pids = pids.clone();
                                        let store_ok = store_ok.clone();
                                        let view_entity = view_entity.clone();
                                        alert
                                            .title(title)
                                            .child(body.clone())
                                            .button_props(
                                                DialogButtonProps::default()
                                                    .ok_variant(ButtonVariant::Danger)
                                                    .ok_text(ok_text)
                                                    .cancel_text(cancel_text)
                                                    .show_cancel(true),
                                            )
                                            .on_ok(move |_, _, cx| {
                                                store_ok.update(cx, |s, cx| {
                                                    for pid in &pids {
                                                        s.kill_process_pid(*pid, cx);
                                                    }
                                                });
                                                view_entity.update(
                                                    cx,
                                                    |view: &mut ProcessView, cx| {
                                                        view.selected.clear();
                                                        cx.notify();
                                                    },
                                                );
                                                true
                                            })
                                    });
                                }
                            })),
                        ),
                ),
            )
            .child(
                // Column header as a flat band over the first row, not a card:
                // the rows under it are flat, so a rounded card header would
                // float above the table it labels.
                div().flex_shrink_0().px(space::x6()).child(
                    div()
                        .w_full()
                        .px(space::x4())
                        .py(space::x2())
                        .border_b_1()
                        .border_color(colors::border())
                        .child(
                            h_flex()
                                .w_full()
                                .gap(space::x4())
                                .child(div().w(px(28.)).flex_shrink_0())
                                .child(header_cell(i18n.col_pid(), px(60.)))
                                .child(header_name_cell(i18n.col_name()))
                                .child(header_cell(i18n.col_cpu(), px(80.)))
                                .child(header_cell(i18n.col_memory(), px(100.)))
                                .child(header_cell(i18n.col_category(), px(80.)))
                                .child(div().w(px(96.))),
                        ),
                ),
            )
            .child(ui::list_body(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .px(space::x6())
                    .pb(space::x6())
                    .when(count == 0, |this| {
                        this.flex().items_center().justify_center().child({
                            let message: SharedString = if searching {
                                i18n.no_matching_processes().into()
                            } else if total == 0 {
                                i18n.loading_processes().into()
                            } else {
                                i18n.no_processes_to_show().into()
                            };
                            div()
                                .text_size(crate::theme::font_body())
                                .text_color(colors::text_muted())
                                .child(message)
                        })
                    })
                    .when(count > 0, |this| {
                        this.child(ui::uniform_list_pane(
                            "process-rows",
                            count,
                            scroll_handle,
                            cx,
                            move |this, visible_range, window, cx| {
                                let store = store.clone();
                                let processes = this.filtered_processes();
                                visible_range
                                    .map(|ix| {
                                        this.render_row(
                                            ix,
                                            &processes,
                                            &i18n,
                                            lang,
                                            store.clone(),
                                            window,
                                            cx,
                                        )
                                    })
                                    .collect()
                            },
                        ))
                    }),
            ))
    }
}

fn header_cell(text: &str, width: gpui_kit::Pixels) -> Div {
    div()
        .w(width)
        .text_size(crate::theme::font_body())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::text_muted())
        .child(text.to_string())
}

fn header_name_cell(text: &str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_size(crate::theme::font_body())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::text_muted())
        .child(text.to_string())
}

fn name_cell(text: String, color: gpui_kit::Hsla) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_size(crate::theme::font_body())
        .text_color(color)
        .truncate()
        .child(text)
}

fn cell(text: String, width: gpui_kit::Pixels, color: gpui_kit::Hsla) -> Div {
    div()
        .w(width)
        .text_size(crate::theme::font_body())
        .text_color(color)
        .truncate()
        .child(text)
}

fn sort_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    sort: ProcessSort,
    current: ProcessSort,
    cx: &mut Context<ProcessView>,
) -> Button {
    let active = current == sort;
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    ui::ghost_pill(id, label, active, cx).on_click(cx.listener(move |this, _, _, cx| {
        this.set_sort(sort, cx);
    }))
}

use crate::app::state::{AppPage, AppStore};
use crate::i18n::{self, I18n};
use crate::prelude::*;
use crate::theme::{colors, space};
use crate::ui::SearchInput;
use clv_core::{AgentProject, RiskLevel, agent_reason_matches_query, format_agent_reason};
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::InputState;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{ScrollStrategy, UniformListScrollHandle};
use std::sync::Arc;

/// Virtualized row slot — card body + gap between rows.
const AGENT_ROW_H: f32 = AGENT_CARD_H;
const AGENT_CARD_H: f32 = 60.;

pub struct AgentView {
    store: Entity<AppStore>,
    search_query: String,
    search_input: Option<SearchInput>,
    scroll_handle: UniformListScrollHandle,
}

impl AgentView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            search_query: String::new(),
            search_input: None,
            scroll_handle: UniformListScrollHandle::new(),
        }
    }

    fn all_projects(&self, cx: &Context<Self>) -> Vec<AgentProject> {
        self.store
            .read(cx)
            .last_report
            .as_ref()
            .map(|r| r.agent_projects.clone())
            .unwrap_or_default()
    }

    fn filtered_projects(&self, cx: &Context<Self>) -> Vec<AgentProject> {
        let query = self.search_query.trim().to_lowercase();
        let projects = self.all_projects(cx);
        if query.is_empty() {
            return projects;
        }

        projects
            .into_iter()
            .filter(|project| {
                project.name.to_lowercase().contains(&query)
                    || agent_reason_matches_query(&project.reason_parts, &query)
                    || project
                        .path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
                    || project
                        .stacks
                        .iter()
                        .any(|stack| i18n::tech_stack_matches_query(*stack, &query))
            })
            .collect()
    }

    fn ensure_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let i18n = self.store.read(cx).i18n();
        let placeholder = i18n.agent_search_placeholder();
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

    fn render_row(
        &self,
        project: &clv_core::AgentProject,
        i18n: &I18n,
        lang: clv_core::Language,
        store: Entity<AppStore>,
        scanning: bool,
    ) -> Div {
        let stacks: String = project
            .stacks
            .iter()
            .map(|s| i18n::tech_stack_label(lang, *s))
            .collect::<Vec<_>>()
            .join(" · ");
        let inactive = project
            .days_inactive
            .map(|d| i18n.days_inactive(d))
            .unwrap_or_else(|| i18n.unknown().to_string());
        let risk = if project.days_inactive.unwrap_or(0) > 14 {
            RiskLevel::Safe
        } else {
            RiskLevel::Caution
        };
        let path = project.path.clone();
        let store_clean = store.clone();
        let clean_id = eid(format!("agent-clean-{}", project.name));
        let open_id = eid(format!("agent-open-{}", project.name));
        let row_id = eid(format!("agent-row-{}", project.path.display()));
        // The detection reason left the row: it repeated itself on every row
        // ("marker folder + unused"), so the list now shows only name, stack,
        // idle days and size. The full sentence stays on the row tooltip.
        let reason = format_agent_reason(lang, &project.reason_parts);

        div()
            .w_full()
            .h(px(AGENT_ROW_H))
            .child(
                ui::ctx_menu(
                    div()
                        .id(row_id)
                        .w_full()
                        .h(px(AGENT_CARD_H))
                        .px(space::x4())
                        .bg(colors::bg_card())
                        .border_b_1()
                        .border_color(colors::border())
                        .tooltip(move |window, cx| {
                            Tooltip::new(reason.clone()).build(window, cx)
                        }),
                    &path,
                    i18n,
                )
                    .child(
                        h_flex()
                            .size_full()
                            .justify_between()
                            .items_center()
                            .gap(space::x4())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(space::x1())
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(crate::theme::font_body())
                                            .text_color(colors::text_primary())
                                            .truncate()
                                            .child(project.name.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(space::x2())
                                            .child(ui::risk_text(risk, lang))
                                            .child(
                                                div()
                                                    .text_size(crate::theme::font_meta())
                                                    .text_color(colors::text_muted())
                                                    .truncate()
                                                    .child(stacks),
                                            )
                                            .child(
                                                div()
                                                    .text_size(crate::theme::font_meta())
                                                    .text_color(colors::text_muted())
                                                    .child(inactive),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .gap(space::x2())
                                    .child(
                                        div()
                                            .text_size(crate::theme::font_body())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors::text_primary())
                                            .child(project.size_human()),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(space::x2())
                                            .child(ui::open_path_button(open_id, &path, i18n))
                                            .child(
                                                ui::text_action(
                                                    clean_id,
                                                    i18n.review_in_cleanup(),
                                                )
                                                .disabled(scanning)
                                                .on_click({
                                                    let store = store_clean.clone();
                                                    let project_path = path.clone();
                                                    move |_, window, cx| {
                                                        let caution = store
                                                            .read(cx)
                                                            .project_has_caution_items(&project_path);
                                                        let go = Arc::new({
                                                            let store = store.clone();
                                                            let project_path = project_path.clone();
                                                            move |cx: &mut App| {
                                                                store.update(cx, |s, cx| {
                                                                    // Land on an unfiltered view so
                                                                    // every newly selected item is
                                                                    // visible, then select only
                                                                    // this project.
                                                                    s.reset_cleanup_filters(cx);
                                                                    s.select_project_items(
                                                                        &project_path,
                                                                    );
                                                                    s.set_page(
                                                                        AppPage::Cleanup,
                                                                        cx,
                                                                    );
                                                                });
                                                            }
                                                        });
                                                        if caution {
                                                            let i18n = store.read(cx).i18n();
                                                            window.open_alert_dialog(cx, move |alert, _, _| {
                                                                alert
                                                                    .title(
                                                                        i18n.confirm_caution_items_title(),
                                                                    )
                                                                    .child(
                                                                        i18n.confirm_caution_items_body(),
                                                                    )
                                                                    .button_props(
                                                                        DialogButtonProps::default()
                                                                            .ok_text(i18n.dialog_ok())
                                                                            .cancel_text(
                                                                                i18n.dialog_cancel(),
                                                                            )
                                                                            .show_cancel(true),
                                                                    )
                                                                    .on_ok({
                                                                        let go = go.clone();
                                                                        move |_, _, cx| {
                                                                            go(cx);
                                                                            true
                                                                        }
                                                                    })
                                                            });
                                                        } else {
                                                            go(cx);
                                                        }
                                                    }
                                                }),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}

impl Render for AgentView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let search_input = self.ensure_search_input(window, cx);
        let store_ref = self.store.read(cx);
        let i18n = store_ref.i18n();
        let lang = store_ref.language();
        let total = store_ref
            .last_report
            .as_ref()
            .map(|r| r.agent_projects.len())
            .unwrap_or(0);
        let projects = self.filtered_projects(cx);
        let store = self.store.clone();
        let scanning = store_ref.scanning;
        let has_report = store_ref.last_report.is_some();
        let roots_scanned = store_ref
            .last_report
            .as_ref()
            .map(|r| r.roots_scanned.len())
            .unwrap_or(0);
        let scan_phase = store_ref.scan_phase.clone();
        let scan_found = store_ref.scan_items_found;
        let scan_path = store_ref.scan_current_path.clone();
        let count = projects.len();
        let searching = !self.search_query.trim().is_empty();
        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("agent-view")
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
                    .flex()
                    .flex_col()
                    .gap(space::x4())
                    .child(ui::page_header(
                        i18n.agent_page_title(),
                        (total > 0).then(|| {
                            if searching {
                                i18n.agent_projects_found(count, total)
                            } else {
                                i18n.agent_projects_total(total)
                            }
                        }),
                    ))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap(space::x4())
                            .child(div().w(px(280.)).child(ui::search_field(&search_input)))
                            .child(
                                ui::action_button(
                                    "agent-scan",
                                    if scanning {
                                        i18n.scanning_ellipsis()
                                    } else {
                                        i18n.scan_agent_projects()
                                    },
                                    Some(ui::ACTION_SCAN),
                                    true,
                                    cx,
                                )
                                .disabled(scanning)
                                .on_click({
                                    let store = store.clone();
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| s.start_scan(cx));
                                    }
                                }),
                            ),
                    ),
            )
            .child(ui::list_body(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .px(space::x6())
                    .pb(space::x6())
                    .when(total == 0 && scanning, |this| {
                        this.flex()
                            .items_center()
                            .justify_center()
                            .child(ui::empty_state_loading(
                                i18n.agent_empty_scanning_title(),
                                i18n.scan_progress_detail(
                                    &scan_phase,
                                    scan_found,
                                    0,
                                    scan_path.as_deref(),
                                ),
                            ))
                    })
                    .when(total == 0 && !scanning, |this| {
                        let (title, hint) = if has_report {
                            (
                                i18n.agent_empty_after_scan_title(),
                                i18n.agent_empty_after_scan_hint(roots_scanned),
                            )
                        } else {
                            (
                                i18n.agent_empty_title(),
                                i18n.agent_empty_hint().to_string(),
                            )
                        };
                        this.flex()
                            .items_center()
                            .justify_center()
                            .child(ui::empty_state_hint(ui::EMPTY_AGENT, title, hint))
                    })
                    .when(total > 0 && count == 0, |this| {
                        this.flex().items_center().justify_center().child(
                            div()
                                .text_size(crate::theme::font_body())
                                .text_color(colors::text_muted())
                                .child(i18n.no_matching_projects()),
                        )
                    })
                    .when(count > 0, |this| {
                        let projects = projects.clone();
                        this.child(ui::uniform_list_pane(
                            "agent-rows",
                            count,
                            scroll_handle,
                            cx,
                            move |this, visible_range, _window, _cx| {
                                visible_range
                                    .filter_map(|ix| {
                                        projects.get(ix).map(|project| {
                                            this.render_row(
                                                project,
                                                &i18n,
                                                lang,
                                                store.clone(),
                                                scanning,
                                            )
                                        })
                                    })
                                    .collect()
                            },
                        ))
                    }),
            ))
    }
}

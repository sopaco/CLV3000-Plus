use crate::app::state::AppStore;
use crate::prelude::*;
use crate::theme::{colors, corner_sm, space};
use clv_core::{AppSettings, format_scan_paths};

pub struct OnboardingView {
    store: Entity<AppStore>,
    step: u8,
    expert: bool,
    custom_paths: Vec<std::path::PathBuf>,
}

impl OnboardingView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            step: 0,
            expert: false,
            custom_paths: Vec::new(),
        }
    }
}

impl Render for OnboardingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode_focus = [
            ui::focus_id(window, cx, "mode-simple"),
            ui::focus_id(window, cx, "mode-expert"),
        ];
        let store = self.store.clone();
        let i18n = self.store.read(cx).i18n();
        let step = self.step;
        let expert = self.expert;
        let paths_preview = if self.custom_paths.is_empty() {
            i18n.default_scan_dirs().to_string()
        } else {
            format_scan_paths(&self.custom_paths)
        };

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .overflow_hidden()
            .p(space::x6())
            .child(ui::glow_orb_public(200., colors::accent_cyan(), 40., 60.))
            .child(
                ui::glass_card()
                    .w_full()
                    .max_w(px(580.))
                    .p(space::x8())
                    .flex()
                    .flex_col()
                    .gap(space::x6())
                    .child(
                        h_flex()
                            .gap(space::x4())
                            .items_center()
                            .child(ui::brand_logo(56.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(space::x1())
                                    .child(
                                        div()
                                            .text_size(crate::theme::font_display())
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(colors::text_primary())
                                            .child(i18n.welcome_title()),
                                    )
                                    .child(
                                        div()
                                            .text_size(crate::theme::font_body())
                                            .text_color(colors::text_secondary())
                                            .child(i18n.welcome_subtitle()),
                                    ),
                            ),
                    )
                    .child(h_flex().gap(space::x2()).children((0..3).map(|i| {
                        div()
                            .flex_1()
                            .h(px(4.))
                            .rounded(corner_sm())
                            .bg(if i <= step {
                                colors::accent_cyan()
                            } else {
                                colors::border()
                            })
                    })))
                    .child(if step == 0 {
                        v_flex()
                            .gap(space::x3())
                            .child(feature_line(i18n.onboard_feature_1()))
                            .child(feature_line(i18n.onboard_feature_2()))
                            .child(feature_line(i18n.onboard_feature_3()))
                            .into_any_element()
                    } else if step == 1 {
                        v_flex()
                            .gap(space::x4())
                            .child(
                                div()
                                    .text_size(crate::theme::font_body())
                                    .text_color(colors::text_secondary())
                                    .child(i18n.choose_mode()),
                            )
                            .child(mode_option(
                                "mode-simple",
                                i18n.simple_mode_title(),
                                i18n.simple_mode_desc(),
                                !expert,
                                &mode_focus[0],
                                cx,
                                |this, _, _, cx| {
                                    this.expert = false;
                                    cx.notify();
                                },
                            ))
                            .child(mode_option(
                                "mode-expert",
                                i18n.expert_mode_onboard_title(),
                                i18n.expert_mode_onboard_desc(),
                                expert,
                                &mode_focus[1],
                                cx,
                                |this, _, _, cx| {
                                    this.expert = true;
                                    cx.notify();
                                },
                            ))
                            .into_any_element()
                    } else {
                        v_flex()
                            .gap(space::x3())
                            .child(
                                div()
                                    .text_size(crate::theme::font_body())
                                    .text_color(colors::text_secondary())
                                    .child(i18n.scan_dirs_intro()),
                            )
                            .child(
                                div()
                                    .text_size(crate::theme::font_body())
                                    .text_color(colors::text_muted())
                                    .child(i18n.onboard_custom_paths_hint()),
                            )
                            .child(
                                ui::soft_card()
                                    .p(space::x4())
                                    .text_size(crate::theme::font_body())
                                    .text_color(colors::text_primary())
                                    .child(paths_preview),
                            )
                            .child(
                                h_flex().gap(space::x2()).child(
                                    ui::action_button(
                                        "onboard-add-folders",
                                        i18n.add_scan_folders(),
                                        Some(crate::ui::ACTION_OPEN_FOLDER),
                                        false,
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            let title = this
                                                .store
                                                .read(cx)
                                                .i18n()
                                                .pick_folders_title()
                                                .to_string();
                                            cx.spawn(async move |weak, cx| {
                                                let picked = cx
                                                    .background_spawn(async move {
                                                        clv_platform::pick_folders(&title)
                                                    })
                                                    .await;
                                                if picked.is_empty() {
                                                    return;
                                                }
                                                weak.update(cx, |view, cx| {
                                                    for path in picked {
                                                        if !view
                                                            .custom_paths
                                                            .iter()
                                                            .any(|p| p == &path)
                                                        {
                                                            view.custom_paths.push(path);
                                                        }
                                                    }
                                                    cx.notify();
                                                })
                                                .ok();
                                            })
                                            .detach();
                                        },
                                    )),
                                ),
                            )
                            .into_any_element()
                    })
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                ui::action_button("onboard-back", i18n.back(), None, false, cx)
                                    .disabled(step == 0)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.step > 0 {
                                            this.step -= 1;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(if step < 2 {
                                ui::scan_cta_button("onboard-next", i18n.next(), false, cx)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step += 1;
                                        cx.notify();
                                    }))
                                    .into_any_element()
                            } else {
                                ui::scan_cta_button(
                                    "onboard-finish",
                                    i18n.start_health_scan(),
                                    false,
                                    cx,
                                )
                                .on_click({
                                    let store = store.clone();
                                    let paths = self.custom_paths.clone();
                                    move |_, _, cx| {
                                        let scan_paths = if paths.is_empty() {
                                            AppSettings::default().scan_paths
                                        } else {
                                            paths.clone()
                                        };
                                        store.update(cx, |s, cx| {
                                            s.finish_onboarding(expert, scan_paths, cx);
                                            s.start_scan(cx);
                                        });
                                    }
                                })
                                .into_any_element()
                            }),
                    ),
            )
    }
}

fn feature_line(text: &str) -> Div {
    h_flex()
        .gap(space::x3())
        .items_center()
        .child(
            div()
                .size(px(8.))
                .rounded(corner_sm())
                .bg(colors::accent_cyan()),
        )
        .child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_secondary())
                .child(text.to_string()),
        )
}

fn mode_option(
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    selected: bool,
    focus: &gpui_kit::FocusHandle,
    cx: &mut Context<OnboardingView>,
    on_click: impl Fn(
        &mut OnboardingView,
        &gpui_kit::ClickEvent,
        &mut Window,
        &mut Context<OnboardingView>,
    ) + 'static,
) -> impl IntoElement {
    ui::soft_card()
        .p(space::x4())
        .border_1()
        .border_color(if selected {
            colors::accent_cyan()
        } else {
            colors::glass_border()
        })
        .when(selected, |el| el.bg(colors::accent_blue_bg()))
        .cursor_pointer()
        .id(id)
        .track_focus(focus)
        .focus(|s| s.border_color(colors::accent_cyan()))
        .on_click(cx.listener(on_click))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::x1())
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if selected {
                            colors::text_primary()
                        } else {
                            colors::text_secondary()
                        })
                        .child(title),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_muted())
                        .child(desc),
                ),
        )
}

//! Window shell — custom title bar aligned with CLV visual style.

use super::{state::AppPage, ClvApp};
use crate::prelude::*;
use crate::theme::colors;
use gpui_kit::{linear_color_stop, linear_gradient};
use gpui_kit::component::TitleBar;

pub struct AppShell {
    app: Entity<ClvApp>,
}

impl AppShell {
    pub fn new(app: Entity<ClvApp>, _window: &Window, _cx: &mut Context<Self>) -> Self {
        Self { app }
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.app.read(cx).current_page(cx);
        let i18n = self.app.read(cx).i18n(cx);
        let page_title = page.title(&i18n);

        // gpui-kit 0.9 renders dialog / notification / sheet layers through a
        // `WindowState` RootPlugin registered by `gpui_kit::init` and mounted
        // by `Root::new`. Mounting them here as well would draw them twice.
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors::bg_app())
            .child(
                TitleBar::new().child(
                    h_flex()
                        .w_full()
                        .h_full()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::accent_blue())
                                .child("CLV3000 Plus"),
                        )
                        .when(page != AppPage::Onboarding, |this| {
                            this.child(
                                div()
                                    .w(px(1.))
                                    .h(px(14.))
                                    .bg(colors::panel_divider()),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(colors::text_secondary())
                                    .child(page_title),
                            )
                        }),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .bg(titlebar_content_gradient())
                    .child(self.app.clone()),
            )
    }
}

fn titlebar_content_gradient() -> gpui_kit::Background {
    linear_gradient(
        180.,
        linear_color_stop(colors::bg_app(), 0.0),
        linear_color_stop(colors::gradient_titlebar_end(), 1.0),
    )
}

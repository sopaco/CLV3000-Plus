use crate::app::state::{AppPage, AppStore};
use crate::i18n::{self, I18n};
use crate::prelude::*;
use crate::theme::{colors, corner_sm, space};
use clv_platform::{StartupImpact, list_startup_items, set_startup_enabled};
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::{Subscription, UniformListScrollHandle};

const STARTUP_ROW_H: f32 = 92.;

pub struct StartupView {
    store: Entity<AppStore>,
    #[allow(dead_code)]
    _store_subscription: Subscription,
    items: Vec<clv_platform::StartupItem>,
    scroll_handle: UniformListScrollHandle,
    loaded: bool,
    last_error: Option<String>,
}

impl StartupView {
    pub fn new(store: Entity<AppStore>, cx: &mut Context<Self>) -> Self {
        let store_subscription = cx.observe(&store, |view, store, cx| {
            if store.read(cx).page == AppPage::Startup {
                view.ensure_loaded(cx);
            }
        });

        Self {
            store,
            _store_subscription: store_subscription,
            items: Vec::new(),
            scroll_handle: UniformListScrollHandle::new(),
            loaded: false,
            last_error: None,
        }
    }

    fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.loaded {
            return;
        }
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.last_error = None;
        self.reload_items(cx);
    }

    /// 重新枚举启动项，保持开关与系统真实状态一致
    fn reload_items(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let items = cx.background_spawn(async { list_startup_items() }).await;
            weak.update(cx, |view, cx| {
                view.items = items;
                view.loaded = true;
                let count = view.items.len();
                view.store.update(cx, |store, cx| {
                    store.set_startup_count(count, cx);
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle_item(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        // Keep the display name: the audit row must read like the row the user
        // just flipped, not like its registry / LaunchAgent identifier.
        let name = self
            .items
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.name.clone());
        match set_startup_enabled(id, enabled) {
            Ok(()) => {
                self.last_error = None;
                if let Some(name) = name {
                    self.store.update(cx, |store, cx| {
                        store.record_operation(
                            clv_core::OperationRecord::startup_toggle(&name, enabled),
                            cx,
                        );
                    });
                }
            }
            Err(e) => {
                tracing::warn!("startup toggle: {e}");
                self.last_error = Some(
                    self.store
                        .read(cx)
                        .i18n()
                        .startup_toggle_failed(&e.to_string()),
                );
            }
        }
        self.reload_items(cx);
    }

    fn render_row(
        &self,
        ix: usize,
        i18n: &I18n,
        lang: clv_core::Language,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(item) = self.items.get(ix) else {
            return div().h(px(STARTUP_ROW_H));
        };

        let id = item.id.clone();
        let enabled = item.enabled;
        let impact = i18n::startup_impact_label(lang, item.impact);
        let kind = i18n::startup_kind_label(lang, &item.kind);
        let description = item.description.clone();
        let name = item.name.clone();
        let confirm_name = name.clone();
        let sw_id = eid(format!("sw-{id}"));
        // Disabling writes a LaunchAgent / registry entry: ask first. Enabling
        // is harmless and stays a single click.
        let impact_color = match item.impact {
            StartupImpact::High => colors::red(),
            StartupImpact::Medium => colors::from_hex(0xf59e0b),
            StartupImpact::Low => colors::text_muted(),
        };

        // Flat table row, same shape as the analysis / cleanup / process lists.
        ui::list_row().h(px(STARTUP_ROW_H)).px(space::x4()).child(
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
                                .text_size(crate::theme::font_title())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::text_primary())
                                .truncate()
                                .child(name),
                        )
                        .child(
                            h_flex()
                                .gap(space::x2())
                                .child(
                                    div()
                                        .text_size(crate::theme::font_body())
                                        .text_color(colors::text_muted())
                                        .child(kind),
                                )
                                .child(
                                    div()
                                        .text_size(crate::theme::font_body())
                                        .px(space::x2())
                                        .py(space::hairline())
                                        .rounded(corner_sm())
                                        .bg(impact_color.opacity(0.15))
                                        .text_color(impact_color)
                                        .child(i18n.startup_impact(impact)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(crate::theme::font_meta())
                                .text_color(colors::text_secondary())
                                .truncate()
                                .child(description),
                        ),
                )
                .child(
                    Switch::new(sw_id)
                        .checked(enabled)
                        .cursor_pointer()
                        .on_click(cx.listener({
                            let id = id.clone();
                            move |this, checked, window, cx| {
                                let enabled = *checked;
                                if enabled {
                                    this.toggle_item(&id, true, cx);
                                    return;
                                }
                                let i18n = this.store.read(cx).i18n();
                                let title = i18n.startup_disable_confirm_title();
                                let body = i18n.startup_disable_confirm_body(&confirm_name);
                                let ok_text = i18n.dialog_ok();
                                let cancel_text = i18n.dialog_cancel();
                                let view_entity = cx.entity();
                                let id_ok = id.clone();
                                window.open_alert_dialog(cx, move |alert, _, _| {
                                    let id_ok = id_ok.clone();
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
                                            view_entity.update(cx, |view, cx| {
                                                view.toggle_item(&id_ok, false, cx);
                                            });
                                            true
                                        })
                                });
                            }
                        })),
                ),
        )
    }
}

impl Render for StartupView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.store.read(cx).page == AppPage::Startup && !self.loaded {
            self.ensure_loaded(cx);
        }

        let i18n = self.store.read(cx).i18n();
        let lang = self.store.read(cx).language();
        let high_impact = self
            .items
            .iter()
            .filter(|i| i.enabled && i.impact == StartupImpact::High)
            .count();
        let count = self.items.len();
        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("startup-view")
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
                                i18n.startup_page_title(),
                                Some(i18n.startup_page_subtitle(count, high_impact)),
                            ))
                            .child(
                                ui::action_button(
                                    "startup-refresh",
                                    i18n.refresh(),
                                    None,
                                    false,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.refresh(cx);
                                    },
                                )),
                            ),
                    ),
            )
            .when_some(self.last_error.clone(), |this, error| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .mx(space::x6())
                        .mb(space::x2())
                        .px(space::x4())
                        .py(space::x2())
                        .rounded(corner_sm())
                        .bg(colors::red().opacity(0.12))
                        .text_color(colors::red())
                        .text_size(crate::theme::font_body())
                        .child(error),
                )
            })
            .child(ui::list_body(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .px(space::x6())
                    .pb(space::x6())
                    .when(!self.loaded, |this| {
                        this.flex().items_center().justify_center().child(
                            div()
                                .text_size(crate::theme::font_body())
                                .text_color(colors::text_muted())
                                .child(i18n.loading_startup_items()),
                        )
                    })
                    .when(self.loaded && count == 0, |this| {
                        this.flex()
                            .items_center()
                            .justify_center()
                            .child(ui::empty_state_hint(
                                ui::EMPTY_STARTUP,
                                i18n.startup_empty_title(),
                                i18n.startup_empty_hint(),
                            ))
                    })
                    .when(self.loaded && count > 0, |this| {
                        this.child(ui::uniform_list_pane(
                            "startup-rows",
                            count,
                            scroll_handle,
                            cx,
                            move |this, visible_range, _window, cx| {
                                visible_range
                                    .map(|ix| this.render_row(ix, &i18n, lang, cx))
                                    .collect()
                            },
                        ))
                    }),
            ))
    }
}

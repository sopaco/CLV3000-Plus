use super::state::AppStore;
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, corner, space};
use gpui_kit::component::progress::Progress;

/// Isolated scan/cleanup progress chrome. Progress ticks notify this view
/// instead of `AppStore`, so the sidebar and page tree are not rebuilt at 5 Hz.
pub struct ProgressHud {
    store: Entity<AppStore>,
}

impl ProgressHud {
    pub fn new(store: Entity<AppStore>) -> Self {
        Self { store }
    }
}

impl Render for ProgressHud {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store_ref = self.store.read(cx);
        let i18n = store_ref.i18n();
        let scanning = store_ref.scanning;
        let cleaning = store_ref.cleaning;
        let scan_phase = store_ref.scan_phase.clone();
        let scan_items_found = store_ref.scan_items_found;
        let scan_bytes_found = store_ref.scan_bytes_found;
        let scan_current_path = store_ref.scan_current_path.clone();
        let cleanup_completed = store_ref.cleanup_completed;
        let cleanup_total = store_ref.cleanup_total;
        let cleanup_freed_bytes = store_ref.cleanup_freed_bytes;
        let cleanup_pending = store_ref.cleanup_soft_delete_effective;
        let cleanup_current_path = store_ref.cleanup_current_path.clone();
        // App (AIM) scan has its own state so the user can cancel / see progress
        // without the sidebar scanning flag lighting up.
        let app_scanning = store_ref.app_scanning;
        let app_scan_apps_found = store_ref.app_scan_apps_found;
        let app_scan_current_path = store_ref.app_scan_current_path.clone();
        let store = self.store.clone();

        div()
            .flex_shrink_0()
            .w_full()
            .when(scanning, |this| {
                this.child(ui::scan_progress_bar(
                    &i18n,
                    &scan_phase,
                    scan_items_found,
                    scan_bytes_found,
                    scan_current_path.as_deref(),
                    {
                        let store = store.clone();
                        move |_, _, cx| {
                            store.update(cx, |s, cx| s.cancel_scan(cx));
                        }
                    },
                    cx,
                ))
            })
            .when(app_scanning, |this| {
                this.child(app_scan_progress_bar(
                    &i18n,
                    app_scan_apps_found,
                    app_scan_current_path.as_deref(),
                    {
                        let store = store.clone();
                        move |_, _, cx| {
                            store.update(cx, |s, cx| s.cancel_app_scan(cx));
                        }
                    },
                    cx,
                ))
            })
            .when(cleaning, |this| {
                this.child(ui::cleanup_progress_bar(
                    &i18n,
                    cleanup_completed,
                    cleanup_total,
                    cleanup_freed_bytes,
                    cleanup_pending,
                    cleanup_current_path.as_deref(),
                    {
                        let store = store.clone();
                        move |_, _, cx| {
                            store.update(cx, |s, cx| s.cancel_cleanup(cx));
                        }
                    },
                    cx,
                ))
            })
    }
}

/// Inline progress for the on-demand AIM app scan. Mirrors the shared
/// `inline_progress_bar` chrome but uses app-scan wording and its own cancel
/// button wired to `cancel_app_scan`.
fn app_scan_progress_bar(
    i18n: &I18n,
    apps_found: usize,
    current_path: Option<&str>,
    on_cancel: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let accent = colors::accent_cyan();
    let pct = (apps_found.min(60) as f32 / 60.0 * 100.0).min(99.0);
    let detail = i18n.app_scan_progress_detail(apps_found, current_path);

    ui::glass_card()
        .mb(space::x4())
        .p(space::x4())
        .border_color(accent.opacity(0.35))
        .child(
            v_flex()
                .gap(space::x3())
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(space::x2())
                                .items_center()
                                .child(ui::loading_spinner(18., accent))
                                .child(
                                    div()
                                        .text_size(crate::theme::font_body())
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::text_primary())
                                        .child(i18n.app_scan_start_message()),
                                ),
                        )
                        .child(
                            ui::ghost_pill("app-scan-cancel", i18n.cancel(), false, cx)
                                .on_click(on_cancel),
                        ),
                )
                .child(
                    Progress::new(SharedString::from("app-scan-cancel-progress"))
                        .value(pct)
                        .bg(accent)
                        .h(px(8.))
                        .rounded(corner()),
                )
                .child(
                    div()
                        .text_size(crate::theme::font_body())
                        .text_color(colors::text_secondary())
                        .child(detail),
                ),
        )
}

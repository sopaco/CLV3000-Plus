pub mod hud;
pub mod shell;
pub mod state;

use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::apply_theme;
use crate::theme::{colors, space};
use crate::tray::take_scan_request;
use crate::views::{
    agent::AgentView, analysis::AnalysisView, apps::AppsView, cleanup::CleanupView,
    dashboard::DashboardView, large_files::LargeFilesView, onboarding::OnboardingView,
    privacy::PrivacyView, process::ProcessView, settings::SettingsView, startup::StartupView,
};
use clv_core::{OperationOutcome, ThemePreference, format_bytes, load_settings};
use gpui_kit::Subscription;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{WindowExt, notification::Notification};
use hud::ProgressHud;
use state::{AppPage, AppStore};

/// Opens from the sidebar brand mark. Kept as a constant so the click handler
/// stays a one-liner and the target is easy to audit.
pub(crate) const PRODUCT_SITE_URL: &str = "https://clv3000-plus.netlify.app/";

pub struct ClvApp {
    store: Entity<AppStore>,
    progress_hud: Entity<ProgressHud>,
    dashboard: Option<Entity<DashboardView>>,
    cleanup: Option<Entity<CleanupView>>,
    agent: Option<Entity<AgentView>>,
    startup: Option<Entity<StartupView>>,
    process: Option<Entity<ProcessView>>,
    large_files: Option<Entity<LargeFilesView>>,
    analysis: Option<Entity<AnalysisView>>,
    apps: Option<Entity<AppsView>>,
    privacy: Option<Entity<PrivacyView>>,
    settings: Option<Entity<SettingsView>>,
    onboarding: Option<Entity<OnboardingView>>,
    /// Keeps the OS appearance watcher alive for the app's lifetime.
    _theme_subscription: Subscription,
}

impl ClvApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = load_settings();
        let store = cx.new(|cx| AppStore::new(settings, cx));
        let progress_hud = cx.new(|_| ProgressHud::new(store.clone()));
        store.update(cx, |s, _| s.attach_progress_hud(progress_hud.clone()));

        if !store.read(cx).settings.onboarding_done {
            store.update(cx, |s, cx| {
                s.page = AppPage::Onboarding;
                cx.notify();
            });
        } else if take_scan_request() {
            store.update(cx, |s, cx| s.start_scan(cx));
        }

        let store_for_scan = store.clone();
        cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                if take_scan_request() {
                    store_for_scan.update(cx, |s, cx| s.start_scan(cx));
                }
            }
        })
        .detach();

        // Transient status-bar notices ("Settings saved", "Scan cancelled", …)
        // expire on their own. Without this they stay forever and permanently
        // hide the standing "can be freed" summary.
        let store_for_status = store.clone();
        cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                store_for_status.update(cx, |store, cx| store.tick_status_notice(cx));
            }
        })
        .detach();

        // OS appearance flips (Windows: WM_SETTINGCHANGE/ImmersiveColorSet,
        // macOS: effectiveAppearance change) land here. Only "follow system"
        // re-resolves; explicit skins stay untouched. apply_theme reads the
        // appearance live, and notifying the store re-renders every view that
        // observes it — the same propagation the settings toggle relies on.
        let theme_subscription = cx.observe_window_appearance(window, {
            let store = store.clone();
            move |_, _, cx| {
                if store.read(cx).settings.theme == ThemePreference::System {
                    apply_theme(ThemePreference::System, cx);
                    store.update(cx, |_, cx| cx.notify());
                }
            }
        });

        Self {
            store,
            progress_hud,
            dashboard: None,
            cleanup: None,
            agent: None,
            startup: None,
            process: None,
            large_files: None,
            analysis: None,
            apps: None,
            privacy: None,
            settings: None,
            onboarding: None,
            _theme_subscription: theme_subscription,
        }
    }

    fn dashboard(&mut self, cx: &mut Context<Self>) -> Entity<DashboardView> {
        if let Some(view) = &self.dashboard {
            return view.clone();
        }
        let view = cx.new(|cx| DashboardView::new(self.store.clone(), cx));
        self.dashboard = Some(view.clone());
        view
    }

    fn cleanup(&mut self, cx: &mut Context<Self>) -> Entity<CleanupView> {
        if let Some(view) = &self.cleanup {
            return view.clone();
        }
        let view = cx.new(|cx| CleanupView::new(self.store.clone(), cx));
        self.cleanup = Some(view.clone());
        view
    }

    fn agent(&mut self, cx: &mut Context<Self>) -> Entity<AgentView> {
        if let Some(view) = &self.agent {
            return view.clone();
        }
        let view = cx.new(|cx| AgentView::new(self.store.clone(), cx));
        self.agent = Some(view.clone());
        view
    }

    fn startup(&mut self, cx: &mut Context<Self>) -> Entity<StartupView> {
        if let Some(view) = &self.startup {
            return view.clone();
        }
        let view = cx.new(|cx| StartupView::new(self.store.clone(), cx));
        self.startup = Some(view.clone());
        view
    }

    fn process(&mut self, cx: &mut Context<Self>) -> Entity<ProcessView> {
        if let Some(view) = &self.process {
            return view.clone();
        }
        let view = cx.new(|cx| ProcessView::new(self.store.clone(), cx));
        self.process = Some(view.clone());
        view
    }

    fn large_files(&mut self, cx: &mut Context<Self>) -> Entity<LargeFilesView> {
        if let Some(view) = &self.large_files {
            return view.clone();
        }
        let view = cx.new(|cx| LargeFilesView::new(self.store.clone(), cx));
        self.large_files = Some(view.clone());
        view
    }

    fn analysis(&mut self, cx: &mut Context<Self>) -> Entity<AnalysisView> {
        if let Some(view) = &self.analysis {
            return view.clone();
        }
        let view = cx.new(|cx| AnalysisView::new(self.store.clone(), cx));
        self.analysis = Some(view.clone());
        view
    }

    fn apps(&mut self, cx: &mut Context<Self>) -> Entity<AppsView> {
        if let Some(view) = &self.apps {
            return view.clone();
        }
        let view = cx.new(|cx| AppsView::new(self.store.clone(), cx));
        self.apps = Some(view.clone());
        view
    }

    fn privacy(&mut self, cx: &mut Context<Self>) -> Entity<PrivacyView> {
        if let Some(view) = &self.privacy {
            return view.clone();
        }
        let view = cx.new(|cx| PrivacyView::new(self.store.clone(), cx));
        self.privacy = Some(view.clone());
        view
    }

    fn settings_view(&mut self, cx: &mut Context<Self>) -> Entity<SettingsView> {
        if let Some(view) = &self.settings {
            return view.clone();
        }
        let view = cx.new(|cx| SettingsView::new(self.store.clone(), cx));
        self.settings = Some(view.clone());
        view
    }

    fn onboarding(&mut self, cx: &mut Context<Self>) -> Entity<OnboardingView> {
        if let Some(view) = &self.onboarding {
            return view.clone();
        }
        let view = cx.new(|cx| OnboardingView::new(self.store.clone(), cx));
        self.onboarding = Some(view.clone());
        view
    }

    fn nav_icon(
        &self,
        id: &'static str,
        icon: impl Into<Icon>,
        label: &'static str,
        page: AppPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.store.read(cx).page == page;
        let store = self.store.clone();
        ui::nav_icon(id, icon, label, active, window, cx, move |_, _, cx| {
            store.update(cx, |s, cx| {
                s.set_page(page, cx);
            });
        })
    }

    pub fn current_page(&self, cx: &App) -> AppPage {
        self.store.read(cx).page
    }

    /// Strong handle to the app store, for registering global action
    /// handlers that outlive any single view.
    pub fn store_entity(&self) -> Entity<AppStore> {
        self.store.clone()
    }

    pub fn i18n(&self, cx: &App) -> I18n {
        self.store.read(cx).i18n()
    }

    fn render_page(&mut self, page: AppPage, cx: &mut Context<Self>) -> impl IntoElement {
        match page {
            AppPage::Dashboard => self.dashboard(cx).into_any_element(),
            AppPage::Cleanup => self.cleanup(cx).into_any_element(),
            AppPage::Agent => self.agent(cx).into_any_element(),
            AppPage::Startup => self.startup(cx).into_any_element(),
            AppPage::Process => self.process(cx).into_any_element(),
            AppPage::LargeFiles => self.large_files(cx).into_any_element(),
            AppPage::Analysis => self.analysis(cx).into_any_element(),
            AppPage::Privacy => self.privacy(cx).into_any_element(),
            AppPage::Apps => self.apps(cx).into_any_element(),
            AppPage::Settings => self.settings_view(cx).into_any_element(),
            AppPage::Onboarding => self.onboarding(cx).into_any_element(),
        }
    }
}

impl Render for ClvApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Push pending cleanup completion notification before any store borrow.
        if let Some(msg) = self.store.read(cx).pending_cleanup_notification.clone() {
            let outcome = self.store.read(cx).pending_cleanup_outcome;
            let title = self.store.read(cx).i18n().cleanup_toast_title(outcome);
            self.store.update(cx, |store, _| {
                store.pending_cleanup_notification = None;
                store.pending_cleanup_outcome = OperationOutcome::Completed;
            });
            // The title and the colour both follow the run's verdict, so a
            // failed or stopped run can never wear the green "complete" toast.
            let toast = match outcome {
                OperationOutcome::Failed => Notification::error(msg),
                OperationOutcome::Cancelled
                | OperationOutcome::Partial
                | OperationOutcome::Skipped => Notification::warning(msg),
                _ => Notification::success(msg),
            };
            window.push_notification(toast.title(title), cx);
        }

        let page = self.store.read(cx).page;
        let i18n = self.store.read(cx).i18n();

        // Privacy runs persist their own history record and report back through
        // the store; the toast wording is privacy's, never "cleanup complete".
        if let Some(msg) = self.store.read(cx).pending_privacy_notification.clone() {
            let outcome = self.store.read(cx).pending_privacy_outcome;
            let title = self.store.read(cx).i18n().privacy_toast_title(outcome);
            self.store.update(cx, |store, _| {
                store.pending_privacy_notification = None;
                store.pending_privacy_outcome = OperationOutcome::Completed;
            });
            let toast = match outcome {
                OperationOutcome::Failed => Notification::error(msg),
                OperationOutcome::Cancelled
                | OperationOutcome::Partial
                | OperationOutcome::Skipped => Notification::warning(msg),
                _ => Notification::success(msg),
            };
            window.push_notification(toast.title(title), cx);
        }

        if page == AppPage::Onboarding {
            return div()
                .size_full()
                .bg(ui::hero_gradient_alt())
                .child(self.onboarding(cx));
        }

        div()
            .size_full()
            .flex()
            .bg(colors::bg_app())
            .text_color(colors::text_primary())
            .child(
                // Vertical icon sidebar — antivirus style
                div()
                    .w(px(88.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .bg(ui::sidebar_gradient())
                    .border_r_1()
                    .border_color(colors::panel_divider())
                    .child(ui::sidebar_logo(window, cx, move |_, _, _| {
                        let _ = open::that(PRODUCT_SITE_URL);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .min_h_0()
                            // The nav column can exceed short windows (logo
                            // 88 + 7×86 + settings 98 ≈ 700px+); let it scroll
                            // instead of clipping. Matches the hover-only
                            // scrollbar mode used elsewhere.
                            .overflow_y_scrollbar()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(space::hairline())
                            .pt(space::x1())
                            .child(self.nav_icon(
                                "nav-home",
                                ui::NAV_HOME,
                                i18n.nav_home(),
                                AppPage::Dashboard,
                                window,
                                cx,
                            ))
                            .child(self.nav_icon(
                                "nav-clean",
                                ui::nav_cleanup_icon(),
                                i18n.nav_cleanup(),
                                AppPage::Cleanup,
                                window,
                                cx,
                            ))
                            .child(self.nav_icon(
                                "nav-agent",
                                ui::NAV_AGENT,
                                i18n.nav_agent(),
                                AppPage::Agent,
                                window,
                                cx,
                            ))
                            .child(self.nav_icon(
                                "nav-large-files",
                                ui::NAV_LARGE_FILES,
                                i18n.nav_large_files(),
                                AppPage::LargeFiles,
                                window,
                                cx,
                            ))
                            .child(self.nav_icon(
                                "nav-analysis",
                                ui::NAV_ANALYSIS,
                                i18n.nav_analysis(),
                                AppPage::Analysis,
                                window,
                                cx,
                            ))
                            .child(self.nav_icon(
                                "nav-privacy",
                                ui::NAV_PRIVACY,
                                i18n.nav_privacy(),
                                AppPage::Privacy,
                                window,
                                cx,
                            ))
                            // App bundles and login items are only enumerated
                            // on macOS/Windows; Linux has no backend for them.
                            .when(cfg!(any(target_os = "macos", target_os = "windows")), |this| {
                                this.child(self.nav_icon(
                                    "nav-apps",
                                    ui::NAV_APPS,
                                    i18n.nav_apps(),
                                    AppPage::Apps,
                                    window,
                                    cx,
                                ))
                            })
                            // Cleanup tools above; system tools below. The
                            // divider makes the two groups legible without
                            // adding another level of navigation.
                            .child(div().w(px(28.)).h(px(1.)).bg(colors::panel_divider()))
                            .when(cfg!(any(target_os = "macos", target_os = "windows")), |this| {
                                this.child(self.nav_icon(
                                    "nav-startup",
                                    ui::NAV_STARTUP,
                                    i18n.nav_startup(),
                                    AppPage::Startup,
                                    window,
                                    cx,
                                ))
                            })
                            .child(self.nav_icon(
                                "nav-process",
                                ui::NAV_PROCESS,
                                i18n.nav_process(),
                                AppPage::Process,
                                window,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .pb(space::x2())
                            .child(self.nav_icon(
                                "nav-settings",
                                ui::NAV_SETTINGS,
                                i18n.nav_settings(),
                                AppPage::Settings,
                                window,
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(ui::content_gradient())
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .p(space::page())
                            .child(self.progress_hud.clone())
                            .child(ui::page_transition(
                                page.transition_key(),
                                self.render_page(page, cx),
                            )),
                    )
                    .child(self.render_status_bar(cx)),
            )
    }
}

impl ClvApp {
    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let i18n = store.i18n();
        let scanning = store.scanning;
        let cleaning = store.cleaning;
        let status = if cleaning {
            i18n.status_cleaning().to_string()
        } else if scanning {
            i18n.status_scanning().to_string()
        } else if let Some(msg) = &store.status_message {
            msg.clone()
        } else if let Some(report) = &store.last_report {
            i18n.status_protected(
                &format_bytes(report.safe_reclaimable()),
                report.safe_item_count(),
                &format_bytes(report.caution_reclaimable()),
                report.caution_item_count(),
            )
        } else {
            i18n.status_idle().to_string()
        };

        h_flex()
            .w_full()
            .min_h(px(32.))
            .px(space::x4())
            .py(space::x2())
            .items_center()
            .gap(space::x2())
            .flex_shrink_0()
            .border_t_1()
            .border_color(colors::border())
            .bg(colors::status_bar_bg())
            .child({
                let text = div()
                    .id("status-text")
                    .text_size(crate::theme::font_meta())
                    .text_color(colors::text_muted())
                    .child(status);
                // A stalled macOS scan is almost always a missing Full Disk
                // Access grant. The sentence is long and only matters in that
                // case, so it lives in a tooltip instead of the status line.
                match (scanning, i18n.scan_permission_hint()) {
                    (true, Some(hint)) => {
                        text.tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
                    }
                    _ => text,
                }
            })
    }
}

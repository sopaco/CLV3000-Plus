use crate::app::state::AppStore;
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{ThemePalette, appearance_is_dark, apply_theme, colors, space};
use clv_core::{
    ExcludeScope, LanguagePreference, ThemePreference, diagnostics_dir, format_scan_paths,
    normalize_excludes, parse_custom_rules, parse_scan_paths, resolve_theme, save_settings,
};
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::{Stateful, Subscription, Window};

/// Settings are grouped into tabs so the page does not read as one long
/// undifferentiated list. The tab is view-local UI state: it is intentionally
/// not persisted, so a restarted app always opens on General.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Scan,
    Rules,
    Advanced,
    About,
}

impl SettingsTab {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Scan,
        Self::Rules,
        Self::Advanced,
        Self::About,
    ];

    fn label(self, i18n: &I18n) -> &'static str {
        match self {
            Self::General => i18n.settings_tab_general(),
            Self::Scan => i18n.settings_tab_scan(),
            Self::Rules => i18n.settings_tab_rules(),
            Self::Advanced => i18n.settings_tab_advanced(),
            Self::About => i18n.settings_tab_about(),
        }
    }
}

pub struct SettingsView {
    store: Entity<AppStore>,
    active_tab: SettingsTab,
    scan_paths_input: Option<Entity<TextareaState>>,
    _scan_paths_subscription: Option<Subscription>,
    custom_rules_input: Option<Entity<TextareaState>>,
    disabled_rules_input: Option<Entity<TextareaState>>,
    soft_delete_days_input: Option<Entity<InputState>>,
    scan_budget_ms_input: Option<Entity<InputState>>,
    max_scan_depth_input: Option<Entity<InputState>>,
    large_file_threshold_input: Option<Entity<InputState>>,
    large_file_max_count_input: Option<Entity<InputState>>,
    _extra_subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            active_tab: SettingsTab::General,
            scan_paths_input: None,
            _scan_paths_subscription: None,
            custom_rules_input: None,
            disabled_rules_input: None,
            soft_delete_days_input: None,
            scan_budget_ms_input: None,
            max_scan_depth_input: None,
            large_file_threshold_input: None,
            large_file_max_count_input: None,
            _extra_subscriptions: Vec::new(),
        }
    }

    fn ensure_scan_paths_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        initial: String,
        placeholder: &'static str,
    ) -> Entity<TextareaState> {
        if let Some(input) = &self.scan_paths_input {
            return input.clone();
        }

        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(initial)
                .placeholder(placeholder)
        });
        let subscription = cx.subscribe(&input, |_view, _input, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self._scan_paths_subscription = Some(subscription);
        self.scan_paths_input = Some(input.clone());
        input
    }
}

/// Horizontal tab strip. Each tab carries a stable id so GPUI can reuse the
/// element across renders without remounting the input entities below it.
fn tab_strip(active: SettingsTab, i18n: &I18n, cx: &mut Context<SettingsView>) -> Div {
    let mut row = h_flex().gap(space::x1()).flex_wrap();
    for tab in SettingsTab::ALL {
        let selected = tab == active;
        let id = SharedString::from(format!("settings-tab-{tab:?}"));
        let label = tab.label(i18n);
        row = row.child(
            Button::new(id)
                .label(label)
                .when(selected, |b| b.primary())
                .on_click(cx.listener(move |view, _, _, cx| {
                    if view.active_tab != tab {
                        view.active_tab = tab;
                        cx.notify();
                    }
                })),
        );
    }
    div().w_full().child(row)
}

/// Lazily create a multi-line `TextareaState`, caching its subscription so a
/// language switch / typed character still refreshes this view.
fn ensure_textarea(
    slot: &mut Option<Entity<TextareaState>>,
    subs: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
    initial: String,
    placeholder: &'static str,
) -> Entity<TextareaState> {
    if let Some(input) = slot {
        return input.clone();
    }
    let input = cx.new(|cx| {
        TextareaState::new(window, cx)
            .default_value(initial)
            .placeholder(placeholder)
    });
    let subscription = cx.subscribe(&input, |_view, _input, event, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    });
    subs.push(subscription);
    *slot = Some(input.clone());
    input
}

/// Lazily create a single-line numeric `InputState` seeded with its current
/// value. Read back (and clamped) by the "save advanced settings" handler.
fn ensure_number_input(
    slot: &mut Option<Entity<InputState>>,
    subs: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
    initial: String,
) -> Entity<InputState> {
    if let Some(input) = slot {
        return input.clone();
    }
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
    let subscription = cx.subscribe(&input, |_view, _input, event, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    });
    subs.push(subscription);
    *slot = Some(input.clone());
    input
}

/// Label + description + single-line numeric input in one compact row.
fn number_setting_row(label: &'static str, desc: &'static str, input: &Entity<InputState>) -> Div {
    div().w_full().flex().flex_col().gap(space::x1()).child(
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap(space::x4())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(space::hairline())
                    .child(
                        div()
                            .text_size(crate::theme::font_body())
                            .text_color(colors::text_primary())
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(crate::theme::font_body())
                            .text_color(colors::text_muted())
                            .child(desc),
                    ),
            )
            .child(
                div()
                    .w(px(120.))
                    .flex_shrink_0()
                    .child(ui::std_input(Input::new(input))),
            ),
    )
}

/// A card holding a translated title, description and a multi-line editor.
fn textarea_card(title: &'static str, desc: &'static str, input: &Entity<TextareaState>) -> Div {
    ui::card()
        .p(space::x5())
        .flex()
        .flex_col()
        .gap(space::x3())
        .min_w_0()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors::text_primary())
                .child(title),
        )
        .child(
            div()
                .text_size(crate::theme::font_body())
                .text_color(colors::text_secondary())
                .child(desc),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .h(px(96.))
                .overflow_hidden()
                .child(Textarea::new(input).h_full().w_full()),
        )
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.store.read(cx).settings.clone();
        let i18n = I18n::from_settings(&settings);
        let paths_text = format_scan_paths(&settings.scan_paths);
        let scan_paths_input =
            self.ensure_scan_paths_input(window, cx, paths_text, i18n.scan_paths_placeholder());
        let custom_rules_text = settings
            .custom_rules
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let disabled_rules_text = settings.disabled_rule_ids.join("\n");
        // Each call borrows disjoint fields of `self`, so the free helpers can
        // be chained without tripping the borrow checker.
        let custom_rules_input = ensure_textarea(
            &mut self.custom_rules_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            custom_rules_text,
            i18n.settings_custom_rules_placeholder(),
        );
        let disabled_rules_input = ensure_textarea(
            &mut self.disabled_rules_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            disabled_rules_text,
            i18n.settings_disabled_rules_placeholder(),
        );
        let soft_delete_days_input = ensure_number_input(
            &mut self.soft_delete_days_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            settings.soft_delete_days.to_string(),
        );
        let scan_budget_ms_input = ensure_number_input(
            &mut self.scan_budget_ms_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            settings.scan_budget_ms.to_string(),
        );
        let max_scan_depth_input = ensure_number_input(
            &mut self.max_scan_depth_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            settings.max_scan_depth.to_string(),
        );
        let large_file_threshold_input = ensure_number_input(
            &mut self.large_file_threshold_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            settings.large_file_threshold_mb.to_string(),
        );
        let large_file_max_count_input = ensure_number_input(
            &mut self.large_file_max_count_input,
            &mut self._extra_subscriptions,
            window,
            cx,
            settings.large_file_max_count.to_string(),
        );
        let store = self.store.clone();

        // Per-line remove buttons for the committed scan roots. Dropping the
        // cached textarea on click makes it rebuild from the new settings.
        let mut path_rows: Vec<Div> = Vec::new();
        for (index, path) in settings.scan_paths.iter().enumerate() {
            let store = store.clone();
            path_rows.push(
                h_flex()
                    .gap(space::x2())
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(crate::theme::font_body())
                            .text_color(colors::text_secondary())
                            .truncate()
                            .child(path.display().to_string()),
                    )
                    .child(
                        ui::std_button(
                            Button::new(SharedString::from(format!("scan-path-del-{index}")))
                                .label(i18n.settings_scan_paths_delete_line()),
                        )
                        .on_click(cx.listener({
                            let store = store.clone();
                            move |view, _, _, cx| {
                                view.scan_paths_input = None;
                                view._scan_paths_subscription = None;
                                store.update(cx, |s, cx| {
                                    s.update_settings(
                                        |settings| {
                                            if index < settings.scan_paths.len() {
                                                settings.scan_paths.remove(index);
                                            }
                                        },
                                        cx,
                                    );
                                });
                            }
                        })),
                    ),
            );
        }

        // One flat row per excluded directory: the path, one toggle per scope,
        // and a remove action. A scope chip that is off simply stops protecting
        // that feature; with all three off `normalize_excludes` drops the row.
        let scope_labels = [
            (ExcludeScope::Cleanup, i18n.settings_exclude_scope_cleanup()),
            (
                ExcludeScope::LargeFiles,
                i18n.settings_exclude_scope_large_files(),
            ),
            (
                ExcludeScope::Analysis,
                i18n.settings_exclude_scope_analysis(),
            ),
        ];
        let mut exclude_rows: Vec<Div> = Vec::new();
        for (index, entry) in settings.exclude_paths.iter().enumerate() {
            let mut chips = h_flex().gap(space::x1()).flex_shrink_0();
            for (scope, label) in scope_labels {
                let store = store.clone();
                let active = entry.covers(scope);
                let pill = ui::ghost_pill(
                    SharedString::from(format!("exclude-{index}-{scope:?}")),
                    label,
                    active,
                    cx,
                );
                // An off chip would otherwise be bare text and read as a static
                // label rather than a switch. Only this row adds the hairline;
                // `ghost_pill` is shared and must keep its chrome-free look
                // everywhere else.
                let pill = if active {
                    pill
                } else {
                    pill.border_1().border_color(colors::border())
                };
                chips = chips.child(pill.on_click(cx.listener({
                    let store = store.clone();
                    move |_view, _, _, cx| {
                        store.update(cx, |s, cx| {
                            s.update_settings(
                                |settings| {
                                    if let Some(entry) = settings.exclude_paths.get_mut(index) {
                                        entry.toggle(scope);
                                    }
                                    settings.exclude_paths = normalize_excludes(std::mem::take(
                                        &mut settings.exclude_paths,
                                    ));
                                },
                                cx,
                            );
                        });
                    }
                })));
            }
            let store_for_remove = store.clone();
            exclude_rows.push(
                h_flex()
                    .py(space::x2())
                    .gap(space::x3())
                    .items_center()
                    .w_full()
                    .min_w_0()
                    .border_b_1()
                    .border_color(colors::border())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(crate::theme::font_body())
                            .text_color(colors::text_secondary())
                            .child(entry.path.display().to_string()),
                    )
                    .child(chips)
                    .child(
                        ui::danger_row(
                            SharedString::from(format!("exclude-remove-{index}")),
                            i18n.settings_exclude_remove(),
                        )
                        .on_click(cx.listener(move |_view, _, _, cx| {
                            store_for_remove.update(cx, |s, cx| {
                                s.update_settings(
                                    |settings| {
                                        if index < settings.exclude_paths.len() {
                                            settings.exclude_paths.remove(index);
                                        }
                                    },
                                    cx,
                                );
                            });
                        })),
                    ),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(ui::scroll_y(
                div()
                    .p(space::x6())
                    .flex()
                    .flex_col()
                    .gap(space::x5())
                    .child(ui::page_header(i18n.settings_title(), None::<SharedString>))
                    .child(tab_strip(self.active_tab, &i18n, cx))
                    .when(self.active_tab == SettingsTab::General, |this| {
                        this.child(theme_selector(
                            &i18n,
                            settings.theme,
                            store.clone(),
                            window,
                            cx,
                        ))
                        .child(language_selector(
                            &i18n,
                            settings.language,
                            store.clone(),
                            cx,
                        ))
                    })
                    .when(self.active_tab == SettingsTab::General, |this| {
                        this.child(ui::setting_row(
                            i18n.expert_mode_label(),
                            i18n.expert_mode_desc(),
                            Switch::new("expert-mode")
                                .checked(settings.expert_mode)
                                .cursor_pointer()
                                .on_click({
                                    let store = store.clone();
                                    move |checked, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.settings.expert_mode = *checked;
                                            let _ = save_settings(&s.settings);
                                            cx.notify();
                                        });
                                    }
                                }),
                        ))
                        .child(ui::setting_row(
                            i18n.soft_delete_label(),
                            i18n.soft_delete_desc(settings.soft_delete_days).as_str(),
                            Switch::new("soft-delete")
                                .checked(settings.soft_delete)
                                .cursor_pointer()
                                .on_click({
                                    let store = store.clone();
                                    move |checked, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.settings.soft_delete = *checked;
                                            let _ = save_settings(&s.settings);
                                            cx.notify();
                                        });
                                    }
                                }),
                        ))
                        .child(ui::setting_row(
                            i18n.agent_heuristics_label(),
                            i18n.agent_heuristics_desc(),
                            Switch::new("agent-heuristics")
                                .checked(settings.include_agent_heuristics)
                                .cursor_pointer()
                                .on_click({
                                    let store = store.clone();
                                    move |checked, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.settings.include_agent_heuristics = *checked;
                                            let _ = save_settings(&s.settings);
                                            cx.notify();
                                        });
                                    }
                                }),
                        ))
                        .child(ui::setting_row(
                            i18n.weekly_checkup_label(),
                            i18n.weekly_checkup_desc(),
                            Switch::new("weekly-checkup")
                                .checked(settings.auto_scan_weekly)
                                .cursor_pointer()
                                .on_click({
                                    let store = store.clone();
                                    move |checked, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.set_auto_scan_weekly(*checked, cx);
                                        });
                                    }
                                }),
                        ))
                        // Self-startup is backed by the registry / LaunchAgents;
                        // Linux has no implementation yet, so the row is hidden
                        // instead of offering a switch that always fails.
                        .when(cfg!(any(target_os = "macos", target_os = "windows")), |this| {
                            this.child(ui::setting_row(
                                i18n.self_startup_label(),
                                i18n.self_startup_desc(),
                                Switch::new("self-startup")
                                    .checked(clv_platform::self_startup_enabled())
                                    .cursor_pointer()
                                    .on_click({
                                        let store = store.clone();
                                        let i18n_error = i18n;
                                        move |checked, window, cx| {
                                            // 注册表/LaunchAgent 是唯一事实来源：
                                            // 开关状态每次渲染时回读系统真实状态。
                                            if let Err(e) = clv_platform::set_self_startup(*checked)
                                            {
                                                tracing::warn!("self startup toggle: {e}");
                                                window.push_notification(
                                                    Notification::error(
                                                        i18n_error
                                                            .self_startup_failed(&e.to_string()),
                                                    ),
                                                    cx,
                                                );
                                            }
                                            store.update(cx, |_, cx| cx.notify());
                                        }
                                    }),
                            ))
                        })
                    })
                    .when(self.active_tab == SettingsTab::Scan, |this| {
                        this.child(
                            ui::card()
                                .p(space::x5())
                                .flex()
                                .flex_col()
                                .gap(space::x3())
                                .min_w_0()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors::text_primary())
                                        .child(i18n.scan_paths_title()),
                                )
                                .child(
                                    div()
                                        .text_size(crate::theme::font_body())
                                        .text_color(colors::text_secondary())
                                        .child(i18n.scan_paths_desc()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .h(px(160.))
                                        .overflow_hidden()
                                        .child(Textarea::new(&scan_paths_input).h_full().w_full()),
                                )
                                .child(
                                    h_flex()
                                        .gap(space::x2())
                                        .flex_wrap()
                                        .child(ui::std_button(
                                            Button::new("save-scan-paths")
                                                .label(i18n.save_scan_paths())
                                                .on_click({
                                                    let store = store.clone();
                                                    let scan_paths_input = scan_paths_input.clone();
                                                    move |_, _, cx| {
                                                        let text = scan_paths_input
                                                            .read(cx)
                                                            .value()
                                                            .to_string();
                                                        let paths = parse_scan_paths(&text);
                                                        // An empty list is meaningful: it disables
                                                        // all custom scan roots. `update_settings`
                                                        // persists it (and surfaces save failures).
                                                        store.update(cx, |s, cx| {
                                                            s.update_settings(
                                                                |settings| {
                                                                    settings.scan_paths = paths
                                                                },
                                                                cx,
                                                            );
                                                        });
                                                    }
                                                }),
                                        ))
                                        .child(ui::std_button(
                                            Button::new("browse-scan-paths")
                                                .label(i18n.add_scan_folders())
                                                .on_click({
                                                    let store = store.clone();
                                                    move |_, _, cx| {
                                                        store.update(cx, |s, cx| {
                                                            s.pick_scan_folders(cx);
                                                        });
                                                    }
                                                }),
                                        ))
                                        .child(
                                            ui::danger_button(
                                                "clear-scan-paths",
                                                i18n.settings_scan_paths_clear(),
                                            )
                                            .on_click(
                                                cx.listener({
                                                    let store = store.clone();
                                                    move |_view, _, window, cx| {
                                                        let title = i18n
                                                        .settings_scan_paths_clear_confirm_title();
                                                        let body = i18n
                                                            .settings_scan_paths_clear_confirm_body(
                                                            );
                                                        let ok_text = i18n.dialog_ok();
                                                        let cancel_text = i18n.dialog_cancel();
                                                        let view_entity = cx.entity();
                                                        let store_ok = store.clone();
                                                        window.open_alert_dialog(
                                                            cx,
                                                            move |alert, _, _| {
                                                                let view_entity =
                                                                    view_entity.clone();
                                                                let store_ok = store_ok.clone();
                                                                alert
                                                                    .title(title)
                                                                    .child(body)
                                                                    .button_props(
                                                                        DialogButtonProps::default(
                                                                        )
                                                                        .ok_variant(
                                                                            ButtonVariant::Danger,
                                                                        )
                                                                        .ok_text(ok_text)
                                                                        .cancel_text(cancel_text)
                                                                        .show_cancel(true),
                                                                    )
                                                                    .on_ok(move |_, _, cx| {
                                                                        store_ok.update(
                                                                            cx,
                                                                            |s, cx| {
                                                                                s.update_settings(
                                                                                    |settings| {
                                                                                        settings
                                                                                    .scan_paths
                                                                                    .clear()
                                                                                    },
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        );
                                                                        view_entity.update(
                                                                cx,
                                                                |view: &mut SettingsView, cx| {
                                                                    view.scan_paths_input = None;
                                                                    view._scan_paths_subscription =
                                                                        None;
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
                                        )
                                        .child(
                                            div()
                                                .text_size(crate::theme::font_body())
                                                .text_color(colors::text_muted())
                                                .child(i18n.scan_paths_hint()),
                                        ),
                                )
                                .children(path_rows)
                                // Neutral explanatory hint, only relevant when the
                                // list is actually empty. It used to render in
                                // warning orange at all times, which made a normal
                                // state look like an error.
                                .when(settings.scan_paths.is_empty(), |card: Div| {
                                    card.child(
                                        div()
                                            .text_size(crate::theme::font_body())
                                            .text_color(colors::text_muted())
                                            .child(i18n.settings_scan_paths_empty_hint()),
                                    )
                                }),
                        )
                    })
                    .when(self.active_tab == SettingsTab::Rules, |this| {
                        this.child(
                            ui::card()
                                .p(space::x5())
                                .flex()
                                .flex_col()
                                .gap(space::x3())
                                .min_w_0()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors::text_primary())
                                        .child(i18n.settings_exclude_paths_title()),
                                )
                                .child(
                                    div()
                                        .text_size(crate::theme::font_body())
                                        .text_color(colors::text_secondary())
                                        .child(i18n.settings_exclude_paths_desc()),
                                )
                                .children(exclude_rows)
                                .when(settings.exclude_paths.is_empty(), |card: Div| {
                                    card.child(
                                        div()
                                            .text_size(crate::theme::font_body())
                                            .text_color(colors::text_muted())
                                            .child(i18n.settings_exclude_empty_hint()),
                                    )
                                })
                                .child(
                                    h_flex().gap(space::x2()).flex_wrap().child(ui::std_button(
                                        Button::new("settings-exclude-add")
                                            .label(i18n.settings_exclude_add())
                                            .on_click({
                                                let store = store.clone();
                                                move |_, _, cx| {
                                                    store.update(cx, |s, cx| {
                                                        s.pick_exclude_folders(cx);
                                                    });
                                                }
                                            }),
                                    )),
                                ),
                        )
                        .child(textarea_card(
                            i18n.settings_custom_rules_title(),
                            i18n.settings_custom_rules_desc(),
                            &custom_rules_input,
                        ))
                        .child(textarea_card(
                            i18n.settings_disabled_rules_title(),
                            i18n.settings_disabled_rules_desc(),
                            &disabled_rules_input,
                        ))
                    })
                    .when(self.active_tab == SettingsTab::Advanced, |this| {
                        this.child(
                            ui::card()
                                .p(space::x5())
                                .flex()
                                .flex_col()
                                .gap(space::x3())
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors::text_primary())
                                        .child(i18n.settings_advanced_title()),
                                )
                                .child(ui::setting_row_inline(
                                    i18n.settings_system_cleanup_label(),
                                    i18n.settings_system_cleanup_desc(),
                                    Switch::new("system-cleanup")
                                        .checked(settings.include_system_cleanup)
                                        .cursor_pointer()
                                        .on_click({
                                            let store = store.clone();
                                            move |checked, _, cx| {
                                                store.update(cx, |s, cx| {
                                                    s.update_settings(
                                                        |settings| {
                                                            settings.include_system_cleanup =
                                                                *checked
                                                        },
                                                        cx,
                                                    );
                                                });
                                            }
                                        }),
                                ))
                                // The Windows Installer cache does not exist on
                                // other platforms, so the row is Windows-only.
                                .when(cfg!(target_os = "windows"), |this| {
                                    this.child(ui::setting_row_inline(
                                        i18n.settings_installer_cache_label(),
                                        i18n.settings_installer_cache_desc(),
                                        Switch::new("installer-cache")
                                            .checked(settings.include_installer_cache)
                                            .cursor_pointer()
                                            .on_click({
                                                let store = store.clone();
                                                move |checked, _, cx| {
                                                    store.update(cx, |s, cx| {
                                                        s.update_settings(
                                                            |settings| {
                                                                settings.include_installer_cache =
                                                                    *checked
                                                            },
                                                            cx,
                                                        );
                                                    });
                                                }
                                            }),
                                    ))
                                })
                                .child(number_setting_row(
                                    i18n.settings_soft_delete_days_label(),
                                    i18n.settings_soft_delete_days_desc(),
                                    &soft_delete_days_input,
                                ))
                                .child(number_setting_row(
                                    i18n.settings_scan_budget_label(),
                                    i18n.settings_scan_budget_desc(),
                                    &scan_budget_ms_input,
                                ))
                                .child(number_setting_row(
                                    i18n.settings_max_depth_label(),
                                    i18n.settings_max_depth_desc(),
                                    &max_scan_depth_input,
                                ))
                                .child(number_setting_row(
                                    i18n.settings_large_file_threshold_label(),
                                    i18n.settings_large_file_threshold_desc(),
                                    &large_file_threshold_input,
                                ))
                                .child(number_setting_row(
                                    i18n.settings_large_file_max_count_label(),
                                    i18n.settings_large_file_max_count_desc(),
                                    &large_file_max_count_input,
                                )),
                        )
                        .child(
                            h_flex()
                                .gap(space::x2())
                                .flex_wrap()
                                .child(
                                    ui::std_button(
                                        Button::new("save-advanced")
                                            .label(i18n.settings_save_advanced())
                                            .primary(),
                                    )
                                    .on_click({
                                        let store = store.clone();
                                        let custom = custom_rules_input.clone();
                                        let disabled = disabled_rules_input.clone();
                                        let days = soft_delete_days_input.clone();
                                        let budget = scan_budget_ms_input.clone();
                                        let depth = max_scan_depth_input.clone();
                                        let large_threshold = large_file_threshold_input.clone();
                                        let large_count = large_file_max_count_input.clone();
                                        move |_, _, cx| {
                                            let custom_text = custom.read(cx).value().to_string();
                                            let disabled_text =
                                                disabled.read(cx).value().to_string();
                                            let days_text = days.read(cx).value().to_string();
                                            let budget_text = budget.read(cx).value().to_string();
                                            let depth_text = depth.read(cx).value().to_string();
                                            let large_threshold_text =
                                                large_threshold.read(cx).value().to_string();
                                            let large_count_text =
                                                large_count.read(cx).value().to_string();

                                            let custom_rules = parse_custom_rules(&custom_text);
                                            let disabled_rule_ids: Vec<String> = disabled_text
                                                .lines()
                                                .map(str::trim)
                                                .filter(|line| !line.is_empty())
                                                .map(str::to_string)
                                                .collect();

                                            let current = store.read(cx).settings.clone();
                                            let soft_delete_days = days_text
                                                .trim()
                                                .parse::<u32>()
                                                .unwrap_or(current.soft_delete_days)
                                                .clamp(1, 365);
                                            let scan_budget_ms = budget_text
                                                .trim()
                                                .parse::<u64>()
                                                .unwrap_or(current.scan_budget_ms);
                                            let max_scan_depth = depth_text
                                                .trim()
                                                .parse::<usize>()
                                                .unwrap_or(current.max_scan_depth)
                                                .clamp(1, 32);
                                            let large_file_threshold_mb = large_threshold_text
                                                .trim()
                                                .parse::<u64>()
                                                .unwrap_or(current.large_file_threshold_mb)
                                                .clamp(1, 1024);
                                            let large_file_max_count = large_count_text
                                                .trim()
                                                .parse::<usize>()
                                                .unwrap_or(current.large_file_max_count)
                                                .clamp(10, 1000);
                                            let invalid = days_text.trim().parse::<u32>().is_err()
                                                || budget_text.trim().parse::<u64>().is_err()
                                                || depth_text.trim().parse::<usize>().is_err()
                                                || large_threshold_text
                                                    .trim()
                                                    .parse::<u64>()
                                                    .is_err()
                                                || large_count_text
                                                    .trim()
                                                    .parse::<usize>()
                                                    .is_err();

                                            store.update(cx, |s, cx| {
                                                s.update_settings(
                                                    |settings| {
                                                        settings.custom_rules = custom_rules;
                                                        settings.disabled_rule_ids =
                                                            disabled_rule_ids;
                                                        settings.soft_delete_days =
                                                            soft_delete_days;
                                                        settings.scan_budget_ms = scan_budget_ms;
                                                        settings.max_scan_depth = max_scan_depth;
                                                        settings.large_file_threshold_mb =
                                                            large_file_threshold_mb;
                                                        settings.large_file_max_count =
                                                            large_file_max_count;
                                                    },
                                                    cx,
                                                );
                                                s.status_message = Some(if invalid {
                                                    i18n.settings_number_invalid().into()
                                                } else {
                                                    i18n.settings_advanced_saved().into()
                                                });
                                            });
                                        }
                                    }),
                                )
                                .child(
                                    ui::std_button(
                                        Button::new("export-scan-report")
                                            .label(i18n.export_scan_report()),
                                    )
                                    .on_click({
                                        let store = store.clone();
                                        move |_, _, cx| {
                                            store.update(cx, |s, cx| s.export_scan_report(cx));
                                        }
                                    }),
                                )
                                .child(
                                    ui::std_button(
                                        Button::new("restore-last-cleanup")
                                            .label(i18n.undo_last_cleanup()),
                                    )
                                    .on_click({
                                        let store = store.clone();
                                        move |_, _, cx| {
                                            store.update(cx, |s, cx| s.undo_last_cleanup(cx));
                                        }
                                    }),
                                )
                                .child(
                                    ui::std_button(
                                        Button::new("open-diagnostics")
                                            .label(i18n.open_diagnostics_dir()),
                                    )
                                    .on_click({
                                        let store = store.clone();
                                        move |_, _, cx| {
                                            if let Some(dir) = diagnostics_dir() {
                                                let _ = std::fs::create_dir_all(&dir);
                                                let _ = open::that(&dir);
                                            } else {
                                                store.update(cx, |s, cx| {
                                                    s.status_message =
                                                        Some(i18n.diagnostics_dir_missing().into());
                                                    cx.notify();
                                                });
                                            }
                                        }
                                    }),
                                ),
                        )
                    })
                    .when(self.active_tab == SettingsTab::About, |this| {
                        this.child(crate::views::about::about_page(&i18n, window, cx))
                    }),
            ))
    }
}

fn theme_selector(
    i18n: &I18n,
    current: ThemePreference,
    store: Entity<AppStore>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const THEMES: [ThemePreference; 6] = [
        ThemePreference::System,
        ThemePreference::Defender,
        ThemePreference::Blossom,
        ThemePreference::Neon,
        ThemePreference::Aurora,
        ThemePreference::Fluent,
    ];

    ui::card()
        .p(space::x5())
        .flex()
        .flex_col()
        .gap(space::x3())
        .child(ui::section_title(i18n.theme_section_title()))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::x2())
                .children(THEMES.into_iter().map(|theme| {
                    // The focus handle has to be created here, where `cx` is still
                    // mutable; `theme_option` only needs the resolved handle.
                    let focus = ui::focus_id(window, cx, theme_id(theme));
                    theme_option(theme, current == theme, i18n, store.clone(), focus, cx)
                })),
        )
}

fn theme_id(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "theme-system",
        ThemePreference::Defender => "theme-defender",
        ThemePreference::Blossom => "theme-blossom",
        ThemePreference::Neon => "theme-neon",
        ThemePreference::Aurora => "theme-aurora",
        ThemePreference::Fluent => "theme-fluent",
    }
}

fn theme_option(
    theme: ThemePreference,
    active: bool,
    i18n: &I18n,
    store: Entity<AppStore>,
    focus: gpui_kit::FocusHandle,
    cx: &App,
) -> Stateful<Div> {
    let id = theme_id(theme);
    // No taglines: a theme is a colour, not a marketing claim. The only state
    // text is the resolved skin when following the system, plus the check mark.
    let system_dark = appearance_is_dark(cx.window_appearance());
    let swatch_skin = resolve_theme(theme, system_dark);
    let swatches = ThemePalette::for_preference(swatch_skin).preview_swatches();
    let state: Option<String> = (theme == ThemePreference::System)
        .then(|| i18n.theme_system_effective(i18n.theme_label(swatch_skin)));
    let border = if active {
        colors::accent_blue()
    } else {
        colors::border()
    };
    let bg = if active {
        colors::accent_blue_bg()
    } else if colors::is_light() {
        colors::bg_card()
    } else {
        colors::bg_card().opacity(0.5)
    };

    div()
        .id(id)
        // Fixed tile width: six themes fit on one row on a wide window
        // (6×240 + gaps) and wrap 3+3 when narrow. `flex_1` made the sixth tile
        // wrap alone, and a narrower tile truncated "当前：Fluent 蓝".
        .w(px(240.))
        .flex_shrink_0()
        .p(space::x3())
        .rounded(crate::theme::corner_control())
        .border_1()
        .border_color(border)
        .bg(bg)
        .cursor_pointer()
        .track_focus(&focus)
        .focus(|s| s.border_color(colors::accent_blue()))
        .on_click({
            let store = store.clone();
            move |_, _, cx| {
                store.update(cx, |s, cx| {
                    s.settings.theme = theme;
                    let _ = save_settings(&s.settings);
                    cx.notify();
                });
                apply_theme(theme, cx);
            }
        })
        .child(
            h_flex()
                .gap(space::x2())
                .items_center()
                .child(
                    h_flex()
                        .gap(space::x1())
                        .children(swatches.into_iter().map(|hex| {
                            div()
                                .size(px(16.))
                                .rounded(crate::theme::corner_sm())
                                .bg(colors::from_hex(hex))
                        })),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(crate::theme::font_body())
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::text_primary())
                                .child(i18n.theme_label(theme)),
                        )
                        // "当前：Fluent 蓝" gets its own line: side by side with
                        // the name it truncated to "当前：Fluent…".
                        .when_some(state, |col, state| {
                            col.child(
                                div()
                                    .truncate()
                                    .text_size(crate::theme::font_meta())
                                    .text_color(colors::text_muted())
                                    .child(state),
                            )
                        }),
                )
                .when(active, |this| {
                    this.child(
                        Icon::new(IconName::Check)
                            .with_size(px(16.))
                            .text_color(colors::accent_blue()),
                    )
                }),
        )
}

fn language_selector(
    i18n: &I18n,
    current: LanguagePreference,
    store: Entity<AppStore>,
    cx: &App,
) -> Div {
    ui::card()
        .p(space::x5())
        .flex()
        .flex_col()
        .gap(space::x3())
        .child(ui::section_title(i18n.language_section_title()))
        .child(
            h_flex()
                .gap(space::x2())
                .flex_wrap()
                .child(language_pill(
                    "lang-system",
                    i18n.language_system(),
                    current == LanguagePreference::System,
                    LanguagePreference::System,
                    store.clone(),
                    cx,
                ))
                .child(language_pill(
                    "lang-zh",
                    i18n.language_zh(),
                    current == LanguagePreference::Zh,
                    LanguagePreference::Zh,
                    store.clone(),
                    cx,
                ))
                .child(language_pill(
                    "lang-en",
                    i18n.language_en(),
                    current == LanguagePreference::En,
                    LanguagePreference::En,
                    store.clone(),
                    cx,
                ))
                .child(language_pill(
                    "lang-ja",
                    i18n.language_ja(),
                    current == LanguagePreference::Ja,
                    LanguagePreference::Ja,
                    store,
                    cx,
                )),
        )
}

fn language_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    preference: LanguagePreference,
    store: Entity<AppStore>,
    cx: &App,
) -> Button {
    ui::ghost_pill(id, label, active, cx).on_click(move |_, _, cx| {
        store.update(cx, |s, cx| {
            s.settings.language = preference;
            let _ = save_settings(&s.settings);
            crate::tray::TrayController::set_global_menu(s.language());
            cx.notify();
        });
    })
}

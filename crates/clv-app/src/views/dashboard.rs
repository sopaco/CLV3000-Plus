use crate::app::state::{AppPage, AppStore};
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, corner};
use clv_core::{CleanupHistory, TrashRootUsage, format_bytes, trashed_volume_present};
use clv_platform::{DiskVolume, list_disk_volumes};
use gpui_kit::Hsla;
use gpui_kit::component::dialog::DialogButtonProps;

enum VolumesDialogState {
    Loading,
    Ready(Vec<DiskVolume>),
}

struct DiskVolumesDialog {
    i18n: I18n,
    state: VolumesDialogState,
}

impl DiskVolumesDialog {
    fn new(i18n: I18n, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |weak, cx| {
            let volumes = cx.background_spawn(async { list_disk_volumes() }).await;
            weak.update(cx, |this, cx| {
                this.state = VolumesDialogState::Ready(volumes);
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            i18n,
            state: VolumesDialogState::Loading,
        }
    }
}

impl Render for DiskVolumesDialog {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let i18n = self.i18n;
        v_flex()
            .min_h(px(140.))
            .gap_4()
            .child(match &self.state {
                VolumesDialogState::Loading => v_flex()
                    .gap_3()
                    .items_center()
                    .justify_center()
                    .py_6()
                    .child(ui::loading_spinner(32., colors::accent_cyan()))
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors::text_secondary())
                            .child(i18n.disk_volumes_loading()),
                    ),
                VolumesDialogState::Ready(volumes) if volumes.is_empty() => div()
                    .text_sm()
                    .text_color(colors::text_secondary())
                    .child(i18n.disk_volumes_empty()),
                VolumesDialogState::Ready(volumes) => disk_volumes_list(volumes, &i18n),
            })
            .child(
                div()
                    .text_sm()
                    .text_color(colors::text_muted())
                    .child(i18n.press_esc_to_close()),
            )
    }
}

pub struct DashboardView {
    store: Entity<AppStore>,
    recently_deleted_expanded: bool,
}

impl DashboardView {
    pub fn new(store: Entity<AppStore>, _cx: &mut Context<Self>) -> Self {
        Self {
            store,
            recently_deleted_expanded: false,
        }
    }
}

impl Render for DashboardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Focus handles are keyed window state, so they must be created before
        // the long-lived `store` borrow below (which freezes `cx`).
        let tile_focus = [
            ui::focus_id(window, cx, "tile-disk"),
            ui::focus_id(window, cx, "tile-clean"),
            ui::focus_id(window, cx, "tile-agent"),
            ui::focus_id(window, cx, "tile-large-files"),
            ui::focus_id(window, cx, "tile-startup"),
        ];
        let store = self.store.read(cx);
        let i18n = store.i18n();
        let safe_count = store
            .last_report
            .as_ref()
            .map(|r| r.safe_item_count())
            .unwrap_or(0);
        let safe_bytes = store
            .last_report
            .as_ref()
            .map(|r| format_bytes(r.safe_reclaimable()))
            .unwrap_or_else(|| "—".into());
        let caution_count = store
            .last_report
            .as_ref()
            .map(|r| r.caution_item_count())
            .unwrap_or(0);
        let caution_raw = store
            .last_report
            .as_ref()
            .map(|r| r.caution_reclaimable())
            .unwrap_or(0);
        let caution_bytes = format_bytes(caution_raw);
        let agent_count = store.last_report.as_ref().map(|r| r.agent_projects.len());
        let agent_bytes = store
            .last_report
            .as_ref()
            .map(|r| format_bytes(r.agent_projects.iter().map(|p| p.total_bytes).sum::<u64>()));
        let large_file_count = store.last_report.as_ref().map(|r| r.large_files.len());

        let disk_pct = store.disk_used_percent();
        let disk_ready = store.disk_total > 0;
        let disk_used = format_bytes(store.disk_used);
        let disk_total = format_bytes(store.disk_total);
        let disk_free = format_bytes(store.disk_free());
        let disk_tile_value = if disk_ready {
            format!("{disk_pct:.0}%")
        } else {
            "—".into()
        };
        let disk_tile_hint = if disk_ready {
            format!("{disk_used} / {disk_total}")
        } else {
            "—".into()
        };

        let scanning = store.scanning;
        let has_report = store.last_report.is_some();
        let show_view_details = has_report && !scanning;
        let reclaim_summary = has_report.then(|| {
            i18n.reclaim_dual_summary(&safe_bytes, safe_count, &caution_bytes, caution_count)
        });
        let guard = match (
            has_report,
            store.last_report.as_ref().and_then(|r| r.scanned_at),
        ) {
            (true, Some(at)) => i18n.hero_last_scan(&scan_timestamp_label(at)),
            (true, None) => i18n.hero_protection_idle().to_string(),
            _ => i18n.hero_not_scanned().to_string(),
        };
        let subtitle = if store.settings.dry_run {
            i18n.hero_subtitle_dry_run()
        } else if store.settings.soft_delete {
            i18n.hero_subtitle_soft()
        } else {
            i18n.hero_subtitle_permanent()
        };
        let startup_value = if store.startup_loaded {
            store.startup_count.to_string()
        } else {
            "—".to_string()
        };

        let store_entity = self.store.clone();
        let dashboard = cx.entity();
        let (score, status, accent) = ui::compute_health(store);
        let scan_label = if scanning {
            i18n.scanning_health()
        } else {
            i18n.scan_now()
        };

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .child(ui::scroll_y(
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(ui::hero_banner(
                        score,
                        status,
                        accent,
                        scanning,
                        scan_label,
                        {
                            let store = store_entity.clone();
                            move |_, _, cx| {
                                store.update(cx, |s, cx| s.start_scan(cx));
                            }
                        },
                        reclaim_summary,
                        show_view_details,
                        i18n.view_cleanup_details(),
                        {
                            let store = store_entity.clone();
                            move |_, _, cx| {
                                store.update(cx, |s, cx| {
                                    s.set_page(AppPage::Cleanup, cx);
                                });
                            }
                        },
                        &guard,
                        subtitle,
                        &i18n,
                        cx,
                    ))
                    .when_some(store.scan_reminder_days, |this, days| {
                        this.child(scan_reminder_banner(days, store_entity.clone(), &i18n, cx))
                    })
                    .child(
                        h_flex()
                            .gap_3()
                            .flex_wrap()
                            .child(ui::quick_tile(
                                "tile-disk",
                                i18n.disk_usage(),
                                disk_tile_value,
                                disk_tile_hint,
                                colors::accent_cyan(),
                                &tile_focus[0],
                                {
                                    let store = store_entity.clone();
                                    move |_, window, cx| {
                                        let i18n = store.read(cx).i18n();
                                        let body = cx.new(|cx| DiskVolumesDialog::new(i18n, cx));
                                        window.open_dialog(cx, move |dialog, _, _| {
                                            dialog
                                                .title(i18n.disk_volumes_title())
                                                .child(body.clone())
                                        });
                                    }
                                },
                            ))
                            .child(ui::quick_tile(
                                "tile-clean",
                                i18n.reclaimable_space(),
                                safe_bytes.clone(),
                                if caution_count > 0 {
                                    i18n.caution_reclaimable_hint(&caution_bytes, caution_count)
                                } else if has_report {
                                    i18n.caution_reclaimable_none().to_string()
                                } else {
                                    i18n.not_scanned_yet().to_string()
                                },
                                colors::safe_green(),
                                &tile_focus[1],
                                {
                                    let store = store_entity.clone();
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.set_page(AppPage::Cleanup, cx);
                                        });
                                    }
                                },
                            ))
                            .child(ui::quick_tile(
                                "tile-agent",
                                i18n.agent_projects_tile(),
                                agent_count
                                    .map(|c| c.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                agent_bytes
                                    .map(|b| i18n.approx_size(&b))
                                    .unwrap_or_else(|| i18n.not_scanned_yet().to_string()),
                                colors::accent_secondary(),
                                &tile_focus[2],
                                {
                                    let store = store_entity.clone();
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.set_page(AppPage::Agent, cx);
                                        });
                                    }
                                },
                            ))
                            .child(ui::quick_tile(
                                "tile-large-files",
                                i18n.large_files_tile(),
                                large_file_count
                                    .map(|c| c.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                if has_report {
                                    i18n.large_files_tile_hint().to_string()
                                } else {
                                    i18n.not_scanned_yet().to_string()
                                },
                                colors::warn_orange(),
                                &tile_focus[3],
                                {
                                    let store = store_entity.clone();
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.set_page(AppPage::LargeFiles, cx);
                                        });
                                    }
                                },
                            ))
                            .child(ui::quick_tile(
                                "tile-startup",
                                i18n.startup_items(),
                                startup_value.clone(),
                                i18n.manage_startup(),
                                colors::warn_orange(),
                                &tile_focus[4],
                                {
                                    let store = store_entity.clone();
                                    move |_, _, cx| {
                                        store.update(cx, |s, cx| {
                                            s.set_page(AppPage::Startup, cx);
                                        });
                                    }
                                },
                            )),
                    )
                    .child(system_status_card(
                        disk_pct,
                        store.disk_total,
                        store
                            .last_report
                            .as_ref()
                            .map(|r| r.safe_reclaimable())
                            .unwrap_or(0),
                        caution_raw,
                        &safe_bytes,
                        &caution_bytes,
                        &disk_free,
                        store.settings.expert_mode,
                        &i18n,
                    ))
                    .child(history_card(
                        &store.cleanup_history,
                        store_entity.clone(),
                        &i18n,
                        self.recently_deleted_expanded,
                        PendingTrash {
                            bytes: store.pending_trash_bytes,
                            count: store.pending_trash_count,
                            purging: store.purging_trash,
                            location: store.trash_location(),
                            roots: store.pending_trash_roots.clone(),
                        },
                        {
                            let dashboard = dashboard.clone();
                            move |_, _, cx| {
                                dashboard.update(cx, |this, cx| {
                                    this.recently_deleted_expanded =
                                        !this.recently_deleted_expanded;
                                    cx.notify();
                                });
                            }
                        },
                        cx,
                    ))
                    .child(
                        ui::glass_card()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors::text_primary())
                                    .child(i18n.protection_features_title()),
                            )
                            .child(feature_line(i18n.feature_agent_detect()))
                            .child(feature_line(i18n.feature_safe_cleanup()))
                            .child(feature_line(i18n.feature_startup()))
                            .child(feature_line(i18n.feature_process())),
                    ),
            ))
    }
}

fn scan_timestamp_label(at: chrono::DateTime<chrono::Utc>) -> String {
    let local = at.with_timezone(&chrono::Local);
    if local.date_naive() == chrono::Local::now().date_naive() {
        local.format("%H:%M").to_string()
    } else {
        local.format("%m-%d %H:%M").to_string()
    }
}

fn disk_volumes_list(volumes: &[DiskVolume], i18n: &I18n) -> Div {
    let mut list = v_flex().gap_4();
    for volume in volumes {
        let label = volume.label.clone();
        let used = format_bytes(volume.used_bytes);
        let total = format_bytes(volume.total_bytes);
        let free = format_bytes(volume.free_bytes());
        list = list.child(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().text_color(colors::text_primary()).child(label))
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors::text_secondary())
                                .child(format!("{used} / {total}")),
                        ),
                )
                .child(ui::metric_bar(
                    &i18n.free_space(&free),
                    volume.used_percent(),
                    colors::accent_cyan(),
                )),
        );
    }
    list
}

#[allow(clippy::too_many_arguments)]
fn system_status_card(
    disk_pct: f32,
    disk_total: u64,
    safe_reclaimable: u64,
    caution_reclaimable: u64,
    safe_label: &str,
    caution_label: &str,
    disk_free: &str,
    expert_mode: bool,
    i18n: &I18n,
) -> Div {
    let pct = |bytes: u64| {
        if disk_total > 0 {
            ((bytes as f32 / disk_total as f32) * 100.0).min(100.)
        } else {
            0.
        }
    };

    ui::glass_card()
        .p_5()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors::text_primary())
                .child(i18n.system_status()),
        )
        .child(ui::metric_bar(
            i18n.disk_usage_metric(),
            disk_pct,
            colors::accent_cyan(),
        ))
        .child(ui::segmented_metric_bar(
            i18n.safe_reclaimable_legend(safe_label),
            pct(safe_reclaimable),
            i18n.caution_legend(caution_label),
            pct(caution_reclaimable),
        ))
        .child(
            h_flex()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .text_color(colors::text_secondary())
                        .child(i18n.free_space(disk_free)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors::text_muted())
                        .child(if expert_mode {
                            i18n.expert_mode_short()
                        } else {
                            i18n.simple_mode_short()
                        }),
                ),
        )
}

struct PendingTrash {
    bytes: u64,
    count: usize,
    purging: bool,
    location: Option<std::path::PathBuf>,
    /// One row per recovery area, system area first. More than one row means
    /// the user cleaned items on another volume.
    roots: Vec<TrashRootUsage>,
}

fn history_card(
    history: &CleanupHistory,
    store: Entity<AppStore>,
    i18n: &I18n,
    recently_deleted_expanded: bool,
    pending: PendingTrash,
    on_toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let freed_7d = history.freed_in_days(7);
    let freed_30d = history.freed_in_days(30);
    let cleanups_7d = history.cleanup_count_in_days(7);
    let cleanups_30d = history.cleanup_count_in_days(30);
    let success_7d = history.success_count_in_days(7);
    let failed_7d = history.failed_count_in_days(7);

    let has_data = !history.records.is_empty();

    let pending_label = (pending.count > 0).then(|| format_bytes(pending.bytes));
    let subtitle = if has_data {
        i18n.history_summary(
            &format_bytes(freed_7d),
            pending_label.as_deref(),
            cleanups_7d,
        )
    } else {
        i18n.no_cleanup_history().to_string()
    };

    let mut card = ui::glass_card()
        .p_5()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors::text_primary())
                .child(i18n.cleanup_history_title()),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors::text_secondary())
                .child(subtitle),
        );

    if has_data {
        card = card.child(
            h_flex()
                .gap_4()
                .child(history_stat_block(
                    i18n.history_7d_freed(),
                    &format_bytes(freed_7d),
                    i18n.history_cleanups_count(cleanups_7d),
                    colors::safe_green(),
                ))
                .child(history_stat_block(
                    i18n.history_30d_freed(),
                    &format_bytes(freed_30d),
                    i18n.history_cleanups_count(cleanups_30d),
                    colors::accent_cyan(),
                )),
        );

        if success_7d > 0 || failed_7d > 0 {
            card = card.child(
                div()
                    .text_sm()
                    .text_color(colors::text_muted())
                    .child(i18n.history_7d_detail(success_7d, failed_7d)),
            );
        }
    }

    if pending.count > 0 {
        let size = format_bytes(pending.bytes);
        let open_path = pending.location.clone();
        let open_button = ui::ghost_pill("open-trash", i18n.open_trash_folder(), false, cx)
            .on_click(move |_, _, _| {
                if let Some(path) = &open_path {
                    let _ = open::that(path);
                }
            });
        let purge_store = store.clone();
        let confirm_size = size.clone();
        let purge_count = pending.count;
        let purge_button = ui::action_button(
            "purge-trash",
            if pending.purging {
                i18n.purge_in_progress()
            } else {
                i18n.purge_now()
            },
            None,
            true,
            cx,
        )
        .disabled(pending.purging)
        .on_click(move |_, window, cx| {
            let i18n = purge_store.read(cx).i18n();
            let store = purge_store.clone();
            let size = confirm_size.clone();
            window.open_alert_dialog(cx, move |alert, _, _| {
                alert
                    .title(i18n.purge_confirm_title())
                    .child(i18n.purge_confirm_body(&size, purge_count))
                    .button_props(
                        DialogButtonProps::default()
                            .ok_text(i18n.dialog_ok())
                            .cancel_text(i18n.dialog_cancel())
                            .show_cancel(true),
                    )
                    .on_ok({
                        let store = store.clone();
                        move |_, _, cx| {
                            store.update(cx, |s, cx| s.purge_trash(cx));
                            true
                        }
                    })
            });
        });

        card = card.child(
            div()
                .p_3()
                .rounded(corner())
                .border_1()
                .border_color(colors::warn_orange().opacity(0.25))
                .bg(colors::warn_orange().opacity(0.08))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::text_primary())
                                        .child(i18n.pending_release_title()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors::text_secondary())
                                        .child(i18n.pending_release_desc(&size, pending.count)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(colors::text_secondary())
                                        .child(i18n.recycle_area_explainer()),
                                )
                                .when_some(pending.location.clone(), |this, path| {
                                    this.child(
                                        div()
                                            .text_xs()
                                            .text_color(colors::text_muted())
                                            .truncate()
                                            .child(
                                                i18n.pending_release_path(
                                                    &path.display().to_string(),
                                                ),
                                            ),
                                    )
                                })
                                // More than one row means items sit on more than
                                // one volume. Each row can be opened directly; a
                                // row whose volume is unplugged says so instead of
                                // linking to a path that does not exist.
                                .when(pending.roots.len() > 1, |this| {
                                    this.child(v_flex().gap_1().children(pending.roots.iter().map(
                                        |root| {
                                            let path = root.path.clone();
                                            let open = root.available.then(|| {
                                                ui::ghost_pill(
                                                    SharedString::from(format!(
                                                        "open-trash-{}",
                                                        root.label
                                                    )),
                                                    i18n.open_trash_folder(),
                                                    false,
                                                    cx,
                                                )
                                                .on_click(move |_, _, _| {
                                                    let _ = open::that(&path);
                                                })
                                            });
                                            h_flex()
                                                .justify_between()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .text_color(colors::text_muted())
                                                        .truncate()
                                                        .child(i18n.trash_volume_row(
                                                            &root.label,
                                                            &format_bytes(root.bytes),
                                                            root.count,
                                                        )),
                                                )
                                                .when(!root.available, |this| {
                                                    this.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_xs()
                                                            .text_color(colors::warn_orange())
                                                            .child(i18n.volume_unmounted_badge()),
                                                    )
                                                })
                                                .children(open)
                                        },
                                    )))
                                }),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap_2()
                                .child(open_button)
                                .child(purge_button),
                        ),
                ),
        );
    }

    let restorable = history.restorable_entries();
    if !restorable.is_empty() {
        let count = restorable.len();
        let chevron = if recently_deleted_expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        card = card.child(
            h_flex()
                .id("recently-deleted-toggle")
                .items_center()
                .gap_2()
                .cursor_pointer()
                .on_click(on_toggle)
                .child(
                    Icon::new(chevron)
                        .with_size(px(16.))
                        .text_color(colors::text_muted()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::text_primary())
                        .child(i18n.recently_trashed_summary(count)),
                ),
        );
        if recently_deleted_expanded {
            let locator = clv_platform::trash_volumes();
            for (index, entry) in restorable.into_iter().take(8).enumerate() {
                let name = entry.name.clone();
                let store_btn = store.clone();
                let id = SharedString::from(format!("restore-{index}"));
                // An entry on an unplugged volume is not lost; show why the
                // button is unavailable instead of offering a restore that
                // would fail, and tell which volume to reconnect.
                let available = trashed_volume_present(&entry, locator.as_ref());
                let action = if available {
                    ui::ghost_pill(id, i18n.restore(), false, cx)
                        .on_click({
                            let store = store_btn;
                            move |_, _, cx| {
                                store.update(cx, |s, cx| {
                                    s.restore_trashed_entry(entry.clone(), cx);
                                });
                            }
                        })
                        .into_any_element()
                } else {
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(colors::text_muted())
                        .child(i18n.volume_unmounted_badge())
                        .into_any_element()
                };
                card = card.child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .text_color(colors::text_secondary())
                                .truncate()
                                .child(name.clone()),
                        )
                        .child(action),
                );
            }
        }
    }

    card
}

fn scan_reminder_banner(days: i64, store: Entity<AppStore>, i18n: &I18n, cx: &App) -> Div {
    let scan_store = store.clone();
    let scan_button = ui::action_button("reminder-scan", i18n.scan_now(), None, true, cx).on_click(
        move |_, _, cx| {
            scan_store.update(cx, |s, cx| s.start_scan(cx));
        },
    );
    let dismiss_store = store.clone();
    let dismiss_button =
        ui::ghost_pill("reminder-dismiss", i18n.dismiss(), false, cx).on_click(move |_, _, cx| {
            dismiss_store.update(cx, |s, cx| s.dismiss_scan_reminder(cx));
        });

    ui::glass_card()
        .p_4()
        .border_1()
        .border_color(colors::accent_cyan().opacity(0.3))
        .bg(colors::accent_cyan().opacity(0.08))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::text_primary())
                                .child(i18n.weekly_checkup_label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors::text_secondary())
                                .child(i18n.weekly_checkup_reminder(days)),
                        ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .gap_2()
                        .child(dismiss_button)
                        .child(scan_button),
                ),
        )
}

fn history_stat_block(title: &str, value: &str, sub: String, color: Hsla) -> Div {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(colors::text_muted())
                .child(title.to_string()),
        )
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(value.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(colors::text_secondary())
                .child(sub),
        )
}

fn feature_line(text: &str) -> Div {
    // Dot bullet (same shape as the onboarding feature list) instead of the
    // previous 3px accent bar — keeps the accent subtle and consistent.
    h_flex()
        .gap_3()
        .items_center()
        .child(
            div()
                .size(px(8.))
                .rounded(corner())
                .bg(colors::accent_cyan()),
        )
        .child(
            div()
                .text_base()
                .text_color(colors::text_secondary())
                .child(text.to_string()),
        )
}

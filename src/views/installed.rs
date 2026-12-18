//! Installed applications & updates view (`ISSUE-009`): virtualized list of installed
//! Scoop packages merged with pending update comparison, All / Updatable filter chips,
//! inline single-app update, batch "Update All", hold/unhold lock, directory & manifest
//! launchers, package detail preview, and destructive uninstall confirmation dialog.

use bento::motion::{MotionToken, effective_duration_for};
use nsh_base::button as base_button;
use nsh_core::prelude::*;

use crate::scoop::installed::{AppInstallStatus, open_directory, open_local_file};
use crate::scoop::process::ScoopOp;
use crate::store::{self, InstalledFilterMode};
use crate::ui::{
    BorderRole, ButtonKind, IconKind, RadiusTier, SurfaceRole, TextRole, ValueTone, action_busy,
    action_disabled, action_sm, border_color, empty_state, empty_state_with_action, filter_chip,
    focus_ring, icon_action, icons, radius_tier, status_badge, sundae_search_input, surface_color,
    text_color_role,
};

pub fn installed_view(search_input_ref: ElementRef) -> impl IntoElement {
    let entries = computed(store::filtered_installed_entries);

    view()
        .flex_1()
        .h_full()
        .gap_3()
        .child(
            // Header & Toolbar (padded horizontally; list below stays flush to right edge per ISSUE-011)
            view()
                .px_5()
                .pt_5()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    text("已安装应用")
                                        .role(AccessibilityRole::Header)
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || text_color_role(TextRole::Primary)),
                                )
                                .child(status_badge(
                                    move || format!("共 {} 个", store::installed_count()),
                                    ValueTone::Info,
                                ))
                                .child(when(
                                    move || store::updates_count() > 0,
                                    || {
                                        status_badge(
                                            move || format!("{} 项可更新", store::updates_count()),
                                            ValueTone::Warn,
                                        )
                                    },
                                ))
                                .child(when(
                                    move || store::updates_count() == 0,
                                    || status_badge("已全部为最新", ValueTone::Ok),
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(action_busy(
                                    ButtonKind::Secondary,
                                    "同步仓库源",
                                    store::is_task_running,
                                    || store::enqueue_op(ScoopOp::BucketUpdate),
                                ))
                                .child(
                                    when(
                                        move || store::updates_count() == 0,
                                        || {
                                            action_disabled(
                                                ButtonKind::Primary,
                                                "一键全部更新",
                                                || true,
                                                || {},
                                            )
                                        },
                                    )
                                    .otherwise(|| {
                                        action_busy(
                                            ButtonKind::Primary,
                                            "一键全部更新",
                                            store::is_task_running,
                                            || store::enqueue_op(ScoopOp::UpdateAll),
                                        )
                                    }),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            view()
                                .test_id("installed-filters")
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(filter_chip(
                                    move || {
                                        store::installed_filter_mode() == InstalledFilterMode::All
                                    },
                                    move || format!("全部 ({})", store::installed_count()),
                                    || store::set_installed_filter_mode(InstalledFilterMode::All),
                                ))
                                .child(filter_chip(
                                    move || {
                                        store::installed_filter_mode()
                                            == InstalledFilterMode::Updatable
                                    },
                                    move || format!("可更新 ({})", store::updates_count()),
                                    || {
                                        store::set_installed_filter_mode(
                                            InstalledFilterMode::Updatable,
                                        )
                                    },
                                )),
                        )
                        .child(
                            view().w(px(280.0)).child(sundae_search_input(
                                search_input_ref,
                                store::installed_filter,
                                "过滤已安装应用…",
                                "过滤已安装应用",
                                |text| store::set_installed_filter(text),
                                || store::set_installed_filter(""),
                            )),
                        ),
                ),
        )
        .child(
            // Edge-to-edge virtualized installed apps list (zero per-row local signals, ISSUE-011)
            list(move || entries.with(Vec::len), move |at| {
                let entry = computed(move || entries.with(|list| list.get(at.index()).cloned()));
                let status = computed(move || {
                    entry.with(|e| {
                        e.as_ref()
                            .map(|x| x.app.status)
                            .unwrap_or(AppInstallStatus::Installed)
                    })
                });
                let has_update =
                    computed(move || entry.with(|e| e.as_ref().is_some_and(|x| x.update.is_some())));
                let is_failed = move || status.get() == AppInstallStatus::Failed;
                let is_held = move || status.get() == AppInstallStatus::Held;

                view().w_full().px_5().child(
                    view()
                        .w_full()
                        .px_4()
                        .py_3()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .rounded(move || radius_tier(RadiusTier::Lg))
                        .border_1()
                        .border_color(move || {
                            if has_update.get() {
                                ValueTone::Ok.color().opacity(0.45)
                            } else {
                                border_color(BorderRole::Subtle)
                            }
                        })
                        .bg(move || surface_color(SurfaceRole::Raised))
                        .hover(|s| s.bg(move || surface_color(SurfaceRole::Inset)))
                        .transition_colors()
                        .duration(move || effective_duration_for(MotionToken::Hover))
                        .child(
                            base_button()
                                .flex_1()
                                .min_w(px(0.0))
                                .items_start()
                                .gap_1()
                                .rounded(move || radius_tier(RadiusTier::Sm))
                                .focus_visible(focus_ring)
                                .accessibility_label(move || {
                                    Some(SharedString::from(entry.with(|e| {
                                        e.as_ref()
                                            .map(|x| {
                                                if let Some(u) = &x.update {
                                                    format!(
                                                        "查看已安装应用 {} 详情（可更新 {} 到 {}）",
                                                        x.app.name,
                                                        u.current_version,
                                                        u.latest_version
                                                    )
                                                } else {
                                                    format!("查看已安装应用 {} 详情", x.app.name)
                                                }
                                            })
                                            .unwrap_or_default()
                                    })))
                                })
                                .on_press(move || {
                                    if let Some(e) = entry.get_untracked() {
                                        let bucket_hint = e
                                            .update
                                            .as_ref()
                                            .map(|u| u.bucket.as_str())
                                            .or(e.app.bucket.as_deref());
                                        if let Some(manifest) =
                                            store::find_manifest(&e.app.name, bucket_hint)
                                        {
                                            store::open_package_detail(manifest);
                                        } else {
                                            store::notices().notify_info(format!(
                                                "未在当前 Bucket 索引中找到 {} 的清单详情",
                                                e.app.name
                                            ));
                                        }
                                    }
                                })
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(move || {
                                                entry.with(|e| {
                                                    e.as_ref()
                                                        .map(|x| x.app.name.clone())
                                                        .unwrap_or_default()
                                                })
                                            })
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || text_color_role(TextRole::Primary)),
                                        )
                                        .child(when(
                                            move || !has_update.get(),
                                            move || {
                                                status_badge(
                                                    move || {
                                                        entry.with(|e| {
                                                            e.as_ref()
                                                                .map(|x| format!("v{}", x.app.version))
                                                                .unwrap_or_default()
                                                        })
                                                    },
                                                    ValueTone::Neutral,
                                                )
                                            },
                                        ))
                                        .child(when(
                                            move || has_update.get(),
                                            move || {
                                                status_badge(
                                                    move || {
                                                        entry.with(|e| {
                                                            e.as_ref()
                                                                .and_then(|x| x.update.as_ref())
                                                                .map(|u| {
                                                                    format!(
                                                                        "v{} → v{}",
                                                                        u.current_version,
                                                                        u.latest_version
                                                                    )
                                                                })
                                                                .unwrap_or_default()
                                                        })
                                                    },
                                                    ValueTone::Ok,
                                                )
                                            },
                                        ))
                                        .child(when(
                                            move || {
                                                entry.with(|e| {
                                                    e.as_ref()
                                                        .and_then(|x| x.app.bucket.as_ref())
                                                        .is_some()
                                                })
                                            },
                                            move || {
                                                status_badge(
                                                    move || {
                                                        entry.with(|e| {
                                                            e.as_ref()
                                                                .and_then(|x| x.app.bucket.clone())
                                                                .unwrap_or_default()
                                                        })
                                                    },
                                                    ValueTone::Info,
                                                )
                                            },
                                        ))
                                        .child(when(is_held, || {
                                            status_badge("已锁定版本", ValueTone::Warn)
                                        }))
                                        .child(when(is_failed, || {
                                            status_badge("安装异常", ValueTone::Bad)
                                        })),
                                )
                                .child(
                                    text(move || {
                                        entry.with(|e| {
                                            e.as_ref()
                                                .map(|x| x.app.path.display().to_string())
                                                .unwrap_or_default()
                                        })
                                    })
                                    .w_full()
                                    .number_of_lines(1)
                                    .text_xs()
                                    .text_color(move || text_color_role(TextRole::Secondary)),
                                ),
                        )
                        .child(
                            view()
                                .flex_shrink_0()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(when(is_failed, move || {
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(action_sm(ButtonKind::Primary, "修复重装", move || {
                                            if let Some(e) = entry.get_untracked() {
                                                store::enqueue_op(ScoopOp::Install(e.app.name));
                                            }
                                        }))
                                        .child(action_sm(ButtonKind::Destructive, "清理", move || {
                                            if let Some(e) = entry.get_untracked() {
                                                store::request_uninstall(e.app.name);
                                            }
                                        }))
                                }))
                                .child(when(
                                    move || !is_failed(),
                                    move || {
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .child(when(
                                                move || has_update.get(),
                                                move || {
                                                    action_sm(
                                                        ButtonKind::Primary,
                                                        "更新",
                                                        move || {
                                                            if let Some(e) = entry.get_untracked() {
                                                                store::enqueue_op(ScoopOp::Update(
                                                                    e.app.name,
                                                                ));
                                                            }
                                                        },
                                                    )
                                                },
                                            ))
                                            .child(action_sm(ButtonKind::Ghost, "详情", move || {
                                                if let Some(e) = entry.get_untracked() {
                                                    let bucket_hint = e
                                                        .update
                                                        .as_ref()
                                                        .map(|u| u.bucket.as_str())
                                                        .or(e.app.bucket.as_deref());
                                                    if let Some(manifest) = store::find_manifest(
                                                        &e.app.name,
                                                        bucket_hint,
                                                    ) {
                                                        store::open_package_detail(manifest);
                                                    } else {
                                                        store::notices().notify_info(format!(
                                                            "未在当前 Bucket 索引中找到 {} 的清单详情",
                                                            e.app.name
                                                        ));
                                                    }
                                                }
                                            }))
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                move || if is_held() { "解锁" } else { "锁定" },
                                                move || {
                                                    if let Some(e) = entry.get_untracked() {
                                                        store::toggle_hold(&e.app);
                                                    }
                                                },
                                            ))
                                            .child(icon_action(
                                                IconKind::Subtle,
                                                icons::FOLDER,
                                                "打开安装目录",
                                                move || {
                                                    if let Some(e) = entry.get_untracked() {
                                                        let dir = e.app.path.clone();
                                                        spawn(async move {
                                                            match blocking(move || {
                                                                open_directory(&dir)
                                                            })
                                                            .await
                                                            {
                                                                Ok(Ok(())) => {}
                                                                Ok(Err(err)) => {
                                                                    store::notices().notify_bad(
                                                                        format!("无法打开目录：{err}"),
                                                                    );
                                                                }
                                                                Err(err) => {
                                                                    store::notices().notify_bad(
                                                                        format!(
                                                                            "打开目录任务异常：{err}"
                                                                        ),
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    }
                                                },
                                            ))
                                            .child(icon_action(
                                                IconKind::Subtle,
                                                icons::FILE_TEXT,
                                                "打开 manifest.json",
                                                move || {
                                                    if let Some(e) = entry.get_untracked() {
                                                        let manifest_path =
                                                            e.app.manifest_path.clone();
                                                        spawn(async move {
                                                            let res = blocking(move || {
                                                                if !manifest_path.exists() {
                                                                    return Ok(false);
                                                                }
                                                                open_local_file(&manifest_path)
                                                                    .map(|()| true)
                                                            })
                                                            .await;
                                                            match res {
                                                                Ok(Ok(true)) => {}
                                                                Ok(Ok(false)) => {
                                                                    store::notices().notify_warn(
                                                                        "未找到本地 manifest.json",
                                                                    );
                                                                }
                                                                Ok(Err(err)) => {
                                                                    store::notices().notify_bad(
                                                                        format!(
                                                                            "无法打开清单文件：{err}"
                                                                        ),
                                                                    );
                                                                }
                                                                Err(err) => {
                                                                    store::notices().notify_bad(
                                                                        format!(
                                                                            "打开清单任务异常：{err}"
                                                                        ),
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    }
                                                },
                                            ))
                                            .child(icon_action(
                                                IconKind::Danger,
                                                icons::TRASH,
                                                "卸载应用",
                                                move || {
                                                    if let Some(e) = entry.get_untracked() {
                                                        store::request_uninstall(e.app.name);
                                                    }
                                                },
                                            ))
                                    },
                                )),
                        ),
                )
            })
            .keys(move || {
                entries.with(|list| list.iter().map(|e| e.app.name.clone()).collect::<Vec<_>>())
            })
            .estimated_item_size(px(74.0))
            .row_gap(px(8.0))
            .empty(dynamic(move || {
                if store::installed_filter_mode() == InstalledFilterMode::Updatable
                    && store::installed_filter().trim().is_empty()
                {
                    empty_state_with_action(
                        icons::SHIELD_CHECK,
                        "所有已安装应用均为最新版本",
                        "本地软件版本与当前 Bucket 索引一致，可点击右上角「同步仓库源」拉取远程更新",
                        None::<(&'static str, fn())>,
                    )
                    .into_element()
                } else {
                    empty_state(
                        "暂无匹配的已安装应用",
                        "你可以前往「探索」视图快速搜索并安装 Scoop 应用",
                    )
                    .into_element()
                }
            }))
            .test_id("installed-list")
            .w_full()
            .flex_1(),
        )
}

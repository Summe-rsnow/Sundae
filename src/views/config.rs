//! Configuration view: visual editor for `~/.config/scoop/config.json` (proxy presets,
//! GitHub token, Aria2 acceleration, Scoop mirror/branch, SQLite cache), Sundae desktop
//! preferences (`CloseBehavior`), and Bento desktop Keymap rebinding/conflict/reset UI.

use bento::keymap::{KeymapRebindError, KeymapScope};
use nsh_core::prelude::*;

use crate::store;
use crate::ui::{
    action, action_sm, border_color, card, close_behavior_radio_group, hotkey_badge, icons,
    mono_font, radius_tier, section_title_with_icon, setting_row, status_badge, surface_color,
    text_color_role, text_field, text_field_reactive, toggle_switch, BorderRole, ButtonKind,
    RadiusTier, SurfaceRole, TextRole, ValueTone,
};

pub fn config_view() -> impl IntoElement {
    cleanup(|| store::set_keymap_recording(false));

    let initial = untracked(store::scoop_config);
    let dirty = signal(false);
    let proxy_input = signal(initial.proxy.unwrap_or_default());
    let token_input = signal(initial.gh_token.unwrap_or_default());
    let repo_input = signal(initial.scoop_repo);
    let branch_input = signal(initial.scoop_branch);
    let aria2_enabled = signal(initial.aria2_enabled);
    let aria2_split = signal(initial.aria2_split.to_string());
    let sqlite_cache = signal(initial.use_sqlite_cache);
    let ignore_running = signal(initial.ignore_running_processes);

    // Sync asynchronously loaded config from `store::load()` before the user edits fields.
    effect(move || {
        let cfg = store::scoop_config();
        if !dirty.get_untracked() {
            proxy_input.set(cfg.proxy.unwrap_or_default());
            token_input.set(cfg.gh_token.unwrap_or_default());
            repo_input.set(cfg.scoop_repo);
            branch_input.set(cfg.scoop_branch);
            aria2_enabled.set(cfg.aria2_enabled);
            aria2_split.set(cfg.aria2_split.to_string());
            sqlite_cache.set(cfg.use_sqlite_cache);
            ignore_running.set(cfg.ignore_running_processes);
        }
    });

    let save = move || {
        let mut cfg = store::scoop_config();

        let proxy_val = proxy_input.get_untracked().trim().to_owned();
        cfg.proxy = if proxy_val.is_empty() {
            None
        } else {
            Some(proxy_val)
        };

        let token_val = token_input.get_untracked().trim().to_owned();
        cfg.gh_token = if token_val.is_empty() {
            None
        } else {
            Some(token_val)
        };

        let repo_val = repo_input.get_untracked().trim().to_owned();
        if !repo_val.is_empty() {
            cfg.scoop_repo = repo_val;
        }
        let branch_val = branch_input.get_untracked().trim().to_owned();
        if !branch_val.is_empty() {
            cfg.scoop_branch = branch_val;
        }

        cfg.aria2_enabled = aria2_enabled.get_untracked();
        cfg.aria2_split = aria2_split
            .get_untracked()
            .trim()
            .parse::<u32>()
            .unwrap_or(5)
            .clamp(1, 32);
        cfg.use_sqlite_cache = sqlite_cache.get_untracked();
        cfg.ignore_running_processes = ignore_running.get_untracked();

        dirty.set(false);
        store::save_scoop_config(cfg);
    };

    view()
        .flex_1()
        .h_full()
        .p_5()
        .gap_4()
        .child(
            // Header bar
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
                            text("Scoop 选项配置")
                                .role(AccessibilityRole::Header)
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || text_color_role(TextRole::Primary)),
                        )
                        .child(status_badge(
                            "~/.config/scoop/config.json",
                            ValueTone::Neutral,
                        )),
                )
                .child(action(ButtonKind::Primary, "保存配置", save)),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .gap_4()
                    .pr_2()
                    .child(
                        // Section 1: Network & Proxy
                        card()
                            .p_4()
                            .gap_3()
                            .child(section_title_with_icon(
                                icons::GLOBE,
                                "网络代理与 GitHub 访问",
                            ))
                            .child(
                                view()
                                    .gap_2()
                                    .child(
                                        text("HTTP / SOCKS 代理地址（如 127.0.0.1:7890；留空或 default 使用系统代理；none 为直连）")
                                            .text_xs()
                                            .text_color(move || text_color_role(TextRole::Secondary)),
                                    )
                                    .child(
                                        text_field(
                                            move || proxy_input.get(),
                                            "代理地址 (例如 127.0.0.1:7890)",
                                            move |t| {
                                                dirty.set(true);
                                                proxy_input.set(t.to_owned());
                                            },
                                        )
                                        .label("Scoop 代理地址"),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap_2()
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "直连 (none)",
                                                move || {
                                                    dirty.set(true);
                                                    proxy_input.set("none".to_owned());
                                                },
                                            ))
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "系统代理 (default)",
                                                move || {
                                                    dirty.set(true);
                                                    proxy_input.set("default".to_owned());
                                                },
                                            ))
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "本地 7890 端口",
                                                move || {
                                                    dirty.set(true);
                                                    proxy_input.set("127.0.0.1:7890".to_owned());
                                                },
                                            )),
                                    ),
                            )
                            .child(
                                view()
                                    .gap_1p5()
                                    .child(
                                        text("GitHub Token（可选，用于避免 GitHub API 速率限制或访问私有源）")
                                            .text_xs()
                                            .text_color(move || text_color_role(TextRole::Secondary)),
                                    )
                                    .child(
                                        text_field(
                                            move || token_input.get(),
                                            "ghp_xxxxxxxxxxxx",
                                            move |t| {
                                                dirty.set(true);
                                                token_input.set(t.to_owned());
                                            },
                                        )
                                        .masked(true)
                                        .label("GitHub Token"),
                                    ),
                            ),
                    )
                    .child(
                        // Section 2: Aria2 Acceleration
                        card()
                            .p_4()
                            .gap_3()
                            .child(section_title_with_icon(
                                icons::ZAP,
                                "Aria2 多线程下载加速",
                            ))
                            .child(setting_row(
                                "启用 Aria2 多连接下载 (aria2-enabled)",
                                "显著加快从 GitHub Releases 及外部镜像下载大型安装包的速度",
                                toggle_switch(
                                    move || aria2_enabled.get(),
                                    "启用 Aria2 多线程下载",
                                    None,
                                    move |next| {
                                        dirty.set(true);
                                        aria2_enabled.set(next);
                                    },
                                ),
                            ))
                            .child(
                                view()
                                    .gap_1p5()
                                    .child(
                                        text("多线程分块并发数 (aria2-split，推荐 5 ~ 16)")
                                            .text_xs()
                                            .text_color(move || {
                                                text_color_role(TextRole::Secondary)
                                            }),
                                    )
                                    .child(
                                        view().w(px(180.0)).child(
                                            text_field(
                                                move || aria2_split.get(),
                                                "分块并发数 (默认 5)",
                                                move |t| {
                                                    dirty.set(true);
                                                    aria2_split.set(t.to_owned());
                                                },
                                            )
                                            .label("Aria2 分块并发数"),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        // Section 3: Scoop Source Repository & Branch
                        card()
                            .p_4()
                            .gap_3()
                            .child(section_title_with_icon(
                                icons::GIT_BRANCH,
                                "Scoop 源仓库镜像与分支",
                            ))
                            .child(
                                view()
                                    .gap_2()
                                    .child(
                                        text("Scoop 核心仓库地址 (scoop_repo)")
                                            .text_xs()
                                            .text_color(move || {
                                                text_color_role(TextRole::Secondary)
                                            }),
                                    )
                                    .child(
                                        text_field(
                                            move || repo_input.get(),
                                            "https://github.com/ScoopInstaller/Scoop",
                                            move |t| {
                                                dirty.set(true);
                                                repo_input.set(t.to_owned());
                                            },
                                        )
                                        .label("Scoop 仓库地址"),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .gap_2()
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "官方 GitHub 原版",
                                                move || {
                                                    dirty.set(true);
                                                    repo_input.set(
                                                        "https://github.com/ScoopInstaller/Scoop"
                                                            .to_owned(),
                                                    );
                                                },
                                            ))
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "Gitee 镜像加速",
                                                move || {
                                                    dirty.set(true);
                                                    repo_input.set(
                                                        "https://gitee.com/scoop-installer/scoop"
                                                            .to_owned(),
                                                    );
                                                },
                                            )),
                                    ),
                            )
                            .child(
                                view()
                                    .gap_1p5()
                                    .child(
                                        text("更新分支 (scoop_branch)")
                                            .text_xs()
                                            .text_color(move || {
                                                text_color_role(TextRole::Secondary)
                                            }),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                view().w(px(180.0)).child(
                                                    text_field(
                                                        move || branch_input.get(),
                                                        "master",
                                                        move |t| {
                                                            dirty.set(true);
                                                            branch_input.set(t.to_owned());
                                                        },
                                                    )
                                                    .label("Scoop 分支"),
                                                ),
                                            )
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "master (稳定)",
                                                move || {
                                                    dirty.set(true);
                                                    branch_input.set("master".to_owned());
                                                },
                                            ))
                                            .child(action_sm(
                                                ButtonKind::Secondary,
                                                "develop (预览)",
                                                move || {
                                                    dirty.set(true);
                                                    branch_input.set("develop".to_owned());
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        // Section 4: Advanced & Compatibility
                        card()
                            .p_4()
                            .gap_3()
                            .child(section_title_with_icon(
                                icons::SLIDERS,
                                "高级与兼容性选项",
                            ))
                            .child(setting_row(
                                "启用 SQLite 数据库缓存 (use_sqlite_cache)",
                                "加速命令行 scoop search 与 shim 索引查询",
                                toggle_switch(
                                    move || sqlite_cache.get(),
                                    "启用 SQLite 缓存",
                                    None,
                                    move |next| {
                                        dirty.set(true);
                                        sqlite_cache.set(next);
                                    },
                                ),
                            ))
                            .child(setting_row(
                                "忽略运行中进程 (ignore_running_processes)",
                                "目标应用正在运行时不阻止更新或卸载流程",
                                toggle_switch(
                                    move || ignore_running.get(),
                                    "忽略运行中进程",
                                    None,
                                    move |next| {
                                        dirty.set(true);
                                        ignore_running.set(next);
                                    },
                                ),
                            )),
                    )
                    .child(
                        // Section 5: Sundae Desktop Preferences (CloseBehavior)
                        card()
                            .p_4()
                            .gap_3()
                            .child(section_title_with_icon(
                                icons::SETTINGS,
                                "Sundae 窗口与托盘行为",
                            ))
                            .child(
                                text("点击主窗口右上角关闭按钮时的默认行为（即时保存生效）：")
                                    .text_xs()
                                    .text_color(move || text_color_role(TextRole::Secondary)),
                            )
                            .child(close_behavior_radio_group(
                                store::close_behavior,
                                store::set_close_behavior,
                            )),
                    )
                    .child(
                        // Section 6: Bento Desktop Keymap Rebinding & Reset
                        config_keymap_section(),
                    ),
            ),
        )
}

fn config_keymap_section() -> impl IntoElement {
    let editing_action: Signal<Option<String>> = signal(None);
    let draft: Signal<String> = signal(String::new());
    let error_msg: Signal<Option<String>> = signal(None);
    let conflict_shortcut: Signal<Option<String>> = signal(None);
    let rebind_input_ref = element_ref();

    effect(move || {
        if !store::is_keymap_recording() && editing_action.get_untracked().is_some() {
            editing_action.set(None);
            error_msg.set(None);
            conflict_shortcut.set(None);
        }
    });

    let actions_meta: Vec<(String, String, &'static str)> = store::desktop_keymap().read(|reg| {
        reg.actions()
            .iter()
            .map(|a| {
                let scope_label = match &a.scope {
                    KeymapScope::Global => "全局",
                    KeymapScope::Page(_) => "主工作区",
                    KeymapScope::Modal => "弹窗",
                };
                (a.id.clone(), a.title_zh.clone(), scope_label)
            })
            .collect()
    });

    let apply_rebind = move || {
        let Some(action_id) = editing_action.get_untracked() else {
            return;
        };
        let raw = draft.get_untracked();
        match store::rebind_desktop_shortcut(&action_id, &raw) {
            Ok(()) => {
                editing_action.set(None);
                error_msg.set(None);
                conflict_shortcut.set(None);
                store::set_keymap_recording(false);
            }
            Err(KeymapRebindError::Conflict {
                existing_title_zh,
                normalized_shortcut,
                ..
            }) => {
                conflict_shortcut.set(Some(normalized_shortcut.clone()));
                error_msg.set(Some(format!(
                    "快捷键 {normalized_shortcut} 与「{existing_title_zh}」冲突，请更换或点击「替换冲突」"
                )));
            }
            Err(KeymapRebindError::Validation(err)) => {
                conflict_shortcut.set(None);
                error_msg.set(Some(format!("无效或系统保留快捷键：{err}")));
            }
            Err(err) => {
                conflict_shortcut.set(None);
                error_msg.set(Some(err.to_string()));
            }
        }
    };

    let replace_conflict = move || {
        let Some(action_id) = editing_action.get_untracked() else {
            return;
        };
        let Some(norm) = conflict_shortcut.get_untracked() else {
            return;
        };
        if store::replace_desktop_shortcut_conflicts(&action_id, &norm).is_ok() {
            editing_action.set(None);
            error_msg.set(None);
            conflict_shortcut.set(None);
            store::set_keymap_recording(false);
            store::notices().notify_info("已替换冲突的应用内快捷键");
        }
    };

    let cancel_edit = move || {
        editing_action.set(None);
        error_msg.set(None);
        conflict_shortcut.set(None);
        store::set_keymap_recording(false);
    };

    card()
        .p_4()
        .gap_2p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(section_title_with_icon(icons::KEY, "应用内快捷键 (Keymap)"))
                .child(action_sm(ButtonKind::Ghost, "恢复全部默认", move || {
                    cancel_edit();
                    store::reset_all_desktop_shortcuts();
                })),
        )
        .child(
            view()
                .gap_1p5()
                .children(actions_meta.into_iter().map(move |(action_id, title, scope_label)| {
                    let id_badge = action_id.clone();
                    let id_start = action_id.clone();
                    let id_reset = action_id.clone();
                    let id_is_editing = action_id.clone();
                    let id_is_editing_err = action_id.clone();
                    let title_for_a11y = title.clone();
                    let input_ref_focus = rebind_input_ref;

                    view()
                        .test_id(&format!("keymap-row-{action_id}"))
                        .px_3()
                        .py_2()
                        .gap_2()
                        .rounded(move || radius_tier(RadiusTier::Md))
                        .border_1()
                        .border_color(move || border_color(BorderRole::Subtle))
                        .bg(move || surface_color(SurfaceRole::Base))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(title)
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(move || text_color_role(TextRole::Primary)),
                                        )
                                        .child(
                                            text(scope_label)
                                                .text_xs()
                                                .text_color(move || {
                                                    text_color_role(TextRole::Secondary)
                                                }),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_shrink_0()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .child(hotkey_badge(move || {
                                            store::desktop_keymap_label(&id_badge)
                                                .unwrap_or_else(|| "未绑定".to_owned())
                                        }))
                                        .child(action_sm(ButtonKind::Secondary, "改绑", move || {
                                            let current_raw = store::desktop_keymap().read(|reg| {
                                                reg.effective_shortcut(&id_start)
                                                    .unwrap_or_default()
                                                    .to_owned()
                                            });
                                            editing_action.set(Some(id_start.clone()));
                                            draft.set(current_raw);
                                            error_msg.set(None);
                                            conflict_shortcut.set(None);
                                            store::set_keymap_recording(true);
                                            input_ref_focus.focus();
                                        }))
                                        .child(action_sm(ButtonKind::Ghost, "重置", move || {
                                            if editing_action.get_untracked().as_deref()
                                                == Some(id_reset.as_str())
                                            {
                                                cancel_edit();
                                            }
                                            let _ = store::reset_desktop_shortcut(&id_reset);
                                        })),
                                ),
                        )
                        .child(when(
                            move || editing_action.get().as_deref() == Some(id_is_editing.as_str()),
                            move || {
                                let title_label = title_for_a11y.clone();
                                let apply_submit = apply_rebind;
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        text_field_reactive(
                                            move || draft.get(),
                                            "输入组合键 (如 ctrl+shift+r)".to_owned(),
                                            format!("输入 {title_label} 快捷键"),
                                            move |val| {
                                                draft.set(val.to_owned());
                                                error_msg.set(None);
                                                conflict_shortcut.set(None);
                                            },
                                        )
                                        .element_ref(&rebind_input_ref)
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .font_family(mono_font)
                                        .on_key_down(move |ev: &KeyEvent| {
                                            if ev.key == "Escape" {
                                                cancel_edit();
                                            }
                                        })
                                        .on_submit(move |_: &str| apply_submit()),
                                    )
                                    .child(action_sm(ButtonKind::Primary, "应用", apply_rebind))
                                    .child(action_sm(ButtonKind::Ghost, "取消", cancel_edit))
                            },
                        ))
                        .child(when(
                            move || {
                                editing_action.get().as_deref() == Some(id_is_editing_err.as_str())
                                    && error_msg.get().is_some()
                            },
                            move || {
                                view()
                                    .px_2p5()
                                    .py_1p5()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .rounded(move || radius_tier(RadiusTier::Sm))
                                    .border_1()
                                    .border_color(move || ValueTone::Warn.color().opacity(0.45))
                                    .bg(move || ValueTone::Warn.surface_color())
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .child(icons::svg_icon(
                                                icons::ALERT_TRIANGLE,
                                                13.0,
                                                move || ValueTone::Warn.foreground_color(),
                                            ))
                                            .child(
                                                text(move || error_msg.get().unwrap_or_default())
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .text_xs()
                                                    .text_color(move || {
                                                        ValueTone::Warn.foreground_color()
                                                    }),
                                            ),
                                    )
                                    .child(when(
                                        move || conflict_shortcut.get().is_some(),
                                        move || {
                                            action_sm(
                                                ButtonKind::Secondary,
                                                "替换冲突",
                                                replace_conflict,
                                            )
                                        },
                                    ))
                            },
                        ))
                })),
        )
}

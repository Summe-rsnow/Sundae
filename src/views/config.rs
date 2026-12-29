//! Configuration view: visual editor for `~/.config/scoop/config.json` (proxy presets,
//! GitHub token, Aria2 acceleration, Scoop mirror/branch, SQLite cache), Sundae desktop
//! preferences (`CloseBehavior`), and Bento desktop Keymap rebinding/conflict/reset UI.

use bento::keymap::KeymapScope;
use nsh_core::prelude::*;

use crate::store;
use crate::ui::{
    BorderRole, ButtonKind, RadiusTier, SurfaceRole, TextRole, ValueTone, action_disabled,
    action_sm, border_color, card, close_behavior_radio_group, icons, page_scroll_body,
    radius_tier, section_title_with_icon, setting_row, shortcut_recorder_button, status_badge,
    surface_color, text_color_role, text_field, toggle_switch,
};

pub fn config_view() -> impl IntoElement {
    cleanup(|| store::set_keymap_recording(false));

    let initial = untracked(store::scoop_config);
    let dirty = signal(false);
    let edit_gen = stored(0_u64);
    let mark_dirty = move || {
        edit_gen.replace(edit_gen.get().wrapping_add(1));
        dirty.set(true);
    };
    let proxy_input = signal(initial.proxy.unwrap_or_default());
    let token_input = signal(initial.gh_token.unwrap_or_default());
    let repo_input = signal(initial.scoop_repo);
    let branch_input = signal(initial.scoop_branch);
    let aria2_enabled = signal(initial.aria2_enabled);
    let aria2_split = signal(initial.aria2_split.to_string());
    let aria2_split_error = signal(Option::<String>::None);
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
        if let Some(err) = store::scoop_config_error() {
            store::notices().notify_bad(format!(
                "当前 Scoop 配置文件无法解析，已禁用覆盖保存：{err}"
            ));
            return;
        }

        let raw_split = aria2_split.get_untracked();
        let trimmed_split = raw_split.trim();
        let parsed_split = match trimmed_split.parse::<u32>() {
            Ok(n) if (1..=32).contains(&n) => n,
            _ => {
                let msg = "请输入 1 到 32 之间的整数".to_owned();
                aria2_split_error.set(Some(msg.clone()));
                store::notices().notify_bad(format!("Aria2 分块并发数无效：{msg}"));
                return;
            }
        };
        aria2_split_error.set(None);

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
        cfg.aria2_split = parsed_split;
        cfg.use_sqlite_cache = sqlite_cache.get_untracked();
        cfg.ignore_running_processes = ignore_running.get_untracked();

        let saved_gen = edit_gen.get();
        store::save_scoop_config_with_callback(cfg, move |succeeded| {
            if succeeded && edit_gen.get() == saved_gen {
                dirty.set(false);
            }
        });
    };

    view()
        .flex_1()
        .h_full()
        .gap_4()
        .child(
            // Header bar
            view()
                .px_5()
                .pt_5()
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
                .child(action_disabled(
                    ButtonKind::Primary,
                    "保存配置",
                    move || store::scoop_config_error().is_some(),
                    save,
                )),
        )
        .child(page_scroll_body(
            20.0,
            20.0,
            view()
                .w_full()
                .gap_4()
                .child(when(
                    move || store::scoop_config_error().is_some(),
                    move || {
                        view()
                            .p_3()
                            .gap_2()
                            .flex_row()
                            .items_center()
                            .rounded(move || radius_tier(RadiusTier::Md))
                            .border_1()
                            .border_color(move || ValueTone::Bad.color().opacity(0.45))
                            .bg(move || ValueTone::Bad.surface_color())
                            .child(icons::svg_icon(icons::ALERT_CIRCLE, 14.0, move || {
                                ValueTone::Bad.foreground_color()
                            }))
                            .child(
                                text(move || {
                                    format!(
                                        "配置文件读取失败，已禁用覆盖保存以防丢失原有设置（如 gh_token / proxy）：{}",
                                        store::scoop_config_error().unwrap_or_default()
                                    )
                                })
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .text_color(move || ValueTone::Bad.foreground_color()),
                            )
                            .child(action_sm(ButtonKind::Secondary, "重新加载", move || {
                                dirty.set(false);
                                store::reload_scoop_config();
                            }))
                    },
                ))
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
                                            mark_dirty();
                                            proxy_input.set(t.to_owned());
                                        },
                                    )
                                    .auto_correct(false)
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
                                                mark_dirty();
                                                proxy_input.set("none".to_owned());
                                            },
                                        ))
                                        .child(action_sm(
                                            ButtonKind::Secondary,
                                            "系统代理 (default)",
                                            move || {
                                                mark_dirty();
                                                proxy_input.set("default".to_owned());
                                            },
                                        ))
                                        .child(action_sm(
                                            ButtonKind::Secondary,
                                            "本地 7890 端口",
                                            move || {
                                                mark_dirty();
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
                                            mark_dirty();
                                            token_input.set(t.to_owned());
                                        },
                                    )
                                    .auto_correct(false)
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
                                    mark_dirty();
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
                                                mark_dirty();
                                                aria2_split_error.set(None);
                                                aria2_split.set(t.to_owned());
                                            },
                                        )
                                        .auto_correct(false)
                                        .label("Aria2 分块并发数"),
                                    ),
                                )
                                .child(when(
                                    move || aria2_split_error.get().is_some(),
                                    move || {
                                        text(move || aria2_split_error.get().unwrap_or_default())
                                            .text_xs()
                                            .text_color(move || ValueTone::Bad.foreground_color())
                                    },
                                )),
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
                                            mark_dirty();
                                            repo_input.set(t.to_owned());
                                        },
                                    )
                                    .auto_correct(false)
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
                                                mark_dirty();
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
                                                mark_dirty();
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
                                                        mark_dirty();
                                                        branch_input.set(t.to_owned());
                                                    },
                                                )
                                                .auto_correct(false)
                                                .label("Scoop 分支"),
                                            ),
                                        )
                                        .child(action_sm(
                                            ButtonKind::Secondary,
                                            "master (稳定)",
                                            move || {
                                                mark_dirty();
                                                branch_input.set("master".to_owned());
                                            },
                                        ))
                                        .child(action_sm(
                                            ButtonKind::Secondary,
                                            "develop (预览)",
                                            move || {
                                                mark_dirty();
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
                                    mark_dirty();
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
                                    mark_dirty();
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
                    // Section 6: Bento Desktop Keymap Recorder & Reset (`ISSUE-004`)
                    config_keymap_section(),
                ),
        ))
}

fn config_keymap_section() -> impl IntoElement {
    let keymap = store::desktop_keymap();
    let actions_meta: Vec<(String, String, &'static str)> = keymap.read(|reg| {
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
                .child(action_sm(
                    ButtonKind::Ghost,
                    "恢复全部默认",
                    move || {
                        store::set_keymap_recording(false);
                        store::reset_all_desktop_shortcuts();
                    },
                )),
        )
        .child(
            view().gap_1p5().children(actions_meta.into_iter().map(
                move |(action_id, title, scope_label)| {
                    view()
                        .test_id(&format!("keymap-row-{action_id}"))
                        .px_3()
                        .py_2()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .rounded(move || radius_tier(RadiusTier::Md))
                        .border_1()
                        .border_color(move || border_color(BorderRole::Subtle))
                        .bg(move || surface_color(SurfaceRole::Base))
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
                                        .text_color(move || text_color_role(TextRole::Secondary)),
                                ),
                        )
                        .child(shortcut_recorder_button(
                            keymap,
                            action_id,
                            store::persist_desktop_keymap,
                        ))
                },
            )),
        )
}

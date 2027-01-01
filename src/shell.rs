//! Desktop application shell for Sundae:
//! - 48px hidden title bar (`bento::shell::title_bar_shell`) with brand mark, version pill,
//!   live Scoop status summary, spinning refresh action, terminal drawer toggle, and theme switcher
//! - 212px left sidebar navigation (`bento::ui::sidebar_nav_item`)
//! - Main workspace hosting the active view + collapsible bottom virtualized terminal drawer (§06)
//! - System tray, close-button interception (`CloseBehavior`), Bento Desktop Keymap, floating toasts

use bento::keymap::{actions as keymap_actions, bind_desktop_keymap};
use bento::motion::{
    MotionToken, NAVIGATION_MS, NAVIGATION_SHIFT_PT, PRESS_SCALE, effective_duration_for,
    effective_scale, is_reduced_motion, trigger_layout_animation,
};
use bento::shell::{
    WindowProgressState, autostart_tray_item, bind_aux_navigation, bind_close_handler,
    clear_window_progress, close_behavior_submenu, confirm_close_dialog, register_quit_cleanup,
    remember_window_placement, restore_and_focus_window, set_window_progress,
    title_bar_autostart_toggle, title_bar_brand_clickable, title_bar_right_with_theme,
    title_bar_shell, toggle_window_fullscreen,
};
use nsh_base::{button as base_button, theme};
use nsh_core::element::desktop::{MenuItem, Tray, WindowRef, current_window, quit, set_tray, tray};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::dialogs;
use crate::store::{self, InstalledFilterMode, Route};
use crate::ui::{
    BorderRole, ButtonKind, ControlDensity, ControlRole, IconKind, RadiusTier, SurfaceRole,
    TextRole, ValueTone, action_busy, border_color, card, color, control_color, focus_ring, icons,
    radius_tier, sidebar_nav_item, status_badge, surface_color, terminal_drawer, text_color_role,
};
use crate::views;

/// Root desktop screen of Sundae.
pub fn screen() -> impl IntoElement {
    let win = current_window();
    remember_window_placement(win.clone(), 880.0, 600.0);
    let close_confirm_open = signal(false);
    let discover_search_ref = element_ref();
    let installed_search_ref = element_ref();

    // Background task poller, quit cleanup & floating toast auto-dismiss effect
    store::start_task_poller();
    store::notices().install_auto_dismiss();
    register_quit_cleanup(store::shutdown_task_queue);
    cleanup(store::shutdown_task_queue);

    let any_dialog_open = move || {
        close_confirm_open.get()
            || store::about_open()
            || store::detail_target().is_some()
            || store::uninstall_target().is_some()
            || store::remove_bucket_target().is_some()
    };

    // Bento Desktop Keymap (`app.settings` Ctrl+,, `search.focus` Ctrl+F, `app.refresh` Ctrl+R,
    // `navigation.back` Alt+Left, `window.fullscreen` Alt+Enter, `terminal.toggle` Ctrl+J).
    // Honors `When::Auto` IME protection, recording isolation, and modal isolation.
    let win_keymap = win.clone();
    bind_desktop_keymap(
        store::desktop_keymap(),
        || vec!["main".to_owned()],
        any_dialog_open,
        move |action_id| match action_id {
            keymap_actions::APP_SETTINGS => store::set_route(Route::Config),
            keymap_actions::SEARCH_FOCUS => {
                if store::is_missing_scoop() {
                    return;
                }
                match store::active_route() {
                    Route::Discover => {
                        discover_search_ref.focus();
                        let len = store::search_query_untracked().encode_utf16().count() as u32;
                        discover_search_ref.set_selection(0, len);
                    }
                    Route::Installed => {
                        installed_search_ref.focus();
                        let len = store::installed_filter_untracked().encode_utf16().count() as u32;
                        installed_search_ref.set_selection(0, len);
                    }
                    Route::Buckets | Route::Config => {
                        store::request_pending_search_focus(true);
                        store::set_route(Route::Discover);
                    }
                }
            }
            keymap_actions::APP_REFRESH => store::refresh_all(),
            keymap_actions::NAVIGATION_BACK => store::navigate_back(),
            keymap_actions::WINDOW_FULLSCREEN => toggle_window_fullscreen(&win_keymap),
            store::ACTION_TOGGLE_TERMINAL => store::toggle_terminal(),
            _ => {}
        },
    );

    // Escape prioritizes canceling keymap recording before dismissing modal dialogs.
    on_key_with(
        "escape",
        KeyOptions {
            when: When::Always,
            ..Default::default()
        },
        move |_| {
            if store::is_keymap_recording() {
                store::set_keymap_recording(false);
            } else if close_confirm_open.get_untracked() {
                close_confirm_open.set(false);
            } else {
                let _ = store::dismiss_top_dialog();
            }
        },
    );

    // Window close-button interception honoring CloseBehavior
    bind_close_handler(win.clone(), store::close_behavior_untracked, move || {
        close_confirm_open.set(true);
    });

    // Mirror Scoop indexing and task-queue progress onto the OS taskbar / Dock.
    // Defer window commands out of the effect because NSH 0.12.0 updates `Target::Own`'s
    // pre-mount command queue signal inside `desktop.rs` before the window mounts.
    let win_progress = win.clone();
    let progress_applied = stored(false);
    effect(move || {
        let progress = store::taskbar_progress();
        if progress == store::TaskbarProgress::None && !progress_applied.get() {
            return;
        }
        progress_applied.replace(progress != store::TaskbarProgress::None);
        let win_task = win_progress.clone();
        spawn(async move {
            match progress {
                store::TaskbarProgress::None => clear_window_progress(&win_task),
                store::TaskbarProgress::Indeterminate => {
                    set_window_progress(&win_task, WindowProgressState::Indeterminate, None);
                }
                store::TaskbarProgress::Normal(fraction) => {
                    set_window_progress(&win_task, WindowProgressState::Normal, Some(fraction));
                }
                store::TaskbarProgress::Error => {
                    set_window_progress(&win_task, WindowProgressState::Error, Some(1.0));
                }
            }
        });
    });
    let win_progress_cleanup = win.clone();
    cleanup(move || clear_window_progress(&win_progress_cleanup));

    // System tray refreshed on demand via `on_menu_open` (zero reactive rebuilds).
    set_tray(build_sundae_tray(win.clone()));
    cleanup(|| set_tray(None));

    view()
        .flex_1()
        .relative()
        .bg(move || surface_color(SurfaceRole::Base))
        .child(title_bar())
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(sidebar())
                .child(workspace(discover_search_ref, installed_search_ref)),
        )
        // Floating bottom notice toast (hidden while modal dialogs are open)
        .child(store::notices().overlay(move || !any_dialog_open()))
        // Modal overlays
        .child(dialogs::package_detail_overlay())
        .child(dialogs::confirm_uninstall_overlay())
        .child(dialogs::confirm_remove_bucket_overlay())
        .child(dialogs::about_dialog_overlay())
        .child(when(
            move || close_confirm_open.get(),
            move || {
                confirm_close_dialog(
                    close_confirm_open,
                    win.clone(),
                    crate::APP_META.name,
                    store::set_close_behavior,
                )
            },
        ))
}

fn build_sundae_tray(win_tray: WindowRef) -> Tray {
    let behavior = store::close_behavior_untracked();
    let show_win = win_tray.clone();
    let show_win_click = win_tray.clone();
    let updates_win = win_tray.clone();
    let about_win = win_tray.clone();
    let open_win = win_tray;

    tray()
        .icon(icons::tray_icon_src())
        .tooltip(format!("Sundae v{} — Scoop 包管理器", crate::APP_VERSION))
        .on_click(move |_| restore_and_focus_window(&show_win_click))
        .on_menu_open(move || {
            set_tray(build_sundae_tray(open_win.clone()));
        })
        .menu([
            MenuItem::new("显示主窗口").on_select(move || restore_and_focus_window(&show_win)),
            MenuItem::new("检查软件更新").on_select(move || {
                restore_and_focus_window(&updates_win);
                store::set_installed_filter_mode(InstalledFilterMode::Updatable);
                store::set_route(Route::Installed);
                store::refresh_all();
            }),
            MenuItem::new("关于与检查更新…").on_select(move || {
                restore_and_focus_window(&about_win);
                store::set_about_open(true);
            }),
            MenuItem::separator(),
            autostart_tray_item(),
            close_behavior_submenu(behavior, store::set_close_behavior),
            MenuItem::separator(),
            MenuItem::new("退出 Sundae").on_select(quit),
        ])
}

fn title_bar() -> impl IntoElement {
    let left = title_bar_brand_clickable(crate::APP_META, || store::set_about_open(true));

    let center = view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            text(move || {
                if store::is_missing_scoop() {
                    "未检测到本地 Scoop 环境".to_owned()
                } else if store::is_indexing() {
                    "正在后台扫描本地 Bucket 索引…".to_owned()
                } else {
                    format!(
                        "已安装 {} · 可更新 {} · {} 个源",
                        store::installed_count(),
                        store::updates_count(),
                        store::bucket_count()
                    )
                }
            })
            .number_of_lines(1)
            .text_xs()
            .tabular_nums()
            .text_color(move || text_color_role(TextRole::Secondary)),
        )
        .child(when(store::is_task_running, || {
            status_badge(
                move || store::running_task_label().unwrap_or_else(|| "任务执行中".to_owned()),
                ValueTone::Warn,
            )
        }));

    let right_actions = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(title_bar_autostart_toggle())
        .child(crate::ui::icon_action_spinning_with_tip(
            IconKind::Secondary,
            icons::REFRESH,
            "刷新索引",
            move || match store::desktop_keymap_label(keymap_actions::APP_REFRESH) {
                Some(label) => SharedString::from(format!("刷新 Scoop 索引 ({label})")),
                None => SharedString::from("刷新 Scoop 索引"),
            },
            store::is_indexing,
            store::is_indexing,
            store::refresh_all,
        ))
        .child(crate::ui::icon_action_with_tip(
            IconKind::Secondary,
            icons::TERMINAL,
            "切换终端抽屉",
            move || {
                let prefix = if store::terminal_open() {
                    "收起终端抽屉"
                } else {
                    "展开终端抽屉"
                };
                match store::desktop_keymap_label(store::ACTION_TOGGLE_TERMINAL) {
                    Some(label) => SharedString::from(format!("{prefix} ({label})")),
                    None => SharedString::from(prefix),
                }
            },
            || false,
            store::toggle_terminal,
        ));

    let right = title_bar_right_with_theme(right_actions, store::theme_mode, store::set_theme_mode);

    title_bar_shell(48.0, left, center, right).bg(move || theme().sidebar)
}

fn sidebar() -> impl IntoElement {
    view()
        .w(px(212.0))
        .flex_shrink_0()
        .h_full()
        .bg(move || theme().sidebar)
        .border_r_1()
        .border_color(move || color("sidebar-border"))
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(sidebar_nav_item(
                    move || store::active_route() == Route::Discover,
                    icons::COMPASS,
                    "探索",
                    || None,
                    || store::set_route(Route::Discover),
                ))
                .child(sidebar_nav_item(
                    move || store::active_route() == Route::Installed,
                    icons::PACKAGE,
                    "已安装",
                    || {
                        let count = store::updates_count();
                        if count > 0 { Some(count) } else { None }
                    },
                    || store::set_route(Route::Installed),
                ))
                .child(sidebar_nav_item(
                    move || store::active_route() == Route::Buckets,
                    icons::DATABASE,
                    "仓库源",
                    || Some(store::bucket_count()),
                    || store::set_route(Route::Buckets),
                ))
                .child(sidebar_nav_item(
                    move || store::active_route() == Route::Config,
                    icons::SETTINGS,
                    "选项配置",
                    || None,
                    || store::set_route(Route::Config),
                )),
        )
        .child(
            // Sidebar footer: Terminal status toggle using Motion 2.0 `H` + `P`
            base_button()
                .on_press(store::toggle_terminal)
                .selected(store::terminal_open)
                .accessibility_label("切换任务执行终端")
                .w_full()
                .h(px(ControlDensity::Standard.control_height()))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .rounded(move || radius_tier(RadiusTier::Md))
                .border_1()
                .border_color(move || {
                    if store::terminal_open() {
                        theme().primary.opacity(0.45)
                    } else {
                        border_color(BorderRole::Subtle)
                    }
                })
                .bg(move || {
                    if store::terminal_open() {
                        control_color(ControlRole::Selected)
                    } else {
                        surface_color(SurfaceRole::Raised)
                    }
                })
                .hover(move |s| {
                    s.bg(move || {
                        if store::terminal_open() {
                            control_color(ControlRole::Selected)
                        } else {
                            control_color(ControlRole::Hover)
                        }
                    })
                })
                .active(|s| s.scale(move || effective_scale(PRESS_SCALE)))
                .transition()
                .ease_out()
                .duration(move || effective_duration_for(MotionToken::Hover))
                .focus_visible(focus_ring)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icons::svg_icon(icons::TERMINAL, 14.0, move || {
                            if store::terminal_open() {
                                theme().accent_foreground
                            } else {
                                text_color_role(TextRole::Secondary)
                            }
                        }))
                        .child(
                            text(move || {
                                let pending = store::pending_task_count();
                                if store::is_task_running() {
                                    if pending > 1 {
                                        format!("执行中 ({pending})")
                                    } else {
                                        "任务执行中".to_owned()
                                    }
                                } else {
                                    "任务终端".to_owned()
                                }
                            })
                            .text_xs()
                            .tabular_nums()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if store::terminal_open() {
                                    theme().accent_foreground
                                } else {
                                    text_color_role(TextRole::Primary)
                                }
                            }),
                        ),
                )
                .child(
                    view()
                        .size_2()
                        .rounded(move || radius_tier(RadiusTier::Full))
                        .bg(move || {
                            if store::is_task_running() {
                                ValueTone::Warn.color()
                            } else {
                                ValueTone::Ok.color()
                            }
                        }),
                ),
        )
}

fn workspace(
    discover_search_ref: ElementRef,
    installed_search_ref: ElementRef,
) -> impl IntoElement {
    let show_missing = move || store::is_missing_scoop() && store::active_route() != Route::Config;

    // Motion 2.0 `N` page fade + subtle vertical shift on route switches (skipped on mount & reduced motion).
    let nav_opacity = animated_value(1.0);
    let nav_y = animated_value(0.0);
    let prev_route = stored(untracked(store::active_route));
    effect(move || {
        let current = store::active_route();
        let changed = prev_route.replace(current) != current;
        if is_reduced_motion() {
            nav_opacity.set(1.0);
            nav_y.set(0.0);
        } else if changed {
            nav_opacity.set(0.0);
            nav_y.set(NAVIGATION_SHIFT_PT);
            nav_opacity.timing(1.0, NAVIGATION_MS, Easing::EaseOut);
            nav_y.timing(0.0, NAVIGATION_MS, Easing::EaseOut);
        }
    });

    // Motion 2.0 `L` layout adjustment when toggling the bottom terminal drawer.
    let prev_terminal = stored(untracked(store::terminal_open));
    effect(move || {
        let open = store::terminal_open();
        if prev_terminal.replace(open) != open {
            trigger_layout_animation(MotionToken::Layout);
        }
    });

    bind_aux_navigation(
        view()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .bg(move || surface_color(SurfaceRole::Base))
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .bind_opacity(&nav_opacity)
                    .bind_translate_y(&nav_y)
                    .child(when(show_missing, missing_scoop_view))
                    .child(when(
                        move || !show_missing() && store::active_route() == Route::Discover,
                        move || views::discover_view(discover_search_ref),
                    ))
                    .child(when(
                        move || !show_missing() && store::active_route() == Route::Installed,
                        move || views::installed_view(installed_search_ref),
                    ))
                    .child(when(
                        move || !show_missing() && store::active_route() == Route::Buckets,
                        views::buckets_view,
                    ))
                    .child(when(
                        move || store::active_route() == Route::Config,
                        views::config_view,
                    )),
            )
            .child(when(store::terminal_open, terminal_drawer)),
        store::navigate_back,
        || {},
    )
}

fn missing_scoop_view() -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .p_8()
        .child(
            card()
                .max_w(px(520.0))
                .p_6()
                .gap_4()
                .items_center()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icons::svg_icon(icons::ALERT_TRIANGLE, 20.0, move || {
                            ValueTone::Warn.color()
                        }))
                        .child(
                            text("未检测到本地 Scoop 环境")
                                .role(AccessibilityRole::Header)
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || text_color_role(TextRole::Primary)),
                        ),
                )
                .child(
                    text(move || {
                        format!(
                            "Sundae 需要依赖本地已安装的 Scoop 包管理器。未在 {} 找到 apps 或 buckets 目录。",
                            store::scoop_root_display()
                        )
                    })
                    .text_xs()
                    .text_color(move || text_color_role(TextRole::Secondary)),
                )
                .child(
                    view()
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded(move || radius_tier(RadiusTier::Md))
                        .border_1()
                        .border_color(move || border_color(BorderRole::Subtle))
                        .bg(move || surface_color(SurfaceRole::Inset))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            text("irm get.scoop.sh | iex")
                                .text_xs()
                                .font_family(crate::ui::mono_font)
                                .text_color(move || text_color_role(TextRole::Primary)),
                        )
                        .child(crate::ui::action_sm(ButtonKind::Secondary, "复制安装命令", || {
                            store::copy_to_clipboard(
                                "irm get.scoop.sh | iex",
                                "已复制 Scoop 安装命令",
                            );
                        })),
                )
                .child(action_busy(
                    ButtonKind::Primary,
                    move || {
                        if store::is_indexing() {
                            "检测中…"
                        } else {
                            "重新检测环境"
                        }
                    },
                    store::is_indexing,
                    store::refresh_all,
                )),
        )
}

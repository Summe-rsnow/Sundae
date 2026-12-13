//! Collapsible bottom real-time Scoop command terminal drawer (§06).
//!
//! Uses `list` with stable `LogLine.id` keys, zero per-row local signals,
//! Bento 2.0 semantic roles, and §06 scroll-position preservation: continuous log
//! appends follow the tail only while the user is pinned to the bottom, never
//! yanking scroll position when the user scrolls up to inspect earlier output,
//! and surfacing a floating jump-to-bottom action with unread line count.

use std::time::{Duration, Instant};

use bento::motion::{effective_duration_for, effective_scale, MotionToken, PRESS_SCALE};
use nsh_base::{button as base_button, theme};
use nsh_core::prelude::*;

use crate::store;
use crate::ui::{
    action_sm, action_sm_disabled, border_color, color, control_color, focus_ring, icons,
    mono_font, radius_tier, status_badge, surface_color, text_color_role, BorderRole, ButtonKind,
    ControlDensity, ControlRole, RadiusTier, SurfaceRole, TextRole, ValueTone,
};

/// Collapsible terminal output panel mounted at the bottom of the workspace.
pub fn terminal_drawer() -> impl IntoElement {
    let list_ref = element_ref();
    let auto_follow = signal(true);
    let unseen_count = signal(0_usize);
    let prev_log_seq = stored(untracked(store::log_seq));
    let suppress_scroll_until = stored(Option::<Instant>::None);

    // Follow tail only when `auto_follow` is true; preserve user scroll position otherwise (§06).
    effect(move || {
        let seq = store::log_seq();
        let count = store::log_count();
        let prev = prev_log_seq.replace(seq);
        if count == 0 {
            auto_follow.set(true);
            unseen_count.set(0);
            return;
        }
        let added = seq.saturating_sub(prev) as usize;
        if added == 0 {
            return;
        }
        if auto_follow.get_untracked() {
            suppress_scroll_until.replace(Some(Instant::now() + Duration::from_millis(80)));
            list_ref.scroll_to_end(false);
            unseen_count.set(0);
        } else {
            unseen_count.update(|n| *n = n.saturating_add(added));
        }
    });

    let jump_to_bottom = move || {
        auto_follow.set(true);
        unseen_count.set(0);
        suppress_scroll_until.replace(Some(Instant::now() + Duration::from_millis(80)));
        list_ref.scroll_to_end(false);
    };

    view()
        .test_id("terminal-drawer")
        .w_full()
        .h(px(236.0))
        .bg(move || color("terminal"))
        .border_t_1()
        .border_color(move || color("terminal-border"))
        .child(
            // Drawer Header Bar
            view()
                .h(px(38.0))
                .px_4()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .bg(move || surface_color(SurfaceRole::Raised))
                .border_b_1()
                .border_color(move || color("terminal-border"))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icons::svg_icon(icons::TERMINAL, 14.0, move || {
                            text_color_role(TextRole::Secondary)
                        }))
                        .child(
                            text("任务执行终端")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || text_color_role(TextRole::Primary)),
                        )
                        .child(when(store::is_task_running, || {
                            status_badge(
                                move || {
                                    store::running_task_label()
                                        .unwrap_or_else(|| "执行中".to_owned())
                                },
                                ValueTone::Warn,
                            )
                        }))
                        .child(when(
                            move || !store::is_task_running(),
                            || status_badge("就绪", ValueTone::Neutral),
                        ))
                        .child(when(
                            move || store::log_count() > 0,
                            move || {
                                text(move || format!("{} 行", store::log_count()))
                                    .text_xs()
                                    .tabular_nums()
                                    .text_color(move || text_color_role(TextRole::Secondary))
                            },
                        )),
                )
                .child(
                    view()
                        .flex_shrink_0()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(action_sm_disabled(
                            ButtonKind::Destructive,
                            "停止任务",
                            move || !store::is_task_running(),
                            store::cancel_current_task,
                        ))
                        .child(action_sm_disabled(
                            ButtonKind::Ghost,
                            "清空",
                            move || store::log_count() == 0,
                            store::clear_logs,
                        ))
                        .child(action_sm(ButtonKind::Secondary, "收起", || {
                            store::set_terminal_open(false)
                        })),
                ),
        )
        .child(
            // Virtualized real-time log stream + floating jump-to-bottom prompt
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .child(
                    list(store::log_count, move |at| {
                        let entry = computed(move || store::log_at(at.index()));
                        view()
                            .w_full()
                            .px_4()
                            .py(px(2.0))
                            .child(
                                text(move || {
                                    entry.with(|line| {
                                        line.as_ref().map(|l| l.text.clone()).unwrap_or_default()
                                    })
                                })
                                .text_xs()
                                .font_family(mono_font)
                                .text_color(move || {
                                    if entry.with(|line| line.as_ref().is_some_and(|l| l.is_err)) {
                                        theme().destructive
                                    } else {
                                        color("terminal-foreground")
                                    }
                                }),
                            )
                    })
                    .keys(store::log_ids)
                    .estimated_item_size(px(20.0))
                    .content_padding(px(8.0))
                    .initial_scroll_at_end()
                    .empty(
                        view()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .p_6()
                            .child(
                                text("等待任务执行… 安装、更新、卸载或同步仓库源时，实时日志将在此显示。")
                                    .text_xs()
                                    .text_color(move || text_color_role(TextRole::Secondary)),
                            ),
                    )
                    .on_scroll_drag_start(move |_: &Point<Points>| {
                        suppress_scroll_until.replace(None);
                    })
                    .on_scroll(move |e: &ScrollEvent| {
                        if suppress_scroll_until
                            .get()
                            .is_some_and(|until| Instant::now() < until)
                        {
                            return;
                        }
                        let max_scroll = (e.content_size.height.0 - e.size.height.0).max(0.0);
                        let at_bottom = max_scroll <= 4.0 || e.offset.y.0 >= max_scroll - 20.0;
                        if at_bottom {
                            if !auto_follow.get_untracked() {
                                auto_follow.set(true);
                            }
                            if unseen_count.get_untracked() > 0 {
                                unseen_count.set(0);
                            }
                        } else if auto_follow.get_untracked() {
                            auto_follow.set(false);
                        }
                    })
                    .test_id("terminal-log-list")
                    .flex_1()
                    .element_ref(&list_ref),
                )
                .child(when(
                    move || !auto_follow.get() && store::log_count() > 0,
                    move || {
                        view()
                            .absolute()
                            .bottom_3()
                            .right_4()
                            .child(
                                base_button()
                                    .test_id("terminal-jump-bottom")
                                    .on_press(jump_to_bottom)
                                    .accessibility_label(move || {
                                        let unseen = unseen_count.get();
                                        if unseen > 0 {
                                            Some(SharedString::from(format!(
                                                "{unseen} 条新消息，跳至底部"
                                            )))
                                        } else {
                                            Some(SharedString::from("跳至底部"))
                                        }
                                    })
                                    .h(px(ControlDensity::Compact.control_height()))
                                    .px_3()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .rounded(move || radius_tier(RadiusTier::Full))
                                    .border_1()
                                    .border_color(move || {
                                        if unseen_count.get() > 0 {
                                            theme().primary
                                        } else {
                                            border_color(BorderRole::Strong)
                                        }
                                    })
                                    .bg(move || surface_color(SurfaceRole::Overlay))
                                    .hover(|s| s.bg(move || control_color(ControlRole::Hover)))
                                    .active(|s| s.scale(move || effective_scale(PRESS_SCALE)))
                                    .transition()
                                    .ease_out()
                                    .duration(move || effective_duration_for(MotionToken::Hover))
                                    .focus_visible(focus_ring)
                                    .shadow_md()
                                    .child(icons::svg_icon(
                                        icons::ARROW_DOWN,
                                        13.0,
                                        move || {
                                            if unseen_count.get() > 0 {
                                                theme().primary
                                            } else {
                                                text_color_role(TextRole::Primary)
                                            }
                                        },
                                    ))
                                    .child(
                                        text(move || {
                                            let unseen = unseen_count.get();
                                            if unseen > 0 {
                                                format!("{unseen} 条新消息 · 跳至底部")
                                            } else {
                                                "跳至底部".to_owned()
                                            }
                                        })
                                        .text_xs()
                                        .tabular_nums()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || {
                                            if unseen_count.get() > 0 {
                                                theme().primary
                                            } else {
                                                text_color_role(TextRole::Primary)
                                            }
                                        }),
                                    ),
                            )
                    },
                )),
        )
}

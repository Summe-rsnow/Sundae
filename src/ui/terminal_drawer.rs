//! Collapsible bottom real-time Scoop command terminal drawer (§06).
//!
//! Uses `list` with stable `LogLine.id` keys, zero per-row local signals,
//! Bento 2.0 semantic roles, and §06 scroll-position preservation: continuous log
//! appends follow the tail only while the user is pinned to the bottom, never
//! yanking scroll position when the user scrolls up to inspect earlier output,
//! and surfacing a floating jump-to-bottom action with unread line count.

use std::time::{Duration, Instant};

use bento::motion::{MotionToken, PRESS_SCALE, effective_duration_for, effective_scale};
use nsh_base::{button as base_button, theme};
use nsh_core::prelude::*;

use crate::store;
use crate::ui::{
    BorderRole, ButtonKind, ControlDensity, ControlRole, RadiusTier, SurfaceRole, TextRole,
    ValueTone, action_sm, action_sm_disabled, border_color, color, control_color, focus_ring,
    icons, mono_font, radius_tier, status_badge, surface_color, text_color_role,
};

/// Unified bottom-pinning tolerance shared by native `List::follow_end` and `on_scroll`.
const FOLLOW_END_THRESHOLD_PX: f32 = 24.0;

/// Determines whether an `on_scroll` event should keep `auto_follow` pinned at the tail.
pub(crate) fn should_keep_auto_follow(
    at_bottom: bool,
    y: f32,
    prev_y: f32,
    max_scroll: f32,
    prev_max: f32,
    trimmed_recently: bool,
) -> bool {
    if at_bottom {
        return true;
    }
    // When front lines were trimmed (>2,500 line cap), `max_scroll` may shrink and clamp `y`
    // downward before `follow_end` settles at the tail; keep following unless the user scrolled
    // further away from the bottom (user drag start already clears `trimmed_recently`).
    if trimmed_recently {
        if y >= prev_y - 0.5 {
            return true;
        }
        if max_scroll < prev_max - 0.5 {
            let prev_dist = (prev_max - prev_y).max(0.0);
            let curr_dist = (max_scroll - y).max(0.0);
            if curr_dist <= prev_dist + 2.0 {
                return true;
            }
        }
    }
    max_scroll > prev_max + 0.5 && y >= prev_y - 0.5
}

/// Collapsible terminal output panel mounted at the bottom of the workspace.
pub fn terminal_drawer() -> impl IntoElement {
    let list_ref = element_ref();
    let auto_follow = signal(true);
    let unseen_count = signal(0_usize);
    let prev_log_seq = stored(untracked(store::log_seq));
    let prev_trim_seq = stored(untracked(store::log_trim_seq));
    let trim_settle_until = stored(Option::<Instant>::None);
    let pending_jump_bottom = stored(false);
    let suppress_scroll_until = stored(Option::<Instant>::None);
    let last_scroll_y = stored(0.0_f32);
    let last_max_scroll = stored(0.0_f32);

    // Follow tail only when `auto_follow` is true; preserve user scroll position otherwise (§06).
    effect(move || {
        let seq = store::log_seq();
        let trim_seq = store::log_trim_seq();
        let count = store::log_count();
        let prev = prev_log_seq.replace(seq);
        let prev_trim = prev_trim_seq.replace(trim_seq);
        if count == 0 {
            auto_follow.set(true);
            unseen_count.set(0);
            pending_jump_bottom.replace(false);
            trim_settle_until.replace(None);
            suppress_scroll_until.replace(None);
            last_scroll_y.replace(0.0);
            last_max_scroll.replace(0.0);
            return;
        }
        if trim_seq != prev_trim && auto_follow.get_untracked() {
            trim_settle_until.replace(Some(Instant::now() + Duration::from_millis(250)));
        }
        let added = seq.saturating_sub(prev) as usize;
        if added == 0 {
            return;
        }
        if auto_follow.get_untracked() {
            unseen_count.set(0);
        } else {
            unseen_count.update(|n| *n = n.saturating_add(added));
        }
    });

    let jump_to_bottom = move || {
        auto_follow.set(true);
        unseen_count.set(0);
        pending_jump_bottom.replace(true);
        suppress_scroll_until.replace(Some(Instant::now() + Duration::from_millis(200)));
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
                    .follow_end(move || {
                        auto_follow.get().then_some(px(FOLLOW_END_THRESHOLD_PX))
                    })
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
                        pending_jump_bottom.replace(false);
                        suppress_scroll_until.replace(None);
                        trim_settle_until.replace(None);
                    })
                    .on_scroll(move |e: &ScrollEvent| {
                        let y = e.offset.y.0;
                        let max_scroll = (e.content_size.height.0 - e.size.height.0).max(0.0);
                        let prev_y = last_scroll_y.replace(y);
                        let prev_max = last_max_scroll.replace(max_scroll);

                        let now = Instant::now();
                        let at_bottom =
                            max_scroll <= 4.0 || y >= max_scroll - FOLLOW_END_THRESHOLD_PX;
                        if at_bottom {
                            pending_jump_bottom.replace(false);
                            suppress_scroll_until.replace(None);
                            if !auto_follow.get_untracked() {
                                auto_follow.set(true);
                            }
                            if unseen_count.get_untracked() > 0 {
                                unseen_count.set(0);
                            }
                            return;
                        }
                        if pending_jump_bottom.get()
                            && suppress_scroll_until
                                .get()
                                .is_some_and(|until| now < until)
                        {
                            return;
                        }
                        pending_jump_bottom.replace(false);
                        if auto_follow.get_untracked() {
                            let trimmed_recently =
                                trim_settle_until.get().is_some_and(|until| now < until);
                            if !should_keep_auto_follow(
                                false,
                                y,
                                prev_y,
                                max_scroll,
                                prev_max,
                                trimmed_recently,
                            ) {
                                auto_follow.set(false);
                            }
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

#[cfg(test)]
mod tests {
    use super::should_keep_auto_follow;

    #[test]
    fn auto_follow_stays_pinned_when_buffer_trims_front_lines() {
        // After draining 500 lines from >2500 buffer, `max_scroll` shrinks and `y` clamps
        // downward while keeping distance from bottom intact.
        assert!(should_keep_auto_follow(
            false, 760.0, 960.0, 800.0, 1000.0, true
        ));
        // Also stays pinned when `y` stays flat while `max_scroll` shrinks right after trim.
        assert!(should_keep_auto_follow(
            false, 900.0, 900.0, 950.0, 1000.0, true
        ));
        // Without a trim event, non-growing `max_scroll` away from bottom detaches follow.
        assert!(!should_keep_auto_follow(
            false, 760.0, 960.0, 800.0, 1000.0, false
        ));
        assert!(!should_keep_auto_follow(
            false, 900.0, 900.0, 950.0, 1000.0, false
        ));
        // Scrolling upward (increasing distance from bottom) detaches follow even right after a trim.
        assert!(!should_keep_auto_follow(
            false, 800.0, 900.0, 950.0, 1000.0, true
        ));
        // At bottom always stays pinned.
        assert!(should_keep_auto_follow(
            true, 950.0, 950.0, 950.0, 1000.0, false
        ));
    }
}

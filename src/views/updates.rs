//! Updates center view: virtualized list comparing installed versions against
//! scanned bucket manifests, with one-click per-app update and "Update All".

use bento::motion::{effective_duration_for, MotionToken};
use nsh_base::button as base_button;
use nsh_core::prelude::*;

use crate::scoop::process::ScoopOp;
use crate::store;
use crate::ui::{
    action_busy, action_disabled, action_sm, border_color, empty_state_with_action, focus_ring,
    icons, radius_tier, status_badge, surface_color, text_color_role, BorderRole, ButtonKind,
    RadiusTier, SurfaceRole, TextRole, ValueTone,
};

pub fn updates_view() -> impl IntoElement {
    let updates = computed(store::updates);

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
                            text("更新中心")
                                .role(AccessibilityRole::Header)
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || text_color_role(TextRole::Primary)),
                        )
                        .child(when(
                            move || updates.with(|u| !u.is_empty()),
                            move || {
                                status_badge(
                                    move || format!("{} 项待更新", updates.with(Vec::len)),
                                    ValueTone::Warn,
                                )
                            },
                        ))
                        .child(when(
                            move || updates.with(Vec::is_empty),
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
                                move || updates.with(Vec::is_empty),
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
            // Virtualized updates list (zero per-row local signals, Motion 2.0 `H` hover)
            list(move || updates.with(Vec::len), move |at| {
                let item = computed(move || updates.with(|list| list.get(at.index()).cloned()));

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
                    .border_color(move || border_color(BorderRole::Subtle))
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
                                Some(SharedString::from(item.with(|u| {
                                    u.as_ref()
                                        .map(|x| {
                                            format!(
                                                "查看 {} 更新详情（{} 到 {}）",
                                                x.name, x.current_version, x.latest_version
                                            )
                                        })
                                        .unwrap_or_default()
                                })))
                            })
                            .on_press(move || {
                                if let Some(u) = item.get_untracked() {
                                    if let Some(manifest) =
                                        store::find_manifest(&u.name, Some(&u.bucket))
                                    {
                                        store::open_package_detail(manifest);
                                    } else {
                                        store::notices().notify_info(format!(
                                            "未在当前 Bucket 索引中找到 {} 的清单详情",
                                            u.name
                                        ));
                                    }
                                }
                            })
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        text(move || {
                                            item.with(|u| {
                                                u.as_ref()
                                                    .map(|x| x.name.clone())
                                                    .unwrap_or_default()
                                            })
                                        })
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || text_color_role(TextRole::Primary)),
                                    )
                                    .child(status_badge(
                                        move || {
                                            item.with(|u| {
                                                u.as_ref()
                                                    .map(|x| x.bucket.clone())
                                                    .unwrap_or_default()
                                            })
                                        },
                                        ValueTone::Info,
                                    )),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        text(move || {
                                            item.with(|u| {
                                                u.as_ref()
                                                    .map(|x| format!("当前 v{}", x.current_version))
                                                    .unwrap_or_default()
                                            })
                                        })
                                        .text_xs()
                                        .tabular_nums()
                                        .text_color(move || text_color_role(TextRole::Secondary)),
                                    )
                                    .child(icons::svg_icon(icons::ARROW_RIGHT, 12.0, move || {
                                        text_color_role(TextRole::Secondary)
                                    }))
                                    .child(
                                        text(move || {
                                            item.with(|u| {
                                                u.as_ref()
                                                    .map(|x| format!("最新 v{}", x.latest_version))
                                                    .unwrap_or_default()
                                            })
                                        })
                                        .text_xs()
                                        .tabular_nums()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || ValueTone::Ok.foreground_color()),
                                    ),
                            ),
                    )
                    .child(action_sm(ButtonKind::Primary, "立即更新", move || {
                        if let Some(u) = item.get_untracked() {
                            store::enqueue_op(ScoopOp::Update(u.name));
                        }
                    }))
            })
            .keys(move || {
                updates.with(|list| list.iter().map(|u| u.name.clone()).collect::<Vec<_>>())
            })
            .estimated_item_size(px(72.0))
            .row_gap(px(8.0))
            .empty(empty_state_with_action(
                icons::SHIELD_CHECK,
                "所有已安装应用均为最新版本",
                "本地软件版本与当前 Bucket 索引一致，可点击右上角「同步仓库源」拉取远程更新",
                None::<(&'static str, fn())>,
            ))
            .test_id("updates-list")
            .flex_1(),
        )
}

//! Discover view: instant search across thousands of Scoop bucket manifests,
//! horizontal bucket filter chips, and a zero-jank `list` with zero
//! per-row local signals.

use bento::motion::{MotionToken, effective_duration_for};
use bento::shell::horizontal_fading_scroll;
use nsh_base::button as base_button;
use nsh_core::prelude::*;

use crate::scoop::process::ScoopOp;
use crate::store;
use crate::ui::{
    BorderRole, ButtonKind, RadiusTier, SurfaceRole, TextRole, ValueTone, action_sm, border_color,
    empty_state, filter_chip, focus_ring, radius_tier, status_badge, sundae_search_input,
    surface_color, text_color_role,
};

pub fn discover_view(search_input_ref: ElementRef) -> impl IntoElement {
    let results = computed(store::filtered_discover_packages);
    let buckets_memo = computed(store::buckets);
    let installed_names = computed(store::installed_name_set);

    // Honor pending `search.focus` (`Ctrl+F`) routed from another tab.
    effect(move || {
        if store::pending_search_focus() {
            store::request_pending_search_focus(false);
            search_input_ref.focus();
            let len = store::search_query_untracked().encode_utf16().count() as u32;
            search_input_ref.set_selection(0, len);
        }
    });

    view()
        .flex_1()
        .h_full()
        .gap_3()
        .child(
            // Header & Search Bar (padded horizontally; list below stays flush to right edge per ISSUE-011)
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
                                    text("探索软件")
                                        .role(AccessibilityRole::Header)
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || text_color_role(TextRole::Primary)),
                                )
                                .child(status_badge(
                                    move || format!("{} 项结果", results.with(Vec::len)),
                                    ValueTone::Neutral,
                                )),
                        )
                        .child(view().w(px(320.0)).child(sundae_search_input(
                            search_input_ref,
                            store::search_query,
                            "搜索软件名称、命令或描述 (如 git, ripgrep)…",
                            "搜索软件",
                            |text| store::set_search_query(text),
                            || store::set_search_query(""),
                        ))),
                )
                .child(
                    // Bucket filter chip bar (horizontal fading scroll + `each`, zero `dynamic`)
                    horizontal_fading_scroll(20.0).child(
                        view()
                            .test_id("bucket-filters")
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(filter_chip(
                                move || store::bucket_filter().is_none(),
                                "全部源",
                                || store::set_bucket_filter(None),
                            ))
                            .child(each(
                                buckets_memo,
                                |bucket: &String| bucket.clone(),
                                |bucket_sig, _idx| {
                                    let name_press = bucket_sig.get_untracked();
                                    let name_label = name_press.clone();
                                    filter_chip(
                                        move || {
                                            bucket_sig.with(|b| {
                                                store::bucket_filter().as_deref()
                                                    == Some(b.as_str())
                                            })
                                        },
                                        name_label,
                                        move || store::set_bucket_filter(Some(name_press.clone())),
                                    )
                                },
                            )),
                    ),
                ),
        )
        .child(
            // Loading state when indexing with no cached items yet
            when(
                move || store::is_indexing() && results.with(Vec::is_empty),
                || {
                    empty_state(
                        "正在后台扫描本地 Bucket 索引…",
                        "使用多线程并行解析 Scoop Manifest，界面保持响应",
                    )
                },
            ),
        )
        .child(
            // Virtualized package list (zero per-row local signals, Motion 2.0 `H` hover)
            when(
                move || !(store::is_indexing() && results.with(Vec::is_empty)),
                move || {
                    list(
                        move || results.with(Vec::len),
                        move |at| {
                            let pkg = computed(move || {
                                results.with(|items| items.get(at.index()).cloned())
                            });
                            let is_installed = computed(move || {
                                pkg.with(|p| {
                                    p.as_ref().is_some_and(|m| {
                                        installed_names
                                            .with(|set| set.contains(&m.name.to_ascii_lowercase()))
                                    })
                                })
                            });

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
                                    .border_color(move || border_color(BorderRole::Subtle))
                                    .bg(move || surface_color(SurfaceRole::Raised))
                                    .hover(|s| s.bg(move || surface_color(SurfaceRole::Inset)))
                                    .transition_colors()
                                    .duration(move || effective_duration_for(MotionToken::Hover))
                                    .child(
                                        // Clickable package summary opening Package Detail Dialog
                                        base_button()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .items_start()
                                            .gap_1()
                                            .rounded(move || radius_tier(RadiusTier::Sm))
                                            .focus_visible(focus_ring)
                                            .accessibility_label(move || {
                                                Some(SharedString::from(pkg.with(|p| {
                                                    p.as_ref()
                                                        .map(|m| format!("查看 {} 详情", m.name))
                                                        .unwrap_or_default()
                                                })))
                                            })
                                            .on_press(move || {
                                                if let Some(m) = pkg.get_untracked() {
                                                    store::open_package_detail(m);
                                                }
                                            })
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        text(move || {
                                                            pkg.with(|p| {
                                                                p.as_ref()
                                                                    .map(|m| m.name.clone())
                                                                    .unwrap_or_default()
                                                            })
                                                        })
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(move || {
                                                            text_color_role(TextRole::Primary)
                                                        }),
                                                    )
                                                    .child(status_badge(
                                                        move || {
                                                            pkg.with(|p| {
                                                                p.as_ref()
                                                                    .map(|m| m.bucket.clone())
                                                                    .unwrap_or_default()
                                                            })
                                                        },
                                                        ValueTone::Info,
                                                    ))
                                                    .child(
                                                        text(move || {
                                                            pkg.with(|p| {
                                                                p.as_ref()
                                                                    .map(|m| {
                                                                        format!("v{}", m.version)
                                                                    })
                                                                    .unwrap_or_default()
                                                            })
                                                        })
                                                        .text_xs()
                                                        .tabular_nums()
                                                        .text_color(move || {
                                                            text_color_role(TextRole::Secondary)
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                text(move || {
                                                    pkg.with(|p| {
                                                        p.as_ref()
                                                            .map(|m| {
                                                                m.display_description().to_owned()
                                                            })
                                                            .unwrap_or_default()
                                                    })
                                                })
                                                .w_full()
                                                .number_of_lines(1)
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
                                            .gap_2()
                                            .child(when(
                                                move || is_installed.get(),
                                                || status_badge("已安装", ValueTone::Ok),
                                            ))
                                            .child(action_sm(
                                                ButtonKind::Ghost,
                                                "详情",
                                                move || {
                                                    if let Some(m) = pkg.get_untracked() {
                                                        store::open_package_detail(m);
                                                    }
                                                },
                                            ))
                                            .child(when(
                                                move || is_installed.get(),
                                                move || {
                                                    action_sm(
                                                        ButtonKind::Secondary,
                                                        "重装",
                                                        move || {
                                                            if let Some(m) = pkg.get_untracked() {
                                                                store::enqueue_op(
                                                                    ScoopOp::Install(
                                                                        m.install_target(),
                                                                    ),
                                                                );
                                                            }
                                                        },
                                                    )
                                                },
                                            ))
                                            .child(when(
                                                move || !is_installed.get(),
                                                move || {
                                                    action_sm(
                                                        ButtonKind::Primary,
                                                        "安装",
                                                        move || {
                                                            if let Some(m) = pkg.get_untracked() {
                                                                store::enqueue_op(
                                                                    ScoopOp::Install(
                                                                        m.install_target(),
                                                                    ),
                                                                );
                                                            }
                                                        },
                                                    )
                                                },
                                            )),
                                    ),
                            )
                        },
                    )
                    .keys(move || {
                        results.with(|items| {
                            items
                                .iter()
                                .map(|p| format!("{}/{}", p.bucket, p.name))
                                .collect::<Vec<_>>()
                        })
                    })
                    .estimated_item_size(px(74.0))
                    .row_gap(px(8.0))
                    .empty(empty_state(
                        "没有找到匹配的软件包",
                        "尝试修改搜索关键词，或切换到「全部源」查看所有可用应用",
                    ))
                    .test_id("discover-list")
                    .w_full()
                    .flex_1()
                },
            ),
        )
}

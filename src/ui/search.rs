//! Focused-ref search input helper for Sundae (`B02`) using Bento 2.0 semantic roles.

use bento::motion::{MotionToken, effective_duration_for};
use nsh_base::input;
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

use super::{
    BorderRole, ControlDensity, IconKind, RadiusTier, SurfaceRole, TextRole, border_color,
    icon_action_with_tip, icons, radius_tier, surface_color, text_color_role,
};

/// Search input with attached `ElementRef` (for `search.focus` / `Ctrl+F`),
/// fixed `26pt` trailing clear slot, and `H` border transition.
pub fn sundae_search_input(
    input_ref: ElementRef,
    value: impl Fn() -> String + Copy + 'static,
    placeholder: impl IntoReactive<String>,
    accessibility_label: impl IntoReactive<SharedString>,
    on_change: impl Fn(&str) + 'static,
    on_clear: impl Fn() + 'static,
) -> View {
    let on_clear = std::rc::Rc::new(on_clear);
    let field = input()
        .element_ref(&input_ref)
        .value(value)
        .on_change(on_change)
        .auto_correct(false)
        .placeholder(placeholder)
        .app_class("placeholder:text-muted-foreground")
        .label(accessibility_label)
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .text_sm()
        .text_color(move || text_color_role(TextRole::Primary));

    view()
        .h(px(ControlDensity::Standard.control_height()))
        .pl(px(10.0))
        .pr(px(4.0))
        .flex_row()
        .items_center()
        .gap_2()
        .rounded(move || radius_tier(RadiusTier::Md))
        .border_1()
        .border_color(move || border_color(BorderRole::Strong))
        .bg(move || surface_color(SurfaceRole::Raised))
        .hover(|s: StyleRefinement| {
            s.border_color(move || border_color(BorderRole::Focus).opacity(0.65))
        })
        .focus_within(|s: StyleRefinement| s.border_color(move || border_color(BorderRole::Focus)))
        .transition_colors()
        .duration(move || effective_duration_for(MotionToken::Hover))
        .child(icons::svg_icon(
            icons::SEARCH,
            ControlDensity::Standard.icon_size(),
            move || text_color_role(TextRole::Secondary),
        ))
        .child(field)
        .child(
            view()
                .w(px(26.0))
                .h(px(26.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .child(when(
                    move || !value().is_empty(),
                    move || {
                        let on_clear = std::rc::Rc::clone(&on_clear);
                        icon_action_with_tip(
                            IconKind::Subtle,
                            icons::CLOSE,
                            "清空搜索",
                            "清空搜索",
                            || false,
                            move || on_clear(),
                        )
                    },
                )),
        )
}

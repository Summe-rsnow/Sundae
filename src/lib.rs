//! Sundae: Native desktop Scoop package manager built on NSH and Bento.

pub mod dialogs;
pub mod scoop;
pub mod shell;
pub mod store;
pub mod ui;
pub mod views;

use bento::AppMeta;
use bento::ui::{SurfaceRole, TextRole, surface_color, text_color_role};
use nsh_core::prelude::*;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const APP_META: AppMeta = AppMeta {
    name: "Sundae",
    version: APP_VERSION,
    tagline: "轻快、原生的 Scoop 桌面软件包管理器",
    github_repo: "Summe-rsnow/Sundae",
    license: "Apache-2.0",
    brand_mark: |size| ui::icons::brand_mark(size).into_element(),
};

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("sundae/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The application's root component (`nsh.json` `"root"`).
#[component]
pub fn App() -> impl IntoElement {
    store::load();

    bento::shell::desktop_window("Sundae", 880.0, 600.0, 48.0, || {
        view()
            .flex_1()
            .bg(move || surface_color(SurfaceRole::Base))
            .text_color(move || text_color_role(TextRole::Primary))
            .p_safe_area()
            .child(shell::screen())
    })
}

//! Sundae brand mark, system tray icon, and re-exports of shared Bento stroke icons.

pub use bento::ui::icons::*;
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

pub const BRAND_MARK: &str = include_str!("../../assets/logo-mark.svg");
static TRAY_ICON: CachedTrayIcon =
    CachedTrayIcon::new(include_bytes!("../../assets/tray-icon.png"));

/// Renders the full-color Sundae brand mark.
pub fn brand_mark(size: f32) -> impl IntoElement {
    bento::ui::icons::brand_mark_svg(BRAND_MARK, size)
}

/// Returns the cached full-color 64x64 data URI for the system tray icon.
pub fn tray_icon_src() -> ImageSrc {
    TRAY_ICON.get()
}

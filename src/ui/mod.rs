//! Sundae's styled UI layer: re-exports shared `bento::ui` controls alongside
//! Sundae-specific vector icons, search input with `ElementRef`, and the virtualized terminal drawer.

pub mod icons;
pub mod search;
pub mod terminal_drawer;

pub use bento::ui::*;
pub use search::sundae_search_input;
pub use terminal_drawer::terminal_drawer;

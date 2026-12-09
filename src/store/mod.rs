//! Centralized reactive store for Sundae.
//!
//! All signals are strictly private to this module (zero `pub Signal` exposure).
//! Views and dialogs read state via tracked functions in [`getters`] and request
//! mutations via semantic commands in [`actions`] and [`tasks`].

mod actions;
mod getters;
mod state;
mod tasks;
mod test_seed;
#[cfg(test)]
mod tests;

pub use actions::{
    check_for_updates, clear_logs, close_package_detail, close_remove_bucket_confirm,
    close_uninstall_confirm, copy_to_clipboard, dismiss_top_dialog, load, open_package_detail,
    refresh_all, request_remove_bucket, request_uninstall, save_scoop_config, set_about_open,
    set_bucket_filter, set_close_behavior, set_installed_filter, set_route, set_search_query,
    set_terminal_open, set_theme_mode, toggle_hold, toggle_terminal,
};
pub use getters::{
    about_open, active_route, bucket_count, bucket_filter, bucket_package_count, buckets,
    close_behavior, close_behavior_untracked, detail_target, filtered_discover_packages,
    filtered_installed_apps, find_manifest, installed_count, installed_filter, is_indexing,
    is_installed_package, is_missing_scoop, is_task_running, log_at, log_count, log_ids,
    notices, pending_task_count, remove_bucket_target, running_task_label, scoop_config,
    scoop_root_display, search_query, taskbar_progress, terminal_open, theme_mode,
    total_packages_count, uninstall_target, update_status, updates, updates_count,
};
pub use state::{Route, TaskbarProgress};
pub use tasks::{cancel_current_task, enqueue_op, start_task_poller};
pub use test_seed::{seed_for_test, set_close_behavior_for_test};

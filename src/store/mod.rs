//! Centralized reactive store for Sundae.
//!
//! All signals are strictly private to this module (zero `pub Signal` exposure).
//! Views and dialogs read state via tracked functions in [`getters`] and request
//! mutations via semantic commands in [`actions`] and [`tasks`].

mod actions;
mod getters;
mod keymap;
mod state;
mod tasks;
mod test_seed;
#[cfg(test)]
mod tests;

pub use actions::{
    check_for_updates, clear_logs, close_package_detail, close_remove_bucket_confirm,
    close_uninstall_confirm, copy_to_clipboard, dismiss_top_dialog, load, navigate_back,
    open_package_detail, refresh_all, reload_scoop_config, request_pending_search_focus,
    request_remove_bucket, request_uninstall, save_scoop_config, save_scoop_config_with_callback,
    set_about_open, set_bucket_filter, set_close_behavior, set_installed_filter,
    set_installed_filter_mode, set_route, set_search_query, set_terminal_open, set_theme_mode,
    toggle_hold, toggle_terminal,
};
pub use getters::{
    InstalledEntry, about_open, active_route, bucket_count, bucket_filter, bucket_package_count,
    buckets, close_behavior, close_behavior_untracked, detail_target, filtered_discover_packages,
    filtered_installed_apps, filtered_installed_entries, find_manifest, installed_count,
    installed_filter, installed_filter_mode, installed_filter_untracked, installed_name_set,
    is_indexing, is_installed_package, is_missing_scoop, is_task_running, log_at, log_count,
    log_ids, log_seq, log_trim_seq, notices, pending_search_focus, pending_task_count,
    remove_bucket_target, running_task_label, scoop_config, scoop_config_error, scoop_root_display,
    search_query, search_query_untracked, taskbar_progress, terminal_open, theme_mode,
    total_packages_count, uninstall_target, update_status, updates, updates_count,
};
pub use keymap::{
    ACTION_TOGGLE_TERMINAL, desktop_keymap, desktop_keymap_label, is_keymap_recording,
    persist_desktop_keymap, rebind_desktop_shortcut, replace_desktop_shortcut_conflicts,
    reset_all_desktop_shortcuts, reset_desktop_shortcut, set_keymap_recording,
    unbind_desktop_shortcut,
};
pub use state::{InstalledFilterMode, Route, TaskbarProgress};
pub use tasks::{cancel_current_task, enqueue_op, shutdown_task_queue, start_task_poller};
pub use test_seed::{
    append_logs_for_test, seed_for_test, set_close_behavior_for_test, set_missing_scoop_for_test,
};

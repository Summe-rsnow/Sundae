//! Pure tracked read selectors for views, shell, and dialogs.

use std::collections::{HashMap, HashSet};

use bento::shell::{CloseBehavior, NoticeCenter, ThemeMode};
use bento::updater::UpdateStatus;

use crate::scoop::config::ScoopConfig;
use crate::scoop::installed::InstalledApp;
use crate::scoop::manifest::PackageManifest;
use crate::scoop::process::LogLine;
use crate::scoop::updates::AppUpdate;

use super::state::{
    InstalledFilterMode, Route, TaskbarProgress, about_open_sig, bucket_filter_sig,
    close_behavior_sig, detail_target_sig, discover_query_sig, env_sig, index_sig, indexing_sig,
    installed_filter_mode_sig, installed_query_sig, installed_sig, log_seq_sig, log_trim_seq_sig,
    logs_sig, missing_scoop_sig, pending_count_sig, pending_search_focus_sig,
    remove_bucket_target_sig, route_sig, running_label_sig, scoop_config_error_sig,
    scoop_config_sig, task_batch_completed_sig, task_batch_total_sig, task_error_flash_sig,
    task_running_sig, terminal_open_sig, theme_mode_sig, uninstall_target_sig, update_status_sig,
    updates_sig,
};
use super::tasks::compute_taskbar_progress;

// --- Navigation & Filters ---

pub fn active_route() -> Route {
    route_sig().get().0
}

pub fn search_query() -> String {
    discover_query_sig().get().0
}

pub fn search_query_untracked() -> String {
    discover_query_sig().get_untracked().0
}

pub fn bucket_filter() -> Option<String> {
    bucket_filter_sig().get().0
}

pub fn installed_filter() -> String {
    installed_query_sig().get().0
}

pub fn installed_filter_untracked() -> String {
    installed_query_sig().get_untracked().0
}

pub fn installed_filter_mode() -> InstalledFilterMode {
    installed_filter_mode_sig().get().0
}

pub fn pending_search_focus() -> bool {
    pending_search_focus_sig().get().0
}

// --- Domain Queries (tracked) ---

pub fn is_indexing() -> bool {
    indexing_sig().get().0
}

pub fn is_missing_scoop() -> bool {
    missing_scoop_sig().get().0
}

pub fn scoop_root_display() -> String {
    env_sig().with(|e| {
        if e.0.root.as_os_str().is_empty() {
            "~/scoop".to_owned()
        } else {
            e.0.root.display().to_string()
        }
    })
}

pub fn total_packages_count() -> usize {
    index_sig().with(|idx| idx.0.total_packages())
}

pub fn buckets() -> Vec<String> {
    index_sig().with(|idx| idx.0.buckets().to_vec())
}

pub fn bucket_count() -> usize {
    index_sig().with(|idx| idx.0.buckets().len())
}

pub fn bucket_package_count(bucket: &str) -> usize {
    index_sig().with(|idx| idx.0.bucket_package_count(bucket))
}

pub fn filtered_discover_packages() -> Vec<PackageManifest> {
    let query = discover_query_sig().get().0;
    let bucket = bucket_filter_sig().get().0;
    index_sig().with(|idx| {
        idx.0
            .search(&query, bucket.as_deref())
            .into_iter()
            .cloned()
            .collect()
    })
}

pub fn installed_count() -> usize {
    installed_sig().with(|apps| apps.0.len())
}

/// Installed application paired with its pending update (if any).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledEntry {
    pub app: InstalledApp,
    pub update: Option<AppUpdate>,
}

pub fn filtered_installed_apps() -> Vec<InstalledApp> {
    let filter = installed_query_sig().get().0.trim().to_ascii_lowercase();
    installed_sig().with(|apps| {
        apps.0
            .iter()
            .filter(|a| filter.is_empty() || a.name.to_ascii_lowercase().contains(&filter))
            .cloned()
            .collect()
    })
}

pub fn filtered_installed_entries() -> Vec<InstalledEntry> {
    let filter = installed_query_sig().get().0.trim().to_ascii_lowercase();
    let mode = installed_filter_mode_sig().get().0;
    let updates_list = updates_sig().get().0;
    let update_map: HashMap<String, AppUpdate> = updates_list
        .into_iter()
        .map(|u| (u.name.to_ascii_lowercase(), u))
        .collect();
    installed_sig().with(|apps| {
        let mut entries: Vec<InstalledEntry> = apps
            .0
            .iter()
            .filter_map(|app| {
                let lower = app.name.to_ascii_lowercase();
                if !filter.is_empty() && !lower.contains(&filter) {
                    return None;
                }
                let update = update_map.get(&lower).cloned();
                if mode == InstalledFilterMode::Updatable && update.is_none() {
                    return None;
                }
                Some(InstalledEntry {
                    app: app.clone(),
                    update,
                })
            })
            .collect();
        entries.sort_by(|a, b| {
            b.update.is_some().cmp(&a.update.is_some()).then_with(|| {
                a.app
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.app.name.to_ascii_lowercase())
            })
        });
        entries
    })
}

pub fn installed_name_set() -> HashSet<String> {
    installed_sig().with(|apps| apps.0.iter().map(|a| a.name.to_ascii_lowercase()).collect())
}

pub fn is_installed_package(name: &str) -> bool {
    installed_sig().with(|apps| apps.0.iter().any(|a| a.name.eq_ignore_ascii_case(name)))
}

pub fn find_manifest(name: &str, bucket: Option<&str>) -> Option<PackageManifest> {
    index_sig().with(|idx| idx.0.find_in_bucket(name, bucket).cloned())
}

pub fn updates() -> Vec<AppUpdate> {
    updates_sig().get().0
}

pub fn updates_count() -> usize {
    updates_sig().with(|u| u.0.len())
}

// --- Process Queue & Terminal ---

pub fn is_task_running() -> bool {
    task_running_sig().get().0
}

pub fn running_task_label() -> Option<String> {
    running_label_sig().get().0
}

pub fn pending_task_count() -> usize {
    pending_count_sig().get().0
}

pub fn taskbar_progress() -> TaskbarProgress {
    compute_taskbar_progress(
        is_task_running(),
        pending_task_count(),
        task_batch_total_sig().get().0,
        task_batch_completed_sig().get().0,
        is_indexing(),
        task_error_flash_sig().get().0,
    )
}

pub fn terminal_open() -> bool {
    terminal_open_sig().get().0
}

pub fn log_count() -> usize {
    logs_sig().with(|l| l.0.len())
}

pub fn log_seq() -> u64 {
    log_seq_sig().get().0
}

pub fn log_trim_seq() -> u64 {
    log_trim_seq_sig().get().0
}

pub fn log_ids() -> Vec<u64> {
    logs_sig().with(|l| l.0.iter().map(|line| line.id).collect())
}

pub fn log_at(index: usize) -> Option<LogLine> {
    logs_sig().with(|l| l.0.get(index).cloned())
}

// --- Configuration & Preferences ---

pub fn scoop_config() -> ScoopConfig {
    scoop_config_sig().get().0
}

pub fn scoop_config_error() -> Option<String> {
    scoop_config_error_sig().get().0
}

pub fn theme_mode() -> ThemeMode {
    theme_mode_sig().get().0
}

pub fn close_behavior() -> CloseBehavior {
    close_behavior_sig().get().0
}

pub fn close_behavior_untracked() -> CloseBehavior {
    close_behavior_sig().get_untracked().0
}

// --- Notices & Updater ---

pub fn notices() -> NoticeCenter {
    NoticeCenter::global()
}

pub fn update_status() -> UpdateStatus {
    update_status_sig().get()
}

// --- Modal Dialog States ---

pub fn about_open() -> bool {
    about_open_sig().get().0
}

pub fn detail_target() -> Option<PackageManifest> {
    detail_target_sig().get().0
}

pub fn uninstall_target() -> Option<String> {
    uninstall_target_sig().get().0
}

pub fn remove_bucket_target() -> Option<String> {
    remove_bucket_target_sig().get().0
}

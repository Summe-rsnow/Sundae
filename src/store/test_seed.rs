//! Deterministic test seeding helpers for headless UI integration tests.

use std::sync::atomic::{AtomicU64, Ordering};

use bento::shell::CloseBehavior;
use nsh_core::prelude::*;

use crate::scoop::config::ScoopConfig;
use crate::scoop::installed::InstalledApp;
use crate::scoop::process::LogLine;
use crate::scoop::scanner::SearchIndex;
use crate::scoop::updates::UpdatesManager;

use super::state::{
    ActiveRoute, CloseBehaviorState, IndexState, IndexingState, InstalledFilterMode,
    InstalledFilterModeState, InstalledQuery, InstalledState, LogListState, LogSeqState,
    LogTrimSeqState, MissingScoopState, PendingCountState, PendingSearchFocus, Route, RouteHistory,
    RunningTaskLabel, ScoopConfigErrorState, ScoopConfigState, TaskBatchCompleted, TaskBatchTotal,
    TaskErrorFlash, TaskRunningState, TerminalOpenState, UpdatesState, close_behavior_sig,
    index_sig, indexing_sig, installed_filter_mode_sig, installed_query_sig, installed_sig,
    log_seq_sig, log_trim_seq_sig, logs_sig, missing_scoop_sig, pending_count_sig,
    pending_search_focus_sig, route_history_sig, route_sig, running_label_sig,
    scoop_config_error_sig, scoop_config_sig, task_batch_completed_sig, task_batch_total_sig,
    task_error_flash_sig, task_running_sig, terminal_open_sig, updates_sig,
};

static TEST_LOG_ID: AtomicU64 = AtomicU64::new(1);

/// Seeds the store with deterministic data for headless UI tests.
pub fn seed_for_test(index: SearchIndex, installed: Vec<InstalledApp>, config: ScoopConfig) {
    let updates = UpdatesManager::check_updates(&installed, &index);
    bento::shell::init_autostart_for_test(false);
    super::keymap::load_persisted_keymap();
    batch(|| {
        route_sig().set(ActiveRoute(Route::Discover));
        route_history_sig().set(RouteHistory(Vec::new()));
        pending_search_focus_sig().set(PendingSearchFocus(false));
        installed_query_sig().set(InstalledQuery(String::new()));
        installed_filter_mode_sig().set(InstalledFilterModeState(InstalledFilterMode::All));
        close_behavior_sig().set(CloseBehaviorState(CloseBehavior::Ask));
        missing_scoop_sig().set(MissingScoopState(false));
        indexing_sig().set(IndexingState(false));
        task_running_sig().set(TaskRunningState(false));
        running_label_sig().set(RunningTaskLabel(None));
        pending_count_sig().set(PendingCountState(0));
        task_batch_total_sig().set(TaskBatchTotal(0));
        task_batch_completed_sig().set(TaskBatchCompleted(0));
        task_error_flash_sig().set(TaskErrorFlash(false));
        terminal_open_sig().set(TerminalOpenState(false));
        logs_sig().set(LogListState(Vec::new()));
        log_seq_sig().set(LogSeqState(0));
        log_trim_seq_sig().set(LogTrimSeqState(0));
        index_sig().set(IndexState(index));
        installed_sig().set(InstalledState(installed));
        updates_sig().set(UpdatesState(updates));
        scoop_config_sig().set(ScoopConfigState(config));
        scoop_config_error_sig().set(ScoopConfigErrorState(None));
    });
}

/// Overrides [`super::getters::close_behavior`] in memory for headless UI tests without writing prefs to disk.
pub fn set_close_behavior_for_test(behavior: CloseBehavior) {
    close_behavior_sig().set(CloseBehaviorState(behavior));
}

/// Overrides [`super::getters::is_missing_scoop`] for headless UI tests.
pub fn set_missing_scoop_for_test(missing: bool) {
    missing_scoop_sig().set(MissingScoopState(missing));
}

/// Appends synthetic log lines to the terminal stream for headless UI tests without spawning Scoop.
pub fn append_logs_for_test<S: Into<String>>(lines: impl IntoIterator<Item = (S, bool)>) {
    let new_logs: Vec<LogLine> = lines
        .into_iter()
        .map(|(text, is_err)| LogLine {
            id: TEST_LOG_ID.fetch_add(1, Ordering::Relaxed),
            text: text.into(),
            is_err,
        })
        .collect();
    if new_logs.is_empty() {
        return;
    }
    let mut added = 0_u64;
    let mut trimmed = false;
    batch(|| {
        logs_sig().update(|state| {
            let (n, did_trim) = super::tasks::append_logs_buffer(&mut state.0, new_logs);
            added = n;
            trimmed = did_trim;
        });
        let next_seq = log_seq_sig().get_untracked().0.saturating_add(added);
        log_seq_sig().set(LogSeqState(next_seq));
        if trimmed {
            let next_trim = log_trim_seq_sig().get_untracked().0.saturating_add(1);
            log_trim_seq_sig().set(LogTrimSeqState(next_trim));
        }
    });
}

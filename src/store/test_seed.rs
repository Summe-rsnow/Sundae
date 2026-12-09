//! Deterministic test seeding helpers for headless UI integration tests.

use bento::shell::CloseBehavior;
use nsh_core::prelude::*;

use crate::scoop::config::ScoopConfig;
use crate::scoop::installed::InstalledApp;
use crate::scoop::scanner::SearchIndex;
use crate::scoop::updates::UpdatesManager;

use super::state::{
    close_behavior_sig, index_sig, indexing_sig, installed_sig, missing_scoop_sig,
    pending_count_sig, running_label_sig, scoop_config_sig, task_batch_completed_sig,
    task_batch_total_sig, task_error_flash_sig, task_running_sig, updates_sig, CloseBehaviorState,
    IndexState, IndexingState, InstalledState, MissingScoopState, PendingCountState,
    RunningTaskLabel, ScoopConfigState, TaskBatchCompleted, TaskBatchTotal, TaskErrorFlash,
    TaskRunningState, UpdatesState,
};

/// Seeds the store with deterministic data for headless UI tests.
pub fn seed_for_test(index: SearchIndex, installed: Vec<InstalledApp>, config: ScoopConfig) {
    let updates = UpdatesManager::check_updates(&installed, &index);
    bento::shell::init_autostart_for_test(false);
    batch(|| {
        close_behavior_sig().set(CloseBehaviorState(CloseBehavior::Ask));
        missing_scoop_sig().set(MissingScoopState(false));
        indexing_sig().set(IndexingState(false));
        task_running_sig().set(TaskRunningState(false));
        running_label_sig().set(RunningTaskLabel(None));
        pending_count_sig().set(PendingCountState(0));
        task_batch_total_sig().set(TaskBatchTotal(0));
        task_batch_completed_sig().set(TaskBatchCompleted(0));
        task_error_flash_sig().set(TaskErrorFlash(false));
        index_sig().set(IndexState(index));
        installed_sig().set(InstalledState(installed));
        updates_sig().set(UpdatesState(updates));
        scoop_config_sig().set(ScoopConfigState(config));
    });
}

/// Overrides [`super::getters::close_behavior`] in memory for headless UI tests without writing prefs to disk.
pub fn set_close_behavior_for_test(behavior: CloseBehavior) {
    close_behavior_sig().set(CloseBehaviorState(behavior));
}

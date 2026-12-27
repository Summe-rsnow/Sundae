//! Private signal wrappers, global signal accessors, and atomic state commit helpers.
//!
//! Zero `pub Signal` symbols are exported from `store`.

use std::path::PathBuf;
use std::sync::Arc;

use bento::shell::{CloseBehavior, NoticeCenter, ThemeMode};
use bento::updater::UpdateStatus;
use nsh_core::prelude::*;

use crate::scoop::config::{ScoopConfig, SundaePrefs};
use crate::scoop::env::ScoopEnv;
use crate::scoop::installed::InstalledApp;
use crate::scoop::manifest::PackageManifest;
use crate::scoop::process::{LogLine, TaskQueue};
use crate::scoop::scanner::SearchIndex;
use crate::scoop::updates::AppUpdate;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Discover,
    Installed,
    Buckets,
    Config,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InstalledFilterMode {
    #[default]
    All,
    Updatable,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum TaskbarProgress {
    #[default]
    None,
    Indeterminate,
    Normal(f32),
    Error,
}

#[derive(Clone, PartialEq)]
pub(super) struct EnvState(pub(super) ScoopEnv);

impl Default for EnvState {
    fn default() -> Self {
        // Avoid environment / filesystem access during synchronous global initialization.
        Self(ScoopEnv::from_root(PathBuf::new()))
    }
}

#[derive(Default, Clone, PartialEq)]
pub(super) struct ActiveRoute(pub(super) Route);

#[derive(Default, Clone, PartialEq)]
pub(super) struct RouteHistory(pub(super) Vec<Route>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct PendingSearchFocus(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct DiscoverQuery(pub(super) String);

#[derive(Default, Clone, PartialEq)]
pub(super) struct BucketFilter(pub(super) Option<String>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct InstalledQuery(pub(super) String);

#[derive(Default, Clone, PartialEq)]
pub(super) struct InstalledFilterModeState(pub(super) InstalledFilterMode);

#[derive(Default, Clone, PartialEq)]
pub(super) struct IndexState(pub(super) SearchIndex);

#[derive(Default, Clone, PartialEq)]
pub(super) struct InstalledState(pub(super) Vec<InstalledApp>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct UpdatesState(pub(super) Vec<AppUpdate>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct IndexingState(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct ScanSeq(pub(super) u64);

#[derive(Default, Clone, PartialEq)]
pub(super) struct MissingScoopState(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct TaskRunningState(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct RunningTaskLabel(pub(super) Option<String>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct PendingCountState(pub(super) usize);

#[derive(Default, Clone, PartialEq)]
pub(super) struct TaskBatchTotal(pub(super) usize);

#[derive(Default, Clone, PartialEq)]
pub(super) struct TaskBatchCompleted(pub(super) usize);

#[derive(Default, Clone, PartialEq)]
pub(super) struct TaskErrorFlash(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct TaskErrorSeq(pub(super) u64);

#[derive(Default, Clone, PartialEq)]
pub(super) struct TerminalOpenState(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct LogListState(pub(super) Vec<LogLine>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct LogSeqState(pub(super) u64);

#[derive(Default, Clone, PartialEq)]
pub(super) struct LogTrimSeqState(pub(super) u64);

#[derive(Default, Clone, PartialEq)]
pub(super) struct ScoopConfigState(pub(super) ScoopConfig);

#[derive(Default, Clone, PartialEq)]
pub(super) struct ScoopConfigErrorState(pub(super) Option<String>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct ThemeModeState(pub(super) ThemeMode);

#[derive(Default, Clone, PartialEq)]
pub(super) struct CloseBehaviorState(pub(super) CloseBehavior);

#[derive(Default, Clone, PartialEq)]
pub(super) struct AboutOpenState(pub(super) bool);

#[derive(Default, Clone, PartialEq)]
pub(super) struct DetailTargetState(pub(super) Option<PackageManifest>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct UninstallTargetState(pub(super) Option<String>);

#[derive(Default, Clone, PartialEq)]
pub(super) struct RemoveBucketTargetState(pub(super) Option<String>);

#[derive(Clone, Default)]
pub(super) struct QueueHandle(pub(super) Option<Arc<TaskQueue>>);

impl PartialEq for QueueHandle {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

// --- Private signal accessors ---

pub(super) fn env_sig() -> Signal<EnvState> {
    global::<EnvState>()
}
pub(super) fn route_sig() -> Signal<ActiveRoute> {
    global::<ActiveRoute>()
}
pub(super) fn route_history_sig() -> Signal<RouteHistory> {
    global::<RouteHistory>()
}
pub(super) fn pending_search_focus_sig() -> Signal<PendingSearchFocus> {
    global::<PendingSearchFocus>()
}
pub(super) fn discover_query_sig() -> Signal<DiscoverQuery> {
    global::<DiscoverQuery>()
}
pub(super) fn bucket_filter_sig() -> Signal<BucketFilter> {
    global::<BucketFilter>()
}
pub(super) fn installed_query_sig() -> Signal<InstalledQuery> {
    global::<InstalledQuery>()
}
pub(super) fn installed_filter_mode_sig() -> Signal<InstalledFilterModeState> {
    global::<InstalledFilterModeState>()
}
pub(super) fn index_sig() -> Signal<IndexState> {
    global::<IndexState>()
}
pub(super) fn installed_sig() -> Signal<InstalledState> {
    global::<InstalledState>()
}
pub(super) fn updates_sig() -> Signal<UpdatesState> {
    global::<UpdatesState>()
}
pub(super) fn indexing_sig() -> Signal<IndexingState> {
    global::<IndexingState>()
}
pub(super) fn scan_seq_sig() -> Signal<ScanSeq> {
    global::<ScanSeq>()
}
pub(super) fn missing_scoop_sig() -> Signal<MissingScoopState> {
    global::<MissingScoopState>()
}
pub(super) fn task_running_sig() -> Signal<TaskRunningState> {
    global::<TaskRunningState>()
}
pub(super) fn running_label_sig() -> Signal<RunningTaskLabel> {
    global::<RunningTaskLabel>()
}
pub(super) fn pending_count_sig() -> Signal<PendingCountState> {
    global::<PendingCountState>()
}
pub(super) fn task_batch_total_sig() -> Signal<TaskBatchTotal> {
    global::<TaskBatchTotal>()
}
pub(super) fn task_batch_completed_sig() -> Signal<TaskBatchCompleted> {
    global::<TaskBatchCompleted>()
}
pub(super) fn task_error_flash_sig() -> Signal<TaskErrorFlash> {
    global::<TaskErrorFlash>()
}
pub(super) fn task_error_seq_sig() -> Signal<TaskErrorSeq> {
    global::<TaskErrorSeq>()
}
pub(super) fn terminal_open_sig() -> Signal<TerminalOpenState> {
    global::<TerminalOpenState>()
}
pub(super) fn logs_sig() -> Signal<LogListState> {
    global::<LogListState>()
}
pub(super) fn log_seq_sig() -> Signal<LogSeqState> {
    global::<LogSeqState>()
}
pub(super) fn log_trim_seq_sig() -> Signal<LogTrimSeqState> {
    global::<LogTrimSeqState>()
}
pub(super) fn scoop_config_sig() -> Signal<ScoopConfigState> {
    global::<ScoopConfigState>()
}
pub(super) fn scoop_config_error_sig() -> Signal<ScoopConfigErrorState> {
    global::<ScoopConfigErrorState>()
}
pub(super) fn theme_mode_sig() -> Signal<ThemeModeState> {
    global::<ThemeModeState>()
}
pub(super) fn close_behavior_sig() -> Signal<CloseBehaviorState> {
    global::<CloseBehaviorState>()
}
pub(super) fn update_status_sig() -> Signal<UpdateStatus> {
    global::<UpdateStatus>()
}
pub(super) fn about_open_sig() -> Signal<AboutOpenState> {
    global::<AboutOpenState>()
}
pub(super) fn detail_target_sig() -> Signal<DetailTargetState> {
    global::<DetailTargetState>()
}
pub(super) fn uninstall_target_sig() -> Signal<UninstallTargetState> {
    global::<UninstallTargetState>()
}
pub(super) fn remove_bucket_target_sig() -> Signal<RemoveBucketTargetState> {
    global::<RemoveBucketTargetState>()
}
pub(super) fn queue_sig() -> Signal<QueueHandle> {
    global::<QueueHandle>()
}

// --- Internal helpers shared across store submodules ---

pub(super) fn ensure_queue() -> Arc<TaskQueue> {
    let existing = queue_sig().with_untracked(|h| h.0.clone());
    if let Some(q) = existing {
        return q;
    }
    let q = Arc::new(TaskQueue::new());
    queue_sig().set(QueueHandle(Some(Arc::clone(&q))));
    q
}

pub(super) fn current_queue() -> Option<Arc<TaskQueue>> {
    queue_sig().with_untracked(|h| h.0.clone())
}

pub(super) fn apply_loaded_state(
    env: ScoopEnv,
    is_missing: bool,
    cfg: ScoopConfig,
    cfg_error: Option<String>,
    theme_mode: ThemeMode,
    close_behavior: CloseBehavior,
) {
    batch(|| {
        env_sig().set(EnvState(env));
        scoop_config_sig().set(ScoopConfigState(cfg));
        scoop_config_error_sig().set(ScoopConfigErrorState(cfg_error));
        theme_mode_sig().set(ThemeModeState(theme_mode));
        close_behavior_sig().set(CloseBehaviorState(close_behavior));
        missing_scoop_sig().set(MissingScoopState(is_missing));
        if is_missing {
            indexing_sig().set(IndexingState(false));
        }
    });
}

pub(super) fn set_env_missing(env: ScoopEnv) {
    batch(|| {
        env_sig().set(EnvState(env));
        missing_scoop_sig().set(MissingScoopState(true));
        indexing_sig().set(IndexingState(false));
    });
}

pub(super) fn begin_scan_pending() -> u64 {
    let next_seq = scan_seq_sig().get_untracked().0.wrapping_add(1);
    batch(|| {
        scan_seq_sig().set(ScanSeq(next_seq));
        indexing_sig().set(IndexingState(true));
        task_error_flash_sig().set(TaskErrorFlash(false));
    });
    next_seq
}

pub(super) fn is_scan_seq_current(seq: u64) -> bool {
    scan_seq_sig().get_untracked().0 == seq
}

pub(super) fn commit_scan(
    env: ScoopEnv,
    index: SearchIndex,
    installed: Vec<InstalledApp>,
    updates: Vec<AppUpdate>,
) {
    batch(|| {
        env_sig().set(EnvState(env));
        missing_scoop_sig().set(MissingScoopState(false));
        index_sig().set(IndexState(index));
        installed_sig().set(InstalledState(installed));
        updates_sig().set(UpdatesState(updates));
        indexing_sig().set(IndexingState(false));
    });
}

pub(super) fn finish_scan_with_error(err: impl std::fmt::Display) {
    indexing_sig().set(IndexingState(false));
    super::tasks::flash_task_error();
    NoticeCenter::global().notify_bad(format!("后台扫描 Scoop 索引失败：{err}"));
}

pub(super) fn set_scoop_config(cfg: ScoopConfig) {
    batch(|| {
        scoop_config_sig().set(ScoopConfigState(cfg));
        scoop_config_error_sig().set(ScoopConfigErrorState(None));
    });
}

pub(super) fn take_queue() -> Option<Arc<TaskQueue>> {
    let existing = current_queue();
    if existing.is_some() {
        queue_sig().set(QueueHandle(None));
    }
    existing
}

pub(super) fn configured_proxy_for_updater() -> Option<String> {
    scoop_config_sig().get_untracked().0.proxy.filter(|p| {
        let trimmed = p.trim();
        !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("none")
            && !trimmed.eq_ignore_ascii_case("default")
    })
}

pub(super) fn persist_prefs() {
    let prefs = SundaePrefs {
        theme_mode: theme_mode_sig().get_untracked().0.as_key().to_owned(),
        close_behavior: close_behavior_sig().get_untracked().0.as_key().to_owned(),
    };
    spawn(async move {
        match blocking(move || prefs.save()).await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                log::warn!("Failed to persist Sundae prefs: {err}");
            }
            Err(err) => {
                log::warn!("Failed to persist Sundae prefs task: {err}");
            }
        }
    });
}

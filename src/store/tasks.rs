//! Background Scoop CLI task queue polling, dispatch, log buffering, and taskbar progress.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::scoop::process::{LogLine, ScoopOp, TaskStatus};

use super::actions::refresh_all;
use super::getters::notices;
use super::state::{
    LogSeqState, LogTrimSeqState, PendingCountState, RunningTaskLabel, TaskBatchCompleted,
    TaskBatchTotal, TaskErrorFlash, TaskErrorSeq, TaskRunningState, TaskbarProgress,
    TerminalOpenState, current_queue, ensure_queue, log_seq_sig, log_trim_seq_sig, logs_sig,
    pending_count_sig, running_label_sig, take_queue, task_batch_completed_sig,
    task_batch_total_sig, task_error_flash_sig, task_error_seq_sig, task_running_sig,
    terminal_open_sig,
};

pub(super) fn flash_task_error() {
    let next_seq = task_error_seq_sig().get_untracked().0.wrapping_add(1);
    batch(|| {
        task_error_seq_sig().set(TaskErrorSeq(next_seq));
        task_error_flash_sig().set(TaskErrorFlash(true));
    });
    set_timeout(Duration::from_secs(4), move || {
        if task_error_seq_sig().get_untracked().0 == next_seq {
            task_error_flash_sig().set(TaskErrorFlash(false));
        }
    });
}

fn note_op_enqueued(pending: usize) {
    let prev_total = task_batch_total_sig().get_untracked().0;
    batch(|| {
        task_error_flash_sig().set(TaskErrorFlash(false));
        pending_count_sig().set(PendingCountState(pending));
        if prev_total == 0 {
            task_batch_total_sig().set(TaskBatchTotal(pending.max(1)));
            task_batch_completed_sig().set(TaskBatchCompleted(0));
        } else {
            task_batch_total_sig().set(TaskBatchTotal(prev_total.saturating_add(1)));
        }
    });
}

fn note_task_running(label: String, pending: usize) {
    let prev_total = task_batch_total_sig().get_untracked().0;
    batch(|| {
        task_error_flash_sig().set(TaskErrorFlash(false));
        task_running_sig().set(TaskRunningState(true));
        running_label_sig().set(RunningTaskLabel(Some(label)));
        pending_count_sig().set(PendingCountState(pending));
        if prev_total < pending.max(1) {
            task_batch_total_sig().set(TaskBatchTotal(pending.max(1)));
        }
    });
}

fn note_task_finished(succeeded: bool, pending: usize) {
    let next_completed = task_batch_completed_sig()
        .get_untracked()
        .0
        .saturating_add(1);
    batch(|| {
        task_running_sig().set(TaskRunningState(false));
        running_label_sig().set(RunningTaskLabel(None));
        pending_count_sig().set(PendingCountState(pending));
        if pending == 0 {
            task_batch_total_sig().set(TaskBatchTotal(0));
            task_batch_completed_sig().set(TaskBatchCompleted(0));
        } else {
            task_batch_completed_sig().set(TaskBatchCompleted(next_completed));
        }
    });
    if !succeeded && pending == 0 {
        flash_task_error();
    }
}

fn note_task_idle() {
    batch(|| {
        task_running_sig().set(TaskRunningState(false));
        running_label_sig().set(RunningTaskLabel(None));
        pending_count_sig().set(PendingCountState(0));
        task_batch_total_sig().set(TaskBatchTotal(0));
        task_batch_completed_sig().set(TaskBatchCompleted(0));
    });
}

pub(super) const MAX_LOG_LINES: usize = 2500;
pub(super) const LOG_TRIM_TARGET: usize = 2000;

pub(super) fn append_logs_buffer(
    state: &mut Vec<LogLine>,
    mut new_logs: Vec<LogLine>,
) -> (u64, bool) {
    if new_logs.is_empty() {
        return (0, false);
    }
    let added = new_logs.len() as u64;
    let mut trimmed = false;
    if new_logs.len() > MAX_LOG_LINES {
        let keep_from = new_logs.len() - LOG_TRIM_TARGET;
        new_logs.drain(0..keep_from);
        state.clear();
        state.extend(new_logs);
        trimmed = true;
    } else {
        if state.len() + new_logs.len() > MAX_LOG_LINES {
            let drop_count = (state.len() + new_logs.len()).saturating_sub(LOG_TRIM_TARGET);
            let drain_to = drop_count.min(state.len());
            state.drain(0..drain_to);
            trimmed = drain_to > 0;
        }
        state.extend(new_logs);
    }
    (added, trimmed)
}

fn append_logs(new_logs: Vec<LogLine>) {
    if new_logs.is_empty() {
        return;
    }
    let mut added = 0_u64;
    let mut trimmed = false;
    batch(|| {
        logs_sig().update(|state| {
            let (n, did_trim) = append_logs_buffer(&mut state.0, new_logs);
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

pub(super) fn compute_taskbar_progress(
    task_running: bool,
    pending: usize,
    batch_total: usize,
    batch_completed: usize,
    indexing: bool,
    error_flash: bool,
) -> TaskbarProgress {
    if task_running || pending > 0 {
        if batch_total > 1 && batch_completed > 0 {
            TaskbarProgress::Normal((batch_completed as f32 / batch_total as f32).clamp(0.0, 1.0))
        } else {
            TaskbarProgress::Indeterminate
        }
    } else if indexing {
        TaskbarProgress::Indeterminate
    } else if error_flash {
        TaskbarProgress::Error
    } else {
        TaskbarProgress::None
    }
}

/// Starts the lightweight 100ms task queue poller for the current shell owner.
pub fn start_task_poller() {
    let queue = ensure_queue();
    let status_rx = queue.subscribe_status();
    let log_rx = queue.subscribe_logs();

    set_interval(Duration::from_millis(100), move || {
        let mut needs_refresh = false;
        while let Ok(status) = status_rx.try_recv() {
            match status {
                TaskStatus::Running(op) => {
                    note_task_running(op.display_name(), queue.pending_count());
                }
                TaskStatus::Success(op) => {
                    note_task_finished(true, queue.pending_count());
                    notices().notify_ok(format!("已完成：{}", op.display_name()));
                    needs_refresh = true;
                }
                TaskStatus::Failed { op, error } => {
                    note_task_finished(false, queue.pending_count());
                    notices().notify_bad(format!("{}失败：{}", op.display_name(), error));
                }
                TaskStatus::Idle => {
                    note_task_idle();
                }
            }
        }

        let mut new_logs = Vec::new();
        while let Ok(line) = log_rx.try_recv() {
            new_logs.push(line);
        }
        append_logs(new_logs);

        if needs_refresh {
            refresh_all();
        }
    });
}

/// Validates and enqueues a [`ScoopOp`] onto the background execution queue.
pub fn enqueue_op(op: ScoopOp) {
    if let Err(err) = op.validate() {
        notices().notify_bad(format!("无效的 Scoop 参数：{err}"));
        return;
    }
    let queue = ensure_queue();
    terminal_open_sig().set(TerminalOpenState(true));
    queue.enqueue(op);
    note_op_enqueued(queue.pending_count());
}

/// Requests cancellation of the currently running Scoop CLI child process off the UI thread.
pub fn cancel_current_task() {
    if let Some(queue) = current_queue() {
        queue.mark_cancel_requested();
        notices().notify_warn("已请求终止当前任务");
        let _ = std::thread::Builder::new()
            .name("sundae-task-cancel".to_owned())
            .spawn(move || {
                queue.cancel_current();
            });
    }
}

/// Terminates any running Scoop child process during application quit.
pub fn shutdown_task_queue() {
    if let Some(queue) = take_queue() {
        queue.shutdown();
    }
}

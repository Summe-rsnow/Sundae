use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use super::command::{
    build_scoop_command, hide_console_window, resolve_scoop_ps1, terminate_child,
};
use super::decode::{broadcast_log, read_lossy_lines_cancellable};
use super::lock_unpoisoned;
use super::validate::ScoopOp;

const LOG_CHANNEL_CAPACITY: usize = 4096;
const PIPE_DRAIN_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);
const CHILD_WAIT_POLL: std::time::Duration = std::time::Duration::from_millis(25);

pub(super) struct ReaderDoneGuard(pub(super) Arc<(Mutex<usize>, Condvar)>);

impl Drop for ReaderDoneGuard {
    fn drop(&mut self) {
        let (lock, cv) = &*self.0;
        let mut count = lock_unpoisoned(lock);
        *count += 1;
        cv.notify_all();
    }
}

pub(super) fn wait_for_pipe_readers(
    readers_done: &(Mutex<usize>, Condvar),
    expected: usize,
    timeout: std::time::Duration,
) -> bool {
    let (lock, cv) = readers_done;
    let deadline = std::time::Instant::now() + timeout;
    let mut guard = lock_unpoisoned(lock);
    while *guard < expected {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return false;
        }
        let (next, _) = cv
            .wait_timeout(guard, remaining)
            .unwrap_or_else(|e| e.into_inner());
        guard = next;
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub id: u64,
    pub text: String,
    pub is_err: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskStatus {
    Idle,
    Running(ScoopOp),
    Success(ScoopOp),
    Failed { op: ScoopOp, error: String },
}

pub struct TaskQueue {
    sender: Sender<ScoopOp>,
    log_subscribers: Arc<Mutex<Vec<SyncSender<LogLine>>>>,
    status_subscribers: Arc<Mutex<Vec<Sender<TaskStatus>>>>,
    status: Arc<Mutex<TaskStatus>>,
    #[cfg(test)]
    pub(super) active_child: Arc<Mutex<Option<Child>>>,
    #[cfg(not(test))]
    active_child: Arc<Mutex<Option<Child>>>,
    cancelled_task: Arc<AtomicBool>,
    shutting_down: Arc<AtomicBool>,
    pending: Arc<AtomicUsize>,
    next_log_id: Arc<AtomicU64>,
}

impl Default for TaskQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskQueue {
    pub fn new() -> Self {
        let (sender, receiver) = channel::<ScoopOp>();
        let log_subscribers = Arc::new(Mutex::new(Vec::<SyncSender<LogLine>>::new()));
        let status_subscribers = Arc::new(Mutex::new(Vec::<Sender<TaskStatus>>::new()));
        let status = Arc::new(Mutex::new(TaskStatus::Idle));
        let active_child = Arc::new(Mutex::new(None));
        let cancelled_task = Arc::new(AtomicBool::new(false));
        let shutting_down = Arc::new(AtomicBool::new(false));
        let pending = Arc::new(AtomicUsize::new(0));
        let next_log_id = Arc::new(AtomicU64::new(1));

        let worker_subscribers = Arc::clone(&log_subscribers);
        let worker_status_subs = Arc::clone(&status_subscribers);
        let worker_status = Arc::clone(&status);
        let worker_child = Arc::clone(&active_child);
        let worker_cancelled = Arc::clone(&cancelled_task);
        let worker_shutdown = Arc::clone(&shutting_down);
        let worker_pending = Arc::clone(&pending);
        let worker_log_id = Arc::clone(&next_log_id);

        thread::spawn(move || {
            let emit_log = |subs_arc: &Arc<Mutex<Vec<SyncSender<LogLine>>>>,
                            id_counter: &Arc<AtomicU64>,
                            text: String,
                            is_err: bool| {
                let id = id_counter.fetch_add(1, Ordering::Relaxed);
                broadcast_log(subs_arc, LogLine { id, text, is_err });
            };

            while let Ok(op) = receiver.recv() {
                if worker_shutdown.load(Ordering::Acquire) {
                    worker_pending.fetch_sub(1, Ordering::SeqCst);
                    break;
                }
                worker_cancelled.store(false, Ordering::Release);

                let broadcast_status = |st: TaskStatus| {
                    *lock_unpoisoned(&worker_status) = st.clone();
                    let mut subs = lock_unpoisoned(&worker_status_subs);
                    subs.retain(|sub| sub.send(st.clone()).is_ok());
                };

                broadcast_status(TaskStatus::Running(op.clone()));
                emit_log(
                    &worker_subscribers,
                    &worker_log_id,
                    format!(">>> 开始执行: {}", op.display_name()),
                    false,
                );

                let scoop_ps1 = {
                    #[cfg(test)]
                    {
                        if matches!(op, ScoopOp::Custom(_)) {
                            None
                        } else {
                            resolve_scoop_ps1()
                        }
                    }
                    #[cfg(not(test))]
                    {
                        resolve_scoop_ps1()
                    }
                };

                let mut cmd = match build_scoop_command(&op, scoop_ps1.as_deref()) {
                    Ok(Some(c)) => c,
                    Ok(None) => {
                        worker_pending.fetch_sub(1, Ordering::SeqCst);
                        broadcast_status(TaskStatus::Success(op));
                        continue;
                    }
                    Err(err_msg) => {
                        let msg = format!("参数校验失败: {err_msg}");
                        emit_log(&worker_subscribers, &worker_log_id, msg.clone(), true);
                        worker_pending.fetch_sub(1, Ordering::SeqCst);
                        broadcast_status(TaskStatus::Failed { op, error: msg });
                        continue;
                    }
                };

                if worker_cancelled.load(Ordering::Acquire)
                    || worker_shutdown.load(Ordering::Acquire)
                {
                    worker_pending.fetch_sub(1, Ordering::SeqCst);
                    let msg = "任务已被取消或终止".to_string();
                    emit_log(&worker_subscribers, &worker_log_id, msg.clone(), true);
                    broadcast_status(TaskStatus::Failed { op, error: msg });
                    if worker_shutdown.load(Ordering::Acquire) {
                        break;
                    }
                    continue;
                }

                hide_console_window(&mut cmd);
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        let err_msg = format!("无法启动进程: {}", e);
                        emit_log(&worker_subscribers, &worker_log_id, err_msg.clone(), true);
                        worker_pending.fetch_sub(1, Ordering::SeqCst);
                        broadcast_status(TaskStatus::Failed { op, error: err_msg });
                        if worker_shutdown.load(Ordering::Acquire) {
                            break;
                        }
                        continue;
                    }
                };

                let stdout = child.stdout.take();
                let stderr = child.stderr.take();

                // Close the spawn/cancel race: check cancellation while holding `worker_child`.
                let mut cancelled_immediately = None;
                {
                    let mut slot = lock_unpoisoned(&worker_child);
                    *slot = Some(child);
                    if worker_cancelled.load(Ordering::Acquire)
                        || worker_shutdown.load(Ordering::Acquire)
                    {
                        cancelled_immediately = slot.take();
                    }
                }
                if let Some(mut c) = cancelled_immediately {
                    terminate_child(&mut c);
                    let _ = c.wait();
                    worker_pending.fetch_sub(1, Ordering::SeqCst);
                    let msg = "任务已被取消或终止".to_string();
                    emit_log(&worker_subscribers, &worker_log_id, msg.clone(), true);
                    broadcast_status(TaskStatus::Failed { op, error: msg });
                    if worker_shutdown.load(Ordering::Acquire) {
                        break;
                    }
                    continue;
                }

                let task_detached = Arc::new(AtomicBool::new(false));
                let readers_done = Arc::new((Mutex::new(0_usize), Condvar::new()));

                let log_subs_out = Arc::clone(&worker_subscribers);
                let id_out = Arc::clone(&worker_log_id);
                let detached_out = Arc::clone(&task_detached);
                let done_out = Arc::clone(&readers_done);
                let stdout_thread = thread::spawn(move || {
                    let _done = ReaderDoneGuard(done_out);
                    if let Some(out) = stdout {
                        read_lossy_lines_cancellable(
                            out,
                            false,
                            log_subs_out,
                            id_out,
                            &detached_out,
                        );
                    }
                });

                let log_subs_err = Arc::clone(&worker_subscribers);
                let id_err = Arc::clone(&worker_log_id);
                let detached_err = Arc::clone(&task_detached);
                let done_err = Arc::clone(&readers_done);
                let stderr_thread = thread::spawn(move || {
                    let _done = ReaderDoneGuard(done_err);
                    if let Some(err) = stderr {
                        read_lossy_lines_cancellable(
                            err,
                            true,
                            log_subs_err,
                            id_err,
                            &detached_err,
                        );
                    }
                });

                // Wait for child exit while reader threads actively drain pipes (no deadlock),
                // then bound pipe-reader joining in case a detached grandchild inherited handles.
                enum ChildPoll {
                    Running,
                    Done(Option<std::process::ExitStatus>),
                    WaitFallback(Option<Child>),
                }
                let exit_status = loop {
                    let poll = {
                        let mut slot = lock_unpoisoned(&worker_child);
                        match slot.as_mut() {
                            Some(c) => match c.try_wait() {
                                Ok(Some(status)) => {
                                    let _ = slot.take();
                                    ChildPoll::Done(Some(status))
                                }
                                Ok(None) => ChildPoll::Running,
                                Err(_) => ChildPoll::WaitFallback(slot.take()),
                            },
                            None => ChildPoll::Done(None),
                        }
                    };
                    match poll {
                        ChildPoll::Running => thread::sleep(CHILD_WAIT_POLL),
                        ChildPoll::Done(status) => break status,
                        ChildPoll::WaitFallback(mut c) => {
                            break c.as_mut().and_then(|child| child.wait().ok());
                        }
                    }
                };

                if !wait_for_pipe_readers(&readers_done, 2, PIPE_DRAIN_TIMEOUT) {
                    task_detached.store(true, Ordering::Release);
                    log::warn!(
                        "Detaching Scoop pipe reader thread(s) after child exit; inherited handle stayed open"
                    );
                }
                if stdout_thread.is_finished() {
                    let _ = stdout_thread.join();
                }
                if stderr_thread.is_finished() {
                    let _ = stderr_thread.join();
                }

                worker_pending.fetch_sub(1, Ordering::SeqCst);

                match exit_status {
                    Some(s) if s.success() => {
                        emit_log(
                            &worker_subscribers,
                            &worker_log_id,
                            format!("✓ 执行完成: {}", op.display_name()),
                            false,
                        );
                        broadcast_status(TaskStatus::Success(op));
                    }
                    Some(s) => {
                        let msg = format!("✖ 执行失败，退出码: {}", s.code().unwrap_or(-1));
                        emit_log(&worker_subscribers, &worker_log_id, msg.clone(), true);
                        broadcast_status(TaskStatus::Failed { op, error: msg });
                    }
                    None => {
                        let msg = "任务已被取消或终止".to_string();
                        emit_log(&worker_subscribers, &worker_log_id, msg.clone(), true);
                        broadcast_status(TaskStatus::Failed { op, error: msg });
                    }
                }

                if worker_shutdown.load(Ordering::Acquire) {
                    break;
                }
            }
        });

        Self {
            sender,
            log_subscribers,
            status_subscribers,
            status,
            active_child,
            cancelled_task,
            shutting_down,
            pending,
            next_log_id,
        }
    }

    pub fn enqueue(&self, op: ScoopOp) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        self.pending.fetch_add(1, Ordering::SeqCst);
        if self.sender.send(op).is_err() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    /// Marks the active task cancellation flag synchronously without blocking on child termination.
    pub fn mark_cancel_requested(&self) {
        self.cancelled_task.store(true, Ordering::Release);
    }

    pub fn cancel_current(&self) {
        self.cancelled_task.store(true, Ordering::Release);
        let mut child = lock_unpoisoned(&self.active_child).take();
        if let Some(ref mut c) = child {
            terminate_child(c);
            let _ = c.wait();
        }
    }

    /// Marks the queue as shutting down and terminates any running Scoop child process.
    pub fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        self.cancel_current();
    }

    pub fn subscribe_status(&self) -> Receiver<TaskStatus> {
        let (tx, rx) = channel();
        lock_unpoisoned(&self.status_subscribers).push(tx);
        rx
    }

    pub fn current_status(&self) -> TaskStatus {
        lock_unpoisoned(&self.status).clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.current_status(), TaskStatus::Running(_))
    }

    pub fn subscribe_logs(&self) -> Receiver<LogLine> {
        let (tx, rx) = sync_channel(LOG_CHANNEL_CAPACITY);
        lock_unpoisoned(&self.log_subscribers).push(tx);
        rx
    }

    pub fn next_log_id(&self) -> u64 {
        self.next_log_id.fetch_add(1, Ordering::Relaxed)
    }
}

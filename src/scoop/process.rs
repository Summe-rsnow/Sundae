use base64::Engine;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

use crate::scoop::env::ScoopEnv;

const MAX_SCOOP_NAME_LEN: usize = 128;
const MAX_BUCKET_URL_LEN: usize = 1024;

/// Validates a Scoop package or bucket name against a strict `[A-Za-z0-9._-]` allowlist
/// (must start with an ASCII alphanumeric character to reject CLI flags and dot-segments).
pub fn validate_scoop_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name != name.trim() {
        return Err("名称不能为空或包含首尾空白".to_owned());
    }
    if name.len() > MAX_SCOOP_NAME_LEN {
        return Err(format!("名称长度不能超过 {MAX_SCOOP_NAME_LEN} 个字符"));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("名称不能为空".to_owned());
    };
    if !first.is_ascii_alphanumeric() {
        return Err("名称必须以字母或数字开头".to_owned());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("名称仅允许包含字母、数字、点 (.)、下划线 (_) 和连字符 (-)".to_owned());
    }
    Ok(())
}

/// Validates a Scoop bucket repository URL (`https://`, `git://`, or an existing safe local directory).
pub fn validate_bucket_url(url: &str) -> Result<(), String> {
    if url.is_empty() || url != url.trim() {
        return Err("仓库地址不能为空或包含首尾空白".to_owned());
    }
    if url.len() > MAX_BUCKET_URL_LEN {
        return Err(format!("仓库地址长度不能超过 {MAX_BUCKET_URL_LEN} 个字符"));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("仓库地址不能包含空白或控制字符".to_owned());
    }
    const FORBIDDEN_CHARS: &[char] = &[
        '\'', '"', '`', '$', ';', '|', '&', '<', '>', '(', ')', '{', '}', '*', '?',
    ];
    if url.chars().any(|c| FORBIDDEN_CHARS.contains(&c)) {
        return Err("仓库地址包含不允许的特殊字符".to_owned());
    }

    if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("git://"))
    {
        if rest.is_empty() || rest.starts_with('/') || rest.starts_with('.') {
            return Err("仓库 URL 缺少有效的主机名".to_owned());
        }
        return Ok(());
    }

    if url.starts_with("http://") {
        return Err(
            "出于安全考虑，不支持明文 http:// 仓库地址，请使用 https:// 或 git://".to_owned(),
        );
    }

    let path = Path::new(url);
    if !url.starts_with('-') && path.is_absolute() && path.is_dir() {
        return Ok(());
    }

    Err("仓库地址仅支持 https://、git:// 或已存在的本地绝对目录路径".to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScoopOp {
    Install(String),
    Uninstall { name: String, purge: bool },
    Update(String),
    UpdateAll,
    Hold(String),
    Unhold(String),
    BucketAdd { name: String, url: Option<String> },
    BucketRm(String),
    BucketUpdate,
    Custom(Vec<String>),
}

impl ScoopOp {
    pub fn uninstall(name: impl Into<String>, purge: bool) -> Self {
        Self::Uninstall {
            name: name.into(),
            purge,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            ScoopOp::Install(name)
            | ScoopOp::Update(name)
            | ScoopOp::Hold(name)
            | ScoopOp::Unhold(name)
            | ScoopOp::BucketRm(name)
            | ScoopOp::Uninstall { name, .. } => validate_scoop_name(name),
            ScoopOp::BucketAdd { name, url } => {
                validate_scoop_name(name)?;
                if let Some(u) = url {
                    validate_bucket_url(u)?;
                }
                Ok(())
            }
            ScoopOp::UpdateAll | ScoopOp::BucketUpdate => Ok(()),
            ScoopOp::Custom(_) => Ok(()),
        }
    }

    pub fn to_args(&self) -> Vec<String> {
        match self {
            ScoopOp::Install(name) => vec!["install".into(), name.clone()],
            ScoopOp::Uninstall { name, purge } => {
                let mut args = vec!["uninstall".into(), name.clone()];
                if *purge {
                    args.push("--purge".into());
                }
                args
            }
            ScoopOp::Update(name) => vec!["update".into(), name.clone()],
            ScoopOp::UpdateAll => vec!["update".into(), "*".into()],
            ScoopOp::Hold(name) => vec!["hold".into(), name.clone()],
            ScoopOp::Unhold(name) => vec!["unhold".into(), name.clone()],
            ScoopOp::BucketAdd { name, url } => {
                let mut args = vec!["bucket".into(), "add".into(), name.clone()];
                if let Some(u) = url {
                    args.push(u.clone());
                }
                args
            }
            ScoopOp::BucketRm(name) => vec!["bucket".into(), "rm".into(), name.clone()],
            ScoopOp::BucketUpdate => vec!["update".into()],
            ScoopOp::Custom(args) => args.clone(),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            ScoopOp::Install(n) => format!("安装 {}", n),
            ScoopOp::Uninstall { name, purge } => {
                if *purge {
                    format!("卸载并清除数据 {}", name)
                } else {
                    format!("卸载 {}", name)
                }
            }
            ScoopOp::Update(n) => format!("更新 {}", n),
            ScoopOp::UpdateAll => "更新全部软件".to_string(),
            ScoopOp::Hold(n) => format!("锁定版本 {}", n),
            ScoopOp::Unhold(n) => format!("解锁版本 {}", n),
            ScoopOp::BucketAdd { name, .. } => format!("添加源 {}", name),
            ScoopOp::BucketRm(name) => format!("移除源 {}", name),
            ScoopOp::BucketUpdate => "同步全部仓库源".to_string(),
            ScoopOp::Custom(args) => args.join(" "),
        }
    }
}

fn ps_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand`.
pub fn encode_powershell_script(args: &[String]) -> String {
    let quoted_args: Vec<String> = args.iter().map(|a| ps_single_quote(a)).collect();
    let script = format!("& scoop {}", quoted_args.join(" "));
    let utf16_bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16_bytes)
}

fn resolve_scoop_ps1() -> Option<PathBuf> {
    if let Some(ps1) = ScoopEnv::detect().scoop_ps1_path() {
        return Some(ps1);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join("scoop.ps1");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Builds a safe OS [`Command`] for `op` without ever passing `-Command` string evaluation.
pub fn build_scoop_command(
    op: &ScoopOp,
    scoop_ps1: Option<&Path>,
) -> Result<Option<Command>, String> {
    op.validate()?;
    match op {
        ScoopOp::Custom(args) => {
            if args.is_empty() {
                return Ok(None);
            }
            let mut cmd = Command::new(&args[0]);
            if args.len() > 1 {
                cmd.args(&args[1..]);
            }
            Ok(Some(cmd))
        }
        _ => {
            let args = op.to_args();
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass"]);
            if let Some(ps1) = scoop_ps1 {
                cmd.arg("-File").arg(ps1).args(&args);
            } else {
                let encoded = encode_powershell_script(&args);
                cmd.args(["-EncodedCommand", &encoded]);
            }
            Ok(Some(cmd))
        }
    }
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
    log_subscribers: Arc<Mutex<Vec<Sender<LogLine>>>>,
    status_subscribers: Arc<Mutex<Vec<Sender<TaskStatus>>>>,
    status: Arc<Mutex<TaskStatus>>,
    active_child: Arc<Mutex<Option<Child>>>,
    pending: Arc<AtomicUsize>,
    next_log_id: Arc<AtomicU64>,
}

impl Default for TaskQueue {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "windows")]
fn hide_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
fn hide_console_window(_cmd: &mut Command) {}

impl TaskQueue {
    pub fn new() -> Self {
        let (sender, receiver) = channel::<ScoopOp>();
        let log_subscribers = Arc::new(Mutex::new(Vec::<Sender<LogLine>>::new()));
        let status_subscribers = Arc::new(Mutex::new(Vec::<Sender<TaskStatus>>::new()));
        let status = Arc::new(Mutex::new(TaskStatus::Idle));
        let active_child = Arc::new(Mutex::new(None));
        let pending = Arc::new(AtomicUsize::new(0));
        let next_log_id = Arc::new(AtomicU64::new(1));

        let worker_subscribers = Arc::clone(&log_subscribers);
        let worker_status_subs = Arc::clone(&status_subscribers);
        let worker_status = Arc::clone(&status);
        let worker_child = Arc::clone(&active_child);
        let worker_pending = Arc::clone(&pending);
        let worker_log_id = Arc::clone(&next_log_id);

        thread::spawn(move || {
            let emit_log = |subs_arc: &Arc<Mutex<Vec<Sender<LogLine>>>>,
                            id_counter: &Arc<AtomicU64>,
                            text: String,
                            is_err: bool| {
                let id = id_counter.fetch_add(1, Ordering::Relaxed);
                let line = LogLine { id, text, is_err };
                let mut subs = lock_unpoisoned(subs_arc);
                subs.retain(|sub| sub.send(line.clone()).is_ok());
            };

            while let Ok(op) = receiver.recv() {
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

                let scoop_ps1 = match &op {
                    ScoopOp::Custom(_) => None,
                    _ => resolve_scoop_ps1(),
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

                hide_console_window(&mut cmd);
                cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        let err_msg = format!("无法启动进程: {}", e);
                        emit_log(&worker_subscribers, &worker_log_id, err_msg.clone(), true);
                        worker_pending.fetch_sub(1, Ordering::SeqCst);
                        broadcast_status(TaskStatus::Failed { op, error: err_msg });
                        continue;
                    }
                };

                let stdout = child.stdout.take();
                let stderr = child.stderr.take();

                *lock_unpoisoned(&worker_child) = Some(child);

                let log_subs_out = Arc::clone(&worker_subscribers);
                let id_out = Arc::clone(&worker_log_id);
                let stdout_thread = thread::spawn(move || {
                    if let Some(out) = stdout {
                        let reader = BufReader::new(out);
                        for line in reader.lines().map_while(Result::ok) {
                            let id = id_out.fetch_add(1, Ordering::Relaxed);
                            let entry = LogLine {
                                id,
                                text: line,
                                is_err: false,
                            };
                            let mut subs = lock_unpoisoned(&log_subs_out);
                            subs.retain(|sub| sub.send(entry.clone()).is_ok());
                        }
                    }
                });

                let log_subs_err = Arc::clone(&worker_subscribers);
                let id_err = Arc::clone(&worker_log_id);
                let stderr_thread = thread::spawn(move || {
                    if let Some(err) = stderr {
                        let reader = BufReader::new(err);
                        for line in reader.lines().map_while(Result::ok) {
                            let id = id_err.fetch_add(1, Ordering::Relaxed);
                            let entry = LogLine {
                                id,
                                text: line,
                                is_err: true,
                            };
                            let mut subs = lock_unpoisoned(&log_subs_err);
                            subs.retain(|sub| sub.send(entry.clone()).is_ok());
                        }
                    }
                });

                let _ = stdout_thread.join();
                let _ = stderr_thread.join();

                let exit_status = {
                    let mut lock = lock_unpoisoned(&worker_child);
                    if let Some(mut c) = lock.take() {
                        c.wait().ok()
                    } else {
                        None
                    }
                };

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
            }
        });

        Self {
            sender,
            log_subscribers,
            status_subscribers,
            status,
            active_child,
            pending,
            next_log_id,
        }
    }

    pub fn enqueue(&self, op: ScoopOp) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        if self.sender.send(op).is_err() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    pub fn cancel_current(&self) {
        let mut lock = lock_unpoisoned(&self.active_child);
        if let Some(mut child) = lock.take() {
            #[cfg(target_os = "windows")]
            {
                let pid = child.id();
                let mut kill_cmd = Command::new("taskkill");
                kill_cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
                hide_console_window(&mut kill_cmd);
                let _ = kill_cmd.spawn().and_then(|mut k| k.wait());
            }
            let _ = child.kill();
        }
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
        let (tx, rx) = channel();
        lock_unpoisoned(&self.log_subscribers).push(tx);
        rx
    }

    pub fn next_log_id(&self) -> u64 {
        self.next_log_id.fetch_add(1, Ordering::Relaxed)
    }
}

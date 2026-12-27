use base64::Engine;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

use crate::scoop::env::ScoopEnv;

const MAX_SCOOP_NAME_LEN: usize = 128;
const MAX_BUCKET_URL_LEN: usize = 1024;
const MAX_LOG_LINE_BYTES: usize = 8192;
const LOG_CHANNEL_CAPACITY: usize = 4096;

#[cfg(target_os = "windows")]
fn system32_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32")
}

#[cfg(target_os = "windows")]
fn resolve_powershell_exe() -> PathBuf {
    system32_dir()
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

#[cfg(not(target_os = "windows"))]
fn resolve_powershell_exe() -> PathBuf {
    PathBuf::from("powershell")
}

#[cfg(target_os = "windows")]
fn resolve_taskkill_exe() -> PathBuf {
    system32_dir().join("taskkill.exe")
}

/// Validates a Scoop package target in either `name` or `bucket/name` form.
pub fn validate_package_spec(spec: &str) -> Result<(), String> {
    if let Some((bucket, name)) = spec.split_once('/') {
        if name.contains('/') {
            return Err("软件包标识最多只能包含一个 '/' (bucket/name)".to_owned());
        }
        validate_scoop_name(bucket)?;
        validate_scoop_name(name)
    } else {
        validate_scoop_name(spec)
    }
}

#[cfg(target_os = "windows")]
fn decode_ansi_cp_acp(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    let len = i32::try_from(bytes.len()).ok()?;
    const CP_ACP: u32 = 0;

    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            dw_flags: u32,
            lp_multi_byte_str: *const u8,
            cb_multi_byte: i32,
            lp_wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
    }

    // SAFETY: `bytes` is a live non-empty slice of length `len`; passing null/0 queries the required UTF-16 length.
    let needed =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return None;
    }
    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` has length `needed` as reported by the sizing call above.
    let written =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), needed) };
    if written <= 0 {
        return None;
    }
    wide.truncate(written as usize);
    Some(String::from_utf16_lossy(&wide))
}

fn decode_output_bytes(bytes: &[u8], truncated: bool) -> String {
    match std::str::from_utf8(bytes) {
        Ok(utf8) => utf8.to_owned(),
        Err(err) if truncated && err.error_len().is_none() => {
            // Truncated mid-codepoint at the end of valid UTF-8; drop the incomplete tail.
            let valid = &bytes[..err.valid_up_to()];
            std::str::from_utf8(valid).unwrap_or_default().to_owned()
        }
        Err(_) => {
            #[cfg(target_os = "windows")]
            if let Some(decoded) = decode_ansi_cp_acp(bytes) {
                return decoded;
            }
            String::from_utf8_lossy(bytes).into_owned()
        }
    }
}

fn broadcast_log(log_subs: &Arc<Mutex<Vec<SyncSender<LogLine>>>>, entry: LogLine) {
    let mut subs = lock_unpoisoned(log_subs);
    subs.retain(|sub| match sub.try_send(entry.clone()) {
        Ok(()) | Err(TrySendError::Full(_)) => true,
        Err(TrySendError::Disconnected(_)) => false,
    });
}

fn read_lossy_lines(
    mut stream: impl std::io::Read,
    is_err: bool,
    log_subs: Arc<Mutex<Vec<SyncSender<LogLine>>>>,
    id_counter: Arc<AtomicU64>,
) {
    let mut chunk = [0u8; 4096];
    let mut line = Vec::with_capacity(512);
    let mut truncated = false;
    let mut pending_cr = false;

    let emit = |buf: &mut Vec<u8>, was_truncated: &mut bool| {
        let mut text = decode_output_bytes(buf, *was_truncated);
        if *was_truncated {
            text.push_str("...");
        }
        buf.clear();
        *was_truncated = false;
        let id = id_counter.fetch_add(1, Ordering::Relaxed);
        broadcast_log(&log_subs, LogLine { id, text, is_err });
    };

    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                if !line.is_empty() || truncated {
                    emit(&mut line, &mut truncated);
                }
                break;
            }
            Ok(n) => {
                for &b in &chunk[..n] {
                    if pending_cr {
                        pending_cr = false;
                        if b == b'\n' {
                            continue;
                        }
                    }
                    if b == b'\n' || b == b'\r' {
                        if b == b'\r' {
                            pending_cr = true;
                        }
                        emit(&mut line, &mut truncated);
                    } else if line.len() < MAX_LOG_LINE_BYTES {
                        line.push(b);
                    } else {
                        truncated = true;
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                if !line.is_empty() || truncated {
                    emit(&mut line, &mut truncated);
                }
                break;
            }
        }
    }
}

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
    Uninstall {
        name: String,
        purge: bool,
    },
    Update(String),
    UpdateAll,
    Hold(String),
    Unhold(String),
    BucketAdd {
        name: String,
        url: Option<String>,
    },
    BucketRm(String),
    BucketUpdate,
    #[cfg(test)]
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
            ScoopOp::Install(spec) => validate_package_spec(spec),
            ScoopOp::Update(name)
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
            #[cfg(test)]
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
            #[cfg(test)]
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
            #[cfg(test)]
            ScoopOp::Custom(args) => args.join(" "),
        }
    }
}

fn ps_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn encode_powershell_script_for_target(scoop_ps1: Option<&Path>, args: &[String]) -> String {
    let quoted_args: Vec<String> = args.iter().map(|a| ps_single_quote(a)).collect();
    let target = match scoop_ps1 {
        Some(ps1) => ps_single_quote(&ps1.to_string_lossy()),
        None => "scoop".to_owned(),
    };
    let script = format!(
        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [System.Text.UTF8Encoding]::new($false); & {target} {}",
        quoted_args.join(" ")
    );
    let utf16_bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16_bytes)
}

/// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand` invoking `scoop`.
pub fn encode_powershell_script(args: &[String]) -> String {
    encode_powershell_script_for_target(None, args)
}

/// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand` invoking an explicit `scoop.ps1`.
pub fn encode_powershell_script_for_ps1(ps1: &Path, args: &[String]) -> String {
    encode_powershell_script_for_target(Some(ps1), args)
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
    #[cfg(test)]
    if let ScoopOp::Custom(args) = op {
        if args.is_empty() {
            return Ok(None);
        }
        let mut cmd = Command::new(&args[0]);
        if args.len() > 1 {
            cmd.args(&args[1..]);
        }
        return Ok(Some(cmd));
    }

    let args = op.to_args();
    let mut cmd = Command::new(resolve_powershell_exe());
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass"]);
    let encoded = encode_powershell_script_for_target(scoop_ps1, &args);
    cmd.args(["-EncodedCommand", &encoded]);
    Ok(Some(cmd))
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

#[cfg(target_os = "windows")]
fn hide_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
fn hide_console_window(_cmd: &mut Command) {}

fn terminate_child(child: &mut Child) {
    #[cfg(target_os = "windows")]
    {
        let pid = child.id();
        let mut kill_cmd = Command::new(resolve_taskkill_exe());
        kill_cmd
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console_window(&mut kill_cmd);
        if let Ok(mut k) = kill_cmd.spawn() {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            loop {
                match k.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if std::time::Instant::now() < deadline => {
                        thread::sleep(std::time::Duration::from_millis(25));
                    }
                    _ => {
                        let _ = k.kill();
                        let _ = k.wait();
                        break;
                    }
                }
            }
        }
    }
    let _ = child.kill();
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

                let log_subs_out = Arc::clone(&worker_subscribers);
                let id_out = Arc::clone(&worker_log_id);
                let stdout_thread = thread::spawn(move || {
                    if let Some(out) = stdout {
                        read_lossy_lines(out, false, log_subs_out, id_out);
                    }
                });

                let log_subs_err = Arc::clone(&worker_subscribers);
                let id_err = Arc::clone(&worker_log_id);
                let stderr_thread = thread::spawn(move || {
                    if let Some(err) = stderr {
                        read_lossy_lines(err, true, log_subs_err, id_err);
                    }
                });

                let _ = stdout_thread.join();
                let _ = stderr_thread.join();

                let child = lock_unpoisoned(&worker_child).take();
                let exit_status = child.and_then(|mut c| c.wait().ok());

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn task_queue_executes_custom_op_and_decodes_lossy_utf8() {
        let queue = TaskQueue::new();
        assert_eq!(queue.current_status(), TaskStatus::Idle);
        assert_eq!(queue.pending_count(), 0);

        let log_rx = queue.subscribe_logs();
        let status_rx = queue.subscribe_status();
        #[cfg(windows)]
        let custom_args = vec![
            "cmd.exe".into(),
            "/c".into(),
            "echo".into(),
            "hello_sundae".into(),
        ];
        #[cfg(not(windows))]
        let custom_args = vec!["sh".into(), "-c".into(), "echo hello_sundae".into()];
        queue.enqueue(ScoopOp::Custom(custom_args));

        let mut received_hello = false;
        let mut received_success = false;
        for _ in 0..60 {
            while let Ok(line) = log_rx.try_recv() {
                assert!(line.id > 0);
                if line.text.contains("hello_sundae") {
                    received_hello = true;
                }
            }
            while let Ok(st) = status_rx.try_recv() {
                if matches!(st, TaskStatus::Success(_)) {
                    received_success = true;
                }
            }
            if received_hello && received_success {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        assert!(received_hello, "expected hello_sundae in log stream");
        assert!(received_success, "expected TaskStatus::Success");
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn read_lossy_lines_decodes_utf8_and_non_utf8_bytes() {
        // First line: valid UTF-8 Chinese. Second line: GBK/ANSI bytes (0xB0 0xA1) surrounded by ASCII.
        let mut raw = Vec::new();
        raw.extend_from_slice("安装成功\r\n".as_bytes());
        raw.extend_from_slice(b"prefix \xb0\xa1 suffix\r\nthird line\n");
        let subs = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = sync_channel(64);
        lock_unpoisoned(&subs).push(tx);
        let id = Arc::new(AtomicU64::new(1));

        read_lossy_lines(&raw[..], false, subs, id);

        let lines: Vec<LogLine> = rx.try_iter().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "安装成功");
        assert!(lines[1].text.starts_with("prefix "));
        assert!(lines[1].text.ends_with(" suffix"));
        assert!(lines[1].text.len() > "prefix  suffix".len());
        #[cfg(not(target_os = "windows"))]
        assert!(lines[1].text.contains('\u{FFFD}'));
        assert_eq!(lines[2].text, "third line");
    }

    #[test]
    fn read_lossy_lines_caps_unbounded_line_and_splits_cr_lf() {
        let mut raw = vec![b'x'; MAX_LOG_LINE_BYTES + 4096];
        raw.push(b'\n');
        raw.extend_from_slice(b"step 1\rstep 2\r\nfinal");

        let subs = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = sync_channel(64);
        lock_unpoisoned(&subs).push(tx);
        let id = Arc::new(AtomicU64::new(1));

        read_lossy_lines(&raw[..], false, subs, id);

        let lines: Vec<LogLine> = rx.try_iter().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].text.len(), MAX_LOG_LINE_BYTES + 3);
        assert!(lines[0].text.ends_with("..."));
        assert_eq!(lines[1].text, "step 1");
        assert_eq!(lines[2].text, "step 2");
        assert_eq!(lines[3].text, "final");
    }

    #[test]
    fn broadcast_log_drops_when_bounded_channel_full_without_disconnecting() {
        let subs = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = sync_channel(2);
        lock_unpoisoned(&subs).push(tx);

        for i in 1..=5 {
            broadcast_log(
                &subs,
                LogLine {
                    id: i,
                    text: format!("line {i}"),
                    is_err: false,
                },
            );
        }

        // Subscriber must remain registered even after overflow drops.
        assert_eq!(lock_unpoisoned(&subs).len(), 1);
        let received: Vec<u64> = rx.try_iter().map(|l| l.id).collect();
        assert_eq!(received, vec![1, 2]);

        // After draining, subscriber continues receiving new lines.
        broadcast_log(
            &subs,
            LogLine {
                id: 6,
                text: "line 6".to_owned(),
                is_err: false,
            },
        );
        assert_eq!(rx.try_recv().unwrap().id, 6);

        // Once receiver is dropped, subscriber is pruned.
        drop(rx);
        broadcast_log(
            &subs,
            LogLine {
                id: 7,
                text: "line 7".to_owned(),
                is_err: false,
            },
        );
        assert!(lock_unpoisoned(&subs).is_empty());
    }

    #[test]
    fn task_queue_cancel_current_terminates_running_process() {
        let queue = TaskQueue::new();
        let status_rx = queue.subscribe_status();
        #[cfg(windows)]
        let sleep_args = vec![
            resolve_powershell_exe().to_string_lossy().into_owned(),
            "-NoProfile".into(),
            "-Command".into(),
            "Start-Sleep -Seconds 30".into(),
        ];
        #[cfg(not(windows))]
        let sleep_args = vec!["sleep".into(), "30".into()];

        queue.enqueue(ScoopOp::Custom(sleep_args));

        // Wait until the worker actually spawns and stores the child process.
        let mut started = false;
        for _ in 0..80 {
            if lock_unpoisoned(&queue.active_child).is_some() {
                started = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(started, "child process should start promptly");

        let cancel_start = std::time::Instant::now();
        queue.cancel_current();

        let mut failed = false;
        for _ in 0..80 {
            while let Ok(st) = status_rx.try_recv() {
                if matches!(st, TaskStatus::Failed { .. }) {
                    failed = true;
                }
            }
            if failed {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        assert!(failed, "cancelled task should report TaskStatus::Failed");
        assert!(
            cancel_start.elapsed() < Duration::from_secs(5),
            "cancellation should complete promptly"
        );
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn task_queue_shutdown_stops_running_process_and_ignores_new_ops() {
        let queue = TaskQueue::new();
        #[cfg(windows)]
        let sleep_args = vec![
            resolve_powershell_exe().to_string_lossy().into_owned(),
            "-NoProfile".into(),
            "-Command".into(),
            "Start-Sleep -Seconds 30".into(),
        ];
        #[cfg(not(windows))]
        let sleep_args = vec!["sleep".into(), "30".into()];

        queue.enqueue(ScoopOp::Custom(sleep_args));

        for _ in 0..80 {
            if lock_unpoisoned(&queue.active_child).is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let start = std::time::Instant::now();
        queue.shutdown();
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "shutdown should terminate child promptly"
        );

        // Enqueueing after shutdown is a no-op.
        queue.enqueue(ScoopOp::Custom(vec!["echo".into(), "ignored".into()]));
        for _ in 0..40 {
            if queue.pending_count() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn validate_package_spec_allows_bucket_qualified_and_rejects_bad() {
        assert!(validate_package_spec("git").is_ok());
        assert!(validate_package_spec("extras/ripgrep").is_ok());
        assert!(validate_package_spec("main/7zip").is_ok());
        assert!(validate_package_spec("a/b/c").is_err());
        assert!(validate_package_spec("../git").is_err());
        assert!(validate_package_spec("main/").is_err());
        assert!(validate_package_spec("/git").is_err());
        assert!(validate_package_spec("main/git;calc").is_err());
        assert!(validate_scoop_name("main/git").is_err());
    }
}

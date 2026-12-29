use std::sync::atomic::AtomicU64;
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use super::command::ps_single_quote;
#[cfg(windows)]
use super::command::resolve_powershell_exe;
use super::decode::{MAX_LOG_LINE_BYTES, broadcast_log, read_lossy_lines};
use super::lock_unpoisoned;
use super::queue::{LogLine, ReaderDoneGuard, TaskQueue, TaskStatus, wait_for_pipe_readers};
use super::validate::{ScoopOp, validate_package_spec, validate_scoop_name};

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

#[test]
fn ps_single_quote_hardens_ascii_and_curly_single_quotes() {
    assert_eq!(ps_single_quote("plain"), "'plain'");
    assert_eq!(ps_single_quote("O'Brien"), "'O''Brien'");
    assert_eq!(
        ps_single_quote("O\u{2018}\u{2019}\u{201A}\u{201B}'x"),
        "$('O' + [string][char]0x2018 + [string][char]0x2019 + [string][char]0x201a + [string][char]0x201b + '''x')"
    );
    assert_eq!(ps_single_quote("\u{2019}"), "$([string][char]0x2019)");
}

#[test]
fn wait_for_pipe_readers_bounds_blocked_reader_and_wakes_promptly() {
    let blocked = Arc::new((Mutex::new(1_usize), Condvar::new()));
    let start = std::time::Instant::now();
    assert!(!wait_for_pipe_readers(
        &blocked,
        2,
        Duration::from_millis(60)
    ));
    assert!(start.elapsed() < Duration::from_secs(1));

    let done = Arc::new((Mutex::new(0_usize), Condvar::new()));
    let done_clone = Arc::clone(&done);
    let t = thread::spawn(move || {
        let _g1 = ReaderDoneGuard(Arc::clone(&done_clone));
        let _g2 = ReaderDoneGuard(done_clone);
    });
    assert!(wait_for_pipe_readers(&done, 2, Duration::from_secs(1)));
    t.join().unwrap();
}

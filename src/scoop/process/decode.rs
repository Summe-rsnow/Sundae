use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex};

use super::lock_unpoisoned;
use super::queue::LogLine;

#[cfg(test)]
pub(super) const MAX_LOG_LINE_BYTES: usize = 8192;
#[cfg(not(test))]
const MAX_LOG_LINE_BYTES: usize = 8192;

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

pub(super) fn broadcast_log(log_subs: &Arc<Mutex<Vec<SyncSender<LogLine>>>>, entry: LogLine) {
    let mut subs = lock_unpoisoned(log_subs);
    subs.retain(|sub| match sub.try_send(entry.clone()) {
        Ok(()) | Err(TrySendError::Full(_)) => true,
        Err(TrySendError::Disconnected(_)) => false,
    });
}

#[cfg(test)]
pub(super) fn read_lossy_lines(
    stream: impl std::io::Read,
    is_err: bool,
    log_subs: Arc<Mutex<Vec<SyncSender<LogLine>>>>,
    id_counter: Arc<AtomicU64>,
) {
    let detached = AtomicBool::new(false);
    read_lossy_lines_cancellable(stream, is_err, log_subs, id_counter, &detached);
}

pub(super) fn read_lossy_lines_cancellable(
    mut stream: impl std::io::Read,
    is_err: bool,
    log_subs: Arc<Mutex<Vec<SyncSender<LogLine>>>>,
    id_counter: Arc<AtomicU64>,
    detached: &AtomicBool,
) {
    let mut chunk = [0u8; 4096];
    let mut line = Vec::with_capacity(512);
    let mut truncated = false;
    let mut pending_cr = false;

    let emit = |buf: &mut Vec<u8>, was_truncated: &mut bool| {
        if detached.load(Ordering::Acquire) {
            buf.clear();
            *was_truncated = false;
            return;
        }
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

//! Scoop CLI validation, PowerShell command construction, log decoding, and background task queue.

mod command;
mod decode;
mod queue;
mod validate;

#[cfg(test)]
mod tests;

use std::sync::{Mutex, MutexGuard};

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub use command::{
    build_scoop_command, encode_powershell_script, encode_powershell_script_for_ps1,
};
pub use queue::{LogLine, TaskQueue, TaskStatus};
pub use validate::{ScoopOp, validate_bucket_url, validate_package_spec, validate_scoop_name};

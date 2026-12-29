use base64::Engine;
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::process::Stdio;
use std::process::{Child, Command};
#[cfg(target_os = "windows")]
use std::thread;

use crate::scoop::env::ScoopEnv;

use super::validate::ScoopOp;

#[cfg(target_os = "windows")]
fn system32_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32")
}

#[cfg(target_os = "windows")]
pub(super) fn resolve_powershell_exe() -> PathBuf {
    system32_dir()
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

#[cfg(not(target_os = "windows"))]
pub(super) fn resolve_powershell_exe() -> PathBuf {
    PathBuf::from("powershell")
}

#[cfg(target_os = "windows")]
fn resolve_taskkill_exe() -> PathBuf {
    system32_dir().join("taskkill.exe")
}

pub(super) use bento::ps_single_quote;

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

pub(super) fn resolve_scoop_ps1() -> Option<PathBuf> {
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

#[cfg(target_os = "windows")]
pub(super) fn hide_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
pub(super) fn hide_console_window(_cmd: &mut Command) {}

pub(super) fn terminate_child(child: &mut Child) {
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

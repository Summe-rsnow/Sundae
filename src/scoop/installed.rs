use crate::scoop::config::strip_utf8_bom;
use crate::scoop::env::ScoopEnv;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppInstallStatus {
    Installed,
    Held,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub name: String,
    pub version: String,
    pub bucket: Option<String>,
    pub status: AppInstallStatus,
    pub path: PathBuf,
    pub manifest_path: PathBuf,
}

impl InstalledApp {
    pub fn is_held(&self) -> bool {
        self.status == AppInstallStatus::Held
    }

    pub fn is_failed(&self) -> bool {
        self.status == AppInstallStatus::Failed
    }
}

#[derive(Deserialize)]
struct MinimalManifest {
    version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CurrentDirProbe {
    /// `current` resolves to an accessible directory (or junction targeting one).
    AccessibleDir,
    /// `current` entry does not exist (`ErrorKind::NotFound` on `symlink_metadata`).
    Missing,
    /// `current` link/reparse entry exists, but traversing to its target returned `NotFound`.
    BrokenTarget,
    /// `current` exists, but probing hit a transient/access/reparse error (e.g.
    /// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION`, `ERROR_UNTRUSTED_MOUNT_POINT`).
    /// Existing junctions under transient errors are not blindly mislabeled `安装异常`.
    InaccessibleLink,
    /// `current` exists as a non-directory entry.
    NotADirectory,
}

impl CurrentDirProbe {
    fn is_present(self) -> bool {
        matches!(self, Self::AccessibleDir | Self::InaccessibleLink)
    }
}

fn probe_current_dir(current_dir: &Path) -> CurrentDirProbe {
    match fs::symlink_metadata(current_dir) {
        Ok(sym_meta) => {
            if sym_meta.file_type().is_symlink() || is_reparse_point(&sym_meta) {
                match fs::metadata(current_dir) {
                    Ok(meta) if meta.is_dir() => CurrentDirProbe::AccessibleDir,
                    Ok(_) => {
                        log::warn!(
                            "Scoop current entry is not a directory: {}",
                            current_dir.display()
                        );
                        CurrentDirProbe::NotADirectory
                    }
                    Err(err) => {
                        log::warn!(
                            "Failed to traverse Scoop current junction {} (kind={:?}, os_error={:?}): {}",
                            current_dir.display(),
                            err.kind(),
                            err.raw_os_error(),
                            err
                        );
                        if err.kind() == std::io::ErrorKind::NotFound {
                            CurrentDirProbe::BrokenTarget
                        } else {
                            CurrentDirProbe::InaccessibleLink
                        }
                    }
                }
            } else if sym_meta.is_dir() {
                CurrentDirProbe::AccessibleDir
            } else {
                log::warn!(
                    "Scoop current entry is not a directory: {}",
                    current_dir.display()
                );
                CurrentDirProbe::NotADirectory
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => CurrentDirProbe::Missing,
        Err(err) => {
            log::warn!(
                "Failed to stat Scoop current entry {} (kind={:?}, os_error={:?}): {}",
                current_dir.display(),
                err.kind(),
                err.raw_os_error(),
                err
            );
            CurrentDirProbe::InaccessibleLink
        }
    }
}

#[cfg(windows)]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_meta: &fs::Metadata) -> bool {
    false
}

pub struct InstalledManager;

impl InstalledManager {
    pub fn scan_installed(env: &ScoopEnv) -> Vec<InstalledApp> {
        let apps_dir = env.apps_dir();
        if !apps_dir.exists() {
            return Vec::new();
        }

        let entries = match fs::read_dir(&apps_dir) {
            Ok(e) => e,
            Err(_) => return Vec::new(),
        };

        let app_paths: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let app_path = entry.path();
                if !app_path.is_dir() {
                    return None;
                }
                let name = app_path.file_name().and_then(|n| n.to_str())?;
                if name.eq_ignore_ascii_case("scoop") || name.starts_with('.') {
                    return None;
                }
                Some((name.to_string(), app_path))
            })
            .collect();

        let mut installed: Vec<InstalledApp> = if app_paths.len() <= 8 {
            app_paths
                .into_iter()
                .map(|(app_name, app_path)| Self::inspect_app(app_name, app_path))
                .collect()
        } else {
            let workers = thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(2, 8);
            let chunk_size = app_paths.len().div_ceil(workers);
            thread::scope(|s| {
                let mut handles = Vec::new();
                let mut iter = app_paths.into_iter();
                loop {
                    let chunk: Vec<(String, PathBuf)> = iter.by_ref().take(chunk_size).collect();
                    if chunk.is_empty() {
                        break;
                    }
                    handles.push(s.spawn(move || {
                        chunk
                            .into_iter()
                            .map(|(app_name, app_path)| Self::inspect_app(app_name, app_path))
                            .collect::<Vec<_>>()
                    }));
                }
                let mut out = Vec::new();
                for handle in handles {
                    if let Ok(part) = handle.join() {
                        out.extend(part);
                    }
                }
                out
            })
        };

        installed.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
        installed
    }

    fn inspect_app(app_name: String, app_path: PathBuf) -> InstalledApp {
        let current_dir = app_path.join("current");
        let current_probe = probe_current_dir(&current_dir);
        let target_dirs = if current_probe == CurrentDirProbe::AccessibleDir {
            let mut dirs = vec![current_dir.clone()];
            if let Ok(entries) = fs::read_dir(&app_path) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() && p != current_dir {
                        dirs.push(p);
                    }
                }
            }
            dirs
        } else {
            let mut dirs = Vec::new();
            if let Ok(entries) = fs::read_dir(&app_path) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() && p != current_dir {
                        dirs.push(p);
                    }
                }
            }
            if dirs.is_empty() {
                dirs.push(app_path.clone());
            }
            dirs
        };

        let manifest_names = [
            "manifest.json",
            "scoop-manifest.json",
            "install.json",
            "scoop-install.json",
        ];

        let mut found_version = "Unknown".to_string();
        let mut found_manifest = current_dir.join("manifest.json");

        for dir in &target_dirs {
            for m_name in &manifest_names {
                let m_path = dir.join(m_name);
                if m_path.exists() {
                    found_manifest = m_path.clone();
                    if let Some(v) = Self::extract_version(&m_path) {
                        found_version = v;
                        break;
                    }
                }
            }
            if found_version != "Unknown" {
                break;
            }
        }

        // Fallback: directory name of version folder (e.g. apps/ghidra/12.2-20261016)
        if found_version == "Unknown" {
            for dir in &target_dirs {
                if let Some(dirname) = dir.file_name().and_then(|n| n.to_str()) {
                    let lower = dirname.to_ascii_lowercase();
                    if lower != "current" && lower != "cache" && lower != ".git" {
                        found_version = dirname.to_string();
                        break;
                    }
                }
            }
        }

        // Check hold status & bucket from scoop-install.json / install.json
        let mut is_held = app_path.join(".hold").exists()
            || (current_probe == CurrentDirProbe::AccessibleDir
                && current_dir.join(".hold").exists());
        let mut bucket: Option<String> = None;

        for dir in &target_dirs {
            for name in &["scoop-install.json", "install.json"] {
                let p = dir.join(name);
                if p.exists()
                    && let Ok(content) = fs::read_to_string(&p)
                    && let Ok(val) =
                        serde_json::from_str::<serde_json::Value>(strip_utf8_bom(&content))
                {
                    if val.get("hold").and_then(|h| h.as_bool()) == Some(true) {
                        is_held = true;
                    }
                    if bucket.is_none() {
                        bucket = val
                            .get("bucket")
                            .and_then(|b| b.as_str())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                    }
                }
            }
        }

        let has_valid_manifest = target_dirs
            .iter()
            .any(|d| manifest_names.iter().any(|m| d.join(m).exists()));

        let is_failed = !current_probe.is_present() || !has_valid_manifest;

        let status = if is_failed {
            AppInstallStatus::Failed
        } else if is_held {
            AppInstallStatus::Held
        } else {
            AppInstallStatus::Installed
        };

        let version = if is_failed {
            if found_version != "Unknown" {
                format!("{} (安装未完成)", found_version)
            } else {
                "安装未完成".to_string()
            }
        } else {
            found_version
        };

        InstalledApp {
            name: app_name,
            version,
            bucket,
            status,
            path: if current_probe.is_present() {
                current_dir
            } else {
                app_path
            },
            manifest_path: found_manifest,
        }
    }

    fn extract_version(manifest_path: &Path) -> Option<String> {
        let content = fs::read_to_string(manifest_path).ok()?;
        let parsed: MinimalManifest = serde_json::from_str(strip_utf8_bom(&content)).ok()?;
        parsed.version
    }

    /// Updates `hold` inside local `scoop-install.json` / `install.json` for immediate feedback.
    pub fn set_hold_flag(app_path: &Path, hold: bool) -> std::io::Result<bool> {
        if !app_path.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("应用目录不存在: {}", app_path.display()),
            ));
        }
        let mut updated = false;
        for fname in &["scoop-install.json", "install.json"] {
            let p = app_path.join(fname);
            if p.exists() {
                let content = fs::read_to_string(&p)?;
                let mut val: serde_json::Value = serde_json::from_str(strip_utf8_bom(&content))
                    .map_err(|e| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("解析 {} 失败: {e}", p.display()),
                        )
                    })?;
                if let Some(obj) = val.as_object_mut() {
                    if hold {
                        obj.insert("hold".to_string(), serde_json::Value::Bool(true));
                    } else {
                        obj.remove("hold");
                    }
                    let serialized = serde_json::to_string_pretty(&obj).map_err(|e| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("序列化 {} 失败: {e}", p.display()),
                        )
                    })?;
                    crate::scoop::config::write_atomic(&p, &serialized)?;
                    updated = true;
                }
            }
        }
        Ok(updated)
    }
}

/// Opens a local directory in the system file manager.
pub fn open_directory(path: &Path) -> std::io::Result<()> {
    bento::shell::open_directory(path)
}

/// Opens a local file (e.g. `manifest.json`) in the default editor/viewer.
pub fn open_local_file(path: &Path) -> std::io::Result<()> {
    bento::shell::open_local_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("{prefix}_{unique}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn probe_current_dir_normal_missing_and_file() {
        let root = make_temp_dir("sundae_probe");

        let current_dir = root.join("normal");
        fs::create_dir_all(&current_dir).expect("create normal dir");
        assert_eq!(
            probe_current_dir(&current_dir),
            CurrentDirProbe::AccessibleDir
        );
        assert!(CurrentDirProbe::AccessibleDir.is_present());

        let missing = root.join("missing");
        assert_eq!(probe_current_dir(&missing), CurrentDirProbe::Missing);
        assert!(!CurrentDirProbe::Missing.is_present());

        let regular_file = root.join("file");
        fs::write(&regular_file, "x").expect("write regular file");
        assert_eq!(
            probe_current_dir(&regular_file),
            CurrentDirProbe::NotADirectory
        );
        assert!(!CurrentDirProbe::NotADirectory.is_present());

        assert!(CurrentDirProbe::InaccessibleLink.is_present());
        assert!(!CurrentDirProbe::BrokenTarget.is_present());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspect_app_handles_normal_missing_current_and_missing_manifest() {
        let root = make_temp_dir("sundae_inspect");

        // 1. Normal directory with valid manifest
        let normal_app = root.join("normal-app");
        let normal_current = normal_app.join("current");
        fs::create_dir_all(&normal_current).expect("create normal current");
        fs::write(
            normal_current.join("manifest.json"),
            r#"{"version":"1.2.3"}"#,
        )
        .expect("write manifest");
        let app = InstalledManager::inspect_app("normal-app".to_string(), normal_app.clone());
        assert_eq!(app.status, AppInstallStatus::Installed);
        assert_eq!(app.version, "1.2.3");
        assert_eq!(app.path, normal_current);

        // 2. Missing current dir (with version subfolder manifest)
        let missing_current_app = root.join("missing-current");
        let ver_dir = missing_current_app.join("2.0.0");
        fs::create_dir_all(&ver_dir).expect("create ver dir");
        fs::write(ver_dir.join("manifest.json"), r#"{"version":"2.0.0"}"#)
            .expect("write ver manifest");
        let app = InstalledManager::inspect_app(
            "missing-current".to_string(),
            missing_current_app.clone(),
        );
        assert_eq!(app.status, AppInstallStatus::Failed);
        assert_eq!(app.version, "2.0.0 (安装未完成)");
        assert_eq!(app.path, missing_current_app);

        // 3. Accessible current dir but has_valid_manifest == false
        let no_manifest_app = root.join("no-manifest");
        let no_manifest_current = no_manifest_app.join("current");
        fs::create_dir_all(&no_manifest_current).expect("create current without manifest");
        let app = InstalledManager::inspect_app("no-manifest".to_string(), no_manifest_app);
        assert_eq!(app.status, AppInstallStatus::Failed);
        assert_eq!(app.version, "安装未完成");
        assert_eq!(app.path, no_manifest_current);

        let _ = fs::remove_dir_all(&root);
    }
}

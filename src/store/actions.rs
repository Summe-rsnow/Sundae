//! Store actions: non-blocking startup, Rayon Scoop scanning, hold updates,
//! configuration persistence, clipboard writes, UI state setters, and update checks.

use bento::shell::{CloseBehavior, ThemeMode};
use bento::updater::trigger_update_check;
use nsh_core::prelude::*;

use crate::scoop::config::{ScoopConfig, SundaePrefs};
use crate::scoop::env::ScoopEnv;
use crate::scoop::installed::{InstalledApp, InstalledManager};
use crate::scoop::manifest::PackageManifest;
use crate::scoop::process::ScoopOp;
use crate::scoop::scanner::{BucketScanner, SearchIndex};
use crate::scoop::updates::{AppUpdate, UpdatesManager};

use super::getters::notices;
use super::state::{
    AboutOpenState, ActiveRoute, BucketFilter, CloseBehaviorState, DetailTargetState,
    DiscoverQuery, InstalledFilterMode, InstalledFilterModeState, InstalledQuery, LogListState,
    LogSeqState, PendingSearchFocus, RemoveBucketTargetState, Route, TerminalOpenState,
    ThemeModeState, UninstallTargetState, about_open_sig, apply_loaded_state, begin_scan_pending,
    bucket_filter_sig, close_behavior_sig, commit_scan, configured_proxy_for_updater,
    detail_target_sig, discover_query_sig, finish_scan_with_error, installed_filter_mode_sig,
    installed_query_sig, is_scan_seq_current, log_seq_sig, logs_sig, pending_search_focus_sig,
    persist_prefs, remove_bucket_target_sig, route_history_sig, route_sig, set_env_missing,
    set_scoop_config, terminal_open_sig, theme_mode_sig, uninstall_target_sig, update_status_sig,
};
use super::tasks::enqueue_op;

enum ScanOutcome {
    Missing(ScoopEnv),
    Ready {
        env: ScoopEnv,
        index: SearchIndex,
        installed: Vec<InstalledApp>,
        updates: Vec<AppUpdate>,
    },
}

fn scan_env_blocking(env: ScoopEnv) -> ScanOutcome {
    if !env.is_installed() {
        return ScanOutcome::Missing(env);
    }
    let index = BucketScanner::scan_buckets(&env);
    let installed = InstalledManager::scan_installed(&env);
    let updates = UpdatesManager::check_updates(&installed, &index);
    ScanOutcome::Ready {
        env,
        index,
        installed,
        updates,
    }
}

fn spawn_scan_for_env(env: Option<ScoopEnv>, next_seq: u64) {
    spawn(async move {
        let scanned = blocking(move || {
            let detected = env.unwrap_or_else(ScoopEnv::detect);
            scan_env_blocking(detected)
        })
        .await;

        if !is_scan_seq_current(next_seq) {
            return;
        }

        match scanned {
            Ok(ScanOutcome::Missing(env)) => set_env_missing(env),
            Ok(ScanOutcome::Ready {
                env,
                index,
                installed,
                updates,
            }) => commit_scan(env, index, installed, updates),
            Err(err) => finish_scan_with_error(err),
        }
    });
}

/// Initializes store state on app startup without blocking the UI thread.
pub fn load() {
    bento::shell::init_autostart("com.xcmm.sundae", Some("Sundae"));
    super::keymap::load_persisted_keymap();
    let scan_seq = begin_scan_pending();

    spawn(async move {
        let loaded = blocking(|| {
            let env = ScoopEnv::detect();
            let is_missing = !env.is_installed();
            let cfg = ScoopConfig::load();
            let prefs = SundaePrefs::load();
            (env, is_missing, cfg, prefs)
        })
        .await;

        match loaded {
            Ok((env, is_missing, cfg, prefs)) => {
                let theme_mode = ThemeMode::from_key(&prefs.theme_mode);
                let close_behavior = CloseBehavior::from_key(&prefs.close_behavior);
                apply_loaded_state(env.clone(), is_missing, cfg, theme_mode, close_behavior);
                theme_mode.apply();
                if !is_missing && is_scan_seq_current(scan_seq) {
                    spawn_scan_for_env(Some(env), scan_seq);
                }
            }
            Err(err) => {
                finish_scan_with_error(err);
            }
        }
    });
}

/// Detects Scoop environment and scans buckets, installed apps, and updates off the UI thread.
pub fn refresh_all() {
    let next_seq = begin_scan_pending();
    spawn_scan_for_env(None, next_seq);
}

pub(super) fn resolve_hold_flag_outcome(
    app_name: &str,
    next_hold: bool,
    task_result: Result<std::io::Result<bool>, String>,
) -> Result<ScoopOp, String> {
    match task_result {
        Ok(Ok(_)) => Ok(if next_hold {
            ScoopOp::Hold(app_name.to_owned())
        } else {
            ScoopOp::Unhold(app_name.to_owned())
        }),
        Ok(Err(err)) => Err(format!("更新本地锁定状态失败：{err}")),
        Err(err) => Err(format!("更新本地锁定状态任务异常：{err}")),
    }
}

/// Updates local hold flag off the UI thread, surfacing errors before enqueuing `scoop hold/unhold`.
pub fn toggle_hold(app: &InstalledApp) {
    let next_hold = !app.is_held();
    let app_path = app.path.clone();
    let app_name = app.name.clone();

    spawn(async move {
        let result = blocking(move || InstalledManager::set_hold_flag(&app_path, next_hold))
            .await
            .map_err(|e| e.to_string());

        match resolve_hold_flag_outcome(&app_name, next_hold, result) {
            Ok(op) => {
                enqueue_op(op);
                refresh_all();
            }
            Err(err) => {
                notices().notify_bad(err);
            }
        }
    });
}

/// Persists Scoop configuration off the UI thread and updates store state on success.
pub fn save_scoop_config(cfg: ScoopConfig) {
    spawn(async move {
        let cfg_to_save = cfg.clone();
        let saved = blocking(move || cfg_to_save.save()).await;
        match saved {
            Ok(Ok(())) => {
                set_scoop_config(cfg);
                notices().notify_ok("Scoop 配置已保存并生效");
            }
            Ok(Err(err)) => {
                notices().notify_bad(format!("保存配置失败：{err}"));
            }
            Err(err) => {
                notices().notify_bad(format!("保存配置任务异常：{err}"));
            }
        }
    });
}

/// Checks GitHub Releases for a newer version of Sundae via Bento's shared controller.
pub fn check_for_updates() {
    let proxy = configured_proxy_for_updater();
    let _ = trigger_update_check(update_status_sig(), crate::APP_META, proxy);
}

/// Copies `value` to the system clipboard and awaits [`ClipboardWrite`] confirmation.
pub fn copy_to_clipboard(value: impl Into<String>, ok_message: impl Into<String>) {
    let answer = set_clipboard_text(value.into());
    let ok_msg = ok_message.into();
    spawn(async move {
        match answer.await {
            ClipboardWrite::Written | ClipboardWrite::Requested => {
                notices().notify_ok(ok_msg);
            }
            ClipboardWrite::Failed => {
                notices().notify_bad("写入系统剪贴板失败");
            }
        }
    });
}

// --- Navigation, Filter, Terminal & Dialog State Mutators ---

pub fn set_route(route: Route) {
    let current = route_sig().get_untracked().0;
    if current == route {
        return;
    }
    if current == Route::Config {
        super::keymap::set_keymap_recording(false);
    }
    route_history_sig().update(|hist| {
        if hist.0.len() >= 32 {
            hist.0.remove(0);
        }
        hist.0.push(current);
    });
    route_sig().set(ActiveRoute(route));
}

/// Handles `navigation.back` (`Alt+Left`): clears active filter/query on the current
/// list view first, otherwise pops back to the previous route.
pub fn navigate_back() {
    let current = route_sig().get_untracked().0;
    match current {
        Route::Discover => {
            if bucket_filter_sig().get_untracked().0.is_some() {
                set_bucket_filter(None);
                return;
            }
            if !discover_query_sig().get_untracked().0.is_empty() {
                set_search_query("");
                return;
            }
        }
        Route::Installed => {
            if !installed_query_sig().get_untracked().0.is_empty() {
                set_installed_filter("");
                return;
            }
            if installed_filter_mode_sig().get_untracked().0 != InstalledFilterMode::All {
                set_installed_filter_mode(InstalledFilterMode::All);
                return;
            }
        }
        Route::Config => {
            super::keymap::set_keymap_recording(false);
        }
        Route::Buckets => {}
    }
    let mut prev = None;
    route_history_sig().update(|hist| {
        prev = hist.0.pop();
    });
    let target = prev.unwrap_or(Route::Discover);
    if target != current {
        route_sig().set(ActiveRoute(target));
    }
}

pub fn request_pending_search_focus(pending: bool) {
    pending_search_focus_sig().set(PendingSearchFocus(pending));
}

pub fn set_search_query(query: impl Into<String>) {
    discover_query_sig().set(DiscoverQuery(query.into()));
}

pub fn set_bucket_filter(bucket: Option<String>) {
    bucket_filter_sig().set(BucketFilter(bucket));
}

pub fn set_installed_filter(query: impl Into<String>) {
    installed_query_sig().set(InstalledQuery(query.into()));
}

pub fn set_installed_filter_mode(mode: InstalledFilterMode) {
    installed_filter_mode_sig().set(InstalledFilterModeState(mode));
}

pub fn set_terminal_open(open: bool) {
    terminal_open_sig().set(TerminalOpenState(open));
}

pub fn toggle_terminal() {
    let current = terminal_open_sig().get_untracked().0;
    terminal_open_sig().set(TerminalOpenState(!current));
}

pub fn clear_logs() {
    batch(|| {
        logs_sig().set(LogListState(Vec::new()));
        log_seq_sig().set(LogSeqState(0));
    });
}

pub fn set_theme_mode(mode: ThemeMode) {
    theme_mode_sig().set(ThemeModeState(mode));
    mode.apply();
    persist_prefs();
}

pub fn set_close_behavior(behavior: CloseBehavior) {
    close_behavior_sig().set(CloseBehaviorState(behavior));
    persist_prefs();
}

pub fn set_about_open(open: bool) {
    about_open_sig().set(AboutOpenState(open));
}

pub fn open_package_detail(pkg: PackageManifest) {
    detail_target_sig().set(DetailTargetState(Some(pkg)));
}

pub fn close_package_detail() {
    detail_target_sig().set(DetailTargetState(None));
}

pub fn request_uninstall(name: impl Into<String>) {
    uninstall_target_sig().set(UninstallTargetState(Some(name.into())));
}

pub fn close_uninstall_confirm() {
    uninstall_target_sig().set(UninstallTargetState(None));
}

pub fn request_remove_bucket(name: impl Into<String>) {
    remove_bucket_target_sig().set(RemoveBucketTargetState(Some(name.into())));
}

pub fn close_remove_bucket_confirm() {
    remove_bucket_target_sig().set(RemoveBucketTargetState(None));
}

/// Closes whichever modal dialog is currently open (for Escape shortcut).
pub fn dismiss_top_dialog() -> bool {
    if remove_bucket_target_sig().get_untracked().0.is_some() {
        close_remove_bucket_confirm();
        return true;
    }
    if uninstall_target_sig().get_untracked().0.is_some() {
        close_uninstall_confirm();
        return true;
    }
    if detail_target_sig().get_untracked().0.is_some() {
        close_package_detail();
        return true;
    }
    if about_open_sig().get_untracked().0 {
        set_about_open(false);
        return true;
    }
    false
}

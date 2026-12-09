//! End-to-end headless UI tests for Sundae using `nsh_testing::Headless`.

use std::path::PathBuf;
use std::time::Duration;

use bento::shell::{
    clear_silent_launch_for_test, has_silent_launch_arg, set_silent_launch_for_test, CloseBehavior,
    AUTOSTART_SILENT_ARG, DEFAULT_WINDOW_PLACEMENT_KEY,
};
use nsh_app_sundae::scoop::config::ScoopConfig;
use nsh_app_sundae::scoop::installed::{AppInstallStatus, InstalledApp};
use nsh_app_sundae::scoop::manifest::PackageManifest;
use nsh_app_sundae::scoop::scanner::SearchIndex;
use nsh_app_sundae::{shell, store};
use nsh_base::theme;
use nsh_core::desktop::{
    DesktopCommand, MenuItem as DesktopMenuItem, Tray as DesktopTray, WindowMode, WindowPlacement,
    WindowRequest,
};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::*;
use nsh_core::{Command, EventKind, EventPayload, PayloadValue, ROOT_ID};
use nsh_engine::{EngineConfig, Environment, Points, Root, Size};
use nsh_testing::{Headless, MemoryStorage};

fn sample_index() -> SearchIndex {
    SearchIndex::new(vec![
        PackageManifest {
            name: "git".to_owned(),
            bucket: "main".to_owned(),
            version: "2.46.0".to_owned(),
            description: "Distributed version control system".to_owned(),
            homepage: "https://git-scm.com".to_owned(),
            license: "GPL-2.0-only".to_owned(),
            license_url: None,
            bins: vec!["git.exe".to_owned()],
            depends: vec![],
            notes: vec!["Add git to PATH if needed.".to_owned()],
        },
        PackageManifest {
            name: "ripgrep".to_owned(),
            bucket: "main".to_owned(),
            version: "14.1.1".to_owned(),
            description: "Fast line-oriented regex search tool".to_owned(),
            homepage: "https://github.com/BurntSushi/ripgrep".to_owned(),
            license: "MIT".to_owned(),
            license_url: None,
            bins: vec!["rg.exe".to_owned()],
            depends: vec![],
            notes: vec![],
        },
        PackageManifest {
            name: "vscode".to_owned(),
            bucket: "extras".to_owned(),
            version: "1.95.0".to_owned(),
            description: "Visual Studio Code editor".to_owned(),
            homepage: "https://code.visualstudio.com".to_owned(),
            license: "Freeware".to_owned(),
            license_url: None,
            bins: vec!["code.cmd".to_owned()],
            depends: vec![],
            notes: vec![],
        },
    ])
}

fn sample_installed() -> Vec<InstalledApp> {
    vec![
        InstalledApp {
            name: "git".to_owned(),
            version: "2.44.0".to_owned(),
            bucket: Some("main".to_owned()),
            status: AppInstallStatus::Installed,
            path: PathBuf::from(r"C:\scoop\apps\git\current"),
            manifest_path: PathBuf::from(r"C:\scoop\apps\git\current\manifest.json"),
        },
        InstalledApp {
            name: "neovim".to_owned(),
            version: "0.10.0".to_owned(),
            bucket: Some("main".to_owned()),
            status: AppInstallStatus::Held,
            path: PathBuf::from(r"C:\scoop\apps\neovim\current"),
            manifest_path: PathBuf::from(r"C:\scoop\apps\neovim\current\manifest.json"),
        },
    ]
}

#[component]
fn SeededApp() -> impl IntoElement {
    store::seed_for_test(sample_index(), sample_installed(), ScoopConfig::default());
    bento::shell::desktop_window("Sundae", 880.0, 600.0, 48.0, || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(shell::screen())
    })
}

fn desktop_env() -> Environment {
    let mut env = Environment::default();
    env.os = Os::Windows;
    env.idiom = Idiom::Desktop;
    env
}

fn start_seeded() -> Headless {
    Headless::start(EngineConfig {
        viewport: Size::new(Points(1120.0), Points(720.0)),
        environment: desktop_env(),
        ..EngineConfig::new(Root::of::<SeededApp>())
    })
    .expect("start seeded Sundae headless")
}

#[test]
fn real_app_root_mounts_and_opens_about_and_config() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1080.0), Points(720.0)),
        environment: desktop_env(),
        ..EngineConfig::new(Root::of::<nsh_app_sundae::App>())
    })
    .map_err(|e| e.to_string())?;

    app.wait_for("Sundae")?;
    assert!(app.screen().shows(concat!("v", env!("CARGO_PKG_VERSION"))));
    let win_state = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state".to_owned())?;
    assert!(win_state.visible, "normal startup should show main window");

    // Verify title bar right controls: Autostart, Refresh, and Terminal sit left of the theme switcher.
    let layout = app.screen().layout_nodes();
    let autostart_id = app.screen().id("role:switch[开机自启]")?;
    let refresh_id = app.screen().id("role:button[刷新索引]")?;
    let terminal_id = app.screen().id("role:button[切换终端抽屉]")?;
    let theme_id = app.screen().id("role:button[跟随系统]")?;
    let x_of = |id| {
        layout
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.bounds.origin.x.0)
            .ok_or_else(|| format!("missing layout bounds for {id:?}"))
    };
    let autostart_x = x_of(autostart_id)?;
    let refresh_x = x_of(refresh_id)?;
    let terminal_x = x_of(terminal_id)?;
    let theme_x = x_of(theme_id)?;
    assert!(
        autostart_x < refresh_x && refresh_x < terminal_x && terminal_x < theme_x,
        "expected autostart ({autostart_x}) < refresh ({refresh_x}) < terminal ({terminal_x}) < theme ({theme_x})"
    );

    app.press("label:关于 Sundae")?;
    app.wait_for("版本更新")?;
    app.wait_for("Summe-rsnow/Sundae")?;
    assert!(app.screen().shows(concat!("v", env!("CARGO_PKG_VERSION"))));
    app.press("关闭")?;
    app.wait_for_gone("版本更新", Duration::from_secs(2))?;

    app.press("label:选项配置")?;
    app.wait_for("Scoop 选项配置")?;
    app.wait_for("保存配置")?;
    Ok(())
}

#[test]
fn navigation_switches_between_all_five_views() -> Result<(), String> {
    let mut app = start_seeded();

    // Starts on Discover
    app.wait_for("探索软件")?;
    app.wait_for("ripgrep")?;

    // Switch to Installed
    app.press("label:已安装")?;
    app.wait_for("已安装应用")?;
    app.wait_for("neovim")?;
    app.wait_for("已锁定版本")?;

    // Switch to Updates (git 2.44.0 -> 2.46.0)
    app.press("label:更新中心")?;
    app.wait_for("更新中心")?;
    app.wait_for("当前 v2.44.0")?;
    app.wait_for("最新 v2.46.0")?;

    // Switch to Buckets
    app.press("label:仓库源")?;
    app.wait_for("Bucket 仓库源")?;
    app.wait_for("已添加的仓库源")?;
    app.wait_for("官方与热门推荐源")?;

    // Switch to Config
    app.press("label:选项配置")?;
    app.wait_for("Scoop 选项配置")?;
    app.wait_for("Aria2 多线程下载加速")?;
    app.wait_for("Sundae 窗口与托盘行为")?;

    // Toggle unified title-bar 开机自启 switch in test mode (no live OS registry mutation)
    app.press("role:switch[开机自启]")?;
    app.wait_for("已开启开机自启")?;
    app.press("role:switch[开机自启]")?;
    app.wait_for("已关闭开机自启")?;

    Ok(())
}

#[test]
fn discover_search_and_bucket_filtering_work() -> Result<(), String> {
    let mut app = start_seeded();
    app.wait_for("探索软件")?;
    app.wait_for("3 项结果")?;

    // Filter by query "ripgrep"
    app.type_text("label:搜索软件", "ripgrep")?;
    app.wait_for("1 项结果")?;
    app.wait_for("ripgrep")?;

    // Clear search
    app.press("label:清空搜索")?;
    app.wait_for("3 项结果")?;

    // Filter by bucket "extras"
    app.press("id:bucket-filters >> extras")?;
    app.wait_for("1 项结果")?;
    app.wait_for("vscode")?;

    // Back to all buckets
    app.press("id:bucket-filters >> 全部源")?;
    app.wait_for("3 项结果")?;
    Ok(())
}

#[component]
fn LargeListApp() -> impl IntoElement {
    let packages = (0..120)
        .map(|i| PackageManifest {
            name: format!("pkg-{i:03}"),
            bucket: "main".to_owned(),
            version: format!("1.0.{i}"),
            description: format!("Package number {i}"),
            homepage: String::new(),
            license: "MIT".to_owned(),
            license_url: None,
            bins: vec![],
            depends: vec![],
            notes: vec![],
        })
        .collect();
    store::seed_for_test(SearchIndex::new(packages), vec![], ScoopConfig::default());
    bento::shell::desktop_window("Sundae", 880.0, 600.0, 48.0, || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(shell::screen())
    })
}

#[test]
fn discover_virtual_list_recycles_cells_on_scroll() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1120.0), Points(640.0)),
        ..EngineConfig::new(Root::of::<LargeListApp>())
    })
    .map_err(|e| e.to_string())?;

    app.wait_for("120 项结果")?;
    app.wait_for("pkg-000")?;
    app.scroll("id:discover-list", Points(4500.0))?;
    app.wait_for("pkg-060")?;
    Ok(())
}

#[test]
fn package_detail_and_uninstall_confirm_dialogs_and_terminal_drawer() -> Result<(), String> {
    let mut app = start_seeded();
    app.wait_for("探索软件")?;

    // Open Package Detail Dialog for git
    app.press("label:查看 git 详情")?;
    app.wait_for("scoop install main/git")?;
    app.wait_for("安装说明 (Notes)")?;
    app.press("复制命令")?;
    assert_eq!(app.screen().clipboard(), Some("scoop install main/git"));
    app.press("关闭")?;
    app.wait_for_gone("scoop install main/git", Duration::from_secs(2))?;

    // Switch to Installed and open Confirm Uninstall dialog
    app.press("label:已安装")?;
    app.wait_for("已安装应用")?;
    app.press("label:卸载应用 >> nth=0")?;
    app.wait_for("确认卸载 git")?;
    app.wait_for("同时清除持久化数据（追加 --purge 参数，不可恢复）")?;
    app.press("取消")?;
    app.wait_for_gone("确认卸载 git", Duration::from_secs(2))?;

    // Toggle Terminal Drawer via top-bar button
    app.press("label:切换终端抽屉")?;
    app.wait_for("任务执行终端")?;
    app.press("收起")?;
    app.wait_for_gone("任务执行终端", Duration::from_secs(2))?;

    Ok(())
}

#[component]
fn SilentSeededApp() -> impl IntoElement {
    set_silent_launch_for_test(true);
    store::seed_for_test(sample_index(), sample_installed(), ScoopConfig::default());
    store::set_close_behavior_for_test(CloseBehavior::Tray);
    bento::shell::desktop_window("Sundae", 880.0, 600.0, 48.0, || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(shell::screen())
    })
}

#[component]
fn NormalAfterClearedSilentApp() -> impl IntoElement {
    set_silent_launch_for_test(true);
    clear_silent_launch_for_test();
    store::seed_for_test(sample_index(), sample_installed(), ScoopConfig::default());
    bento::shell::desktop_window("Sundae", 880.0, 600.0, 48.0, || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(shell::screen())
    })
}

fn latest_tray(app: &Headless) -> Option<DesktopTray> {
    app.screen().commands().iter().rev().find_map(|(_, cmd)| match cmd {
        Command::Desktop(cmd) => match cmd.as_ref() {
            DesktopCommand::SetTray(Some(tray)) => Some(tray.clone()),
            _ => None,
        },
        _ => None,
    })
}

fn tray_menu_labels(items: &[DesktopMenuItem], out: &mut Vec<String>) {
    for item in items {
        match item {
            DesktopMenuItem::Action(action) => out.push(action.label.clone()),
            DesktopMenuItem::Submenu { label, items, .. } => {
                out.push(label.clone());
                tray_menu_labels(items, out);
            }
            DesktopMenuItem::Separator => {}
        }
    }
}

fn find_tray_menu_id(items: &[DesktopMenuItem], target: &str) -> Option<u32> {
    for item in items {
        match item {
            DesktopMenuItem::Action(action) if action.label == target => return Some(action.id),
            DesktopMenuItem::Submenu { items, .. } => {
                if let Some(id) = find_tray_menu_id(items, target) {
                    return Some(id);
                }
            }
            _ => {}
        }
    }
    None
}

fn dispatch_tray_menu(app: &Headless, id: u32) {
    app.engine().control().dispatch_event(
        ROOT_ID,
        EventKind::Menu,
        EventPayload::Map(vec![("id", PayloadValue::Number(id as f64))]),
    );
}

#[test]
fn silent_autostart_starts_hidden_in_tray_and_restores_on_tray_and_reopen() -> Result<(), String> {
    assert_eq!(AUTOSTART_SILENT_ARG, "--silent");
    assert!(has_silent_launch_arg(["Sundae.exe", AUTOSTART_SILENT_ARG]));
    assert!(has_silent_launch_arg(["Sundae.exe", "--minimized"]));
    assert!(has_silent_launch_arg(["Sundae.exe", "--tray"]));
    assert!(!has_silent_launch_arg(["Sundae.exe"]));

    let saved = WindowPlacement::new(
        WindowMode::Normal,
        Bounds::new(point(px(140.0), px(90.0)), size(px(1080.0), px(720.0))),
    );
    let saved_json = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    let storage = MemoryStorage::new([(DEFAULT_WINDOW_PLACEMENT_KEY.to_owned(), saved_json.clone())]);

    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1120.0), Points(720.0)),
        environment: desktop_env(),
        storage: Some(storage.clone()),
        ..EngineConfig::new(Root::of::<SilentSeededApp>())
    })
    .map_err(|e| e.to_string())?;

    app.idle(Duration::from_millis(200))?;

    let initial_state = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state".to_owned())?;
    assert!(
        !initial_state.visible,
        "silent autostart must start hidden without popping up a window"
    );
    assert!(
        !initial_state.focused,
        "silent autostart must not steal focus"
    );
    assert!(
        !app.screen().shows("Sundae"),
        "hidden window should not expose visible UI on startup"
    );
    assert_eq!(
        initial_state.placement, saved,
        "saved window placement should still apply cleanly while hidden"
    );
    assert_eq!(
        storage
            .entries()
            .get(DEFAULT_WINDOW_PLACEMENT_KEY)
            .map(String::as_str),
        Some(saved_json.as_str()),
        "starting hidden must not clobber saved window placement"
    );

    let cmds = app.screen().commands();
    assert!(
        cmds.iter().any(|(_, cmd)| matches!(
            cmd,
            Command::Desktop(cmd) if matches!(cmd.as_ref(), DesktopCommand::Request(WindowRequest::Hide))
        )),
        "expected WindowRequest::Hide on silent launch"
    );
    assert!(
        cmds.iter().any(|(_, cmd)| matches!(
            cmd,
            Command::Desktop(cmd) if matches!(cmd.as_ref(), DesktopCommand::Request(WindowRequest::SetPlacement(p)) if *p == saved)
        )),
        "expected SetPlacement on startup alongside Hide"
    );

    let tray = latest_tray(&app).ok_or_else(|| "missing SetTray command on silent launch".to_owned())?;
    assert!(tray.tooltip.contains("Sundae"));
    assert_ne!(tray.click, 0);
    let mut labels = Vec::new();
    tray_menu_labels(&tray.menu, &mut labels);
    for expected in [
        "显示主窗口",
        "检查软件更新",
        "关于与检查更新…",
        "开机自启",
        "点击关闭按钮时",
        "退出 Sundae",
    ] {
        assert!(
            labels.iter().any(|l| l == expected),
            "missing tray menu item `{expected}` in {labels:?}"
        );
    }

    // Clicking the tray icon restores, shows, and focuses the window.
    dispatch_tray_menu(&app, tray.click);
    app.wait_for("Sundae")?;
    let restored = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state after tray click".to_owned())?;
    assert!(restored.visible && restored.focused);

    // Pressing close with CloseBehavior::Tray hides back to tray without quitting.
    app.press_window_close("main")?;
    assert!(!app.quit());
    let hidden_again = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state after close to tray".to_owned())?;
    assert!(!hidden_again.visible);
    assert!(!app.screen().shows("Sundae"));

    // singleInstance reopen restores, shows, and focuses the window.
    app.reopen()?;
    app.wait_for("Sundae")?;
    let reopened = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state after reopen".to_owned())?;
    assert!(reopened.visible && reopened.focused);

    // Close to tray again and open About via tray menu item.
    app.press_window_close("main")?;
    let about_id = find_tray_menu_id(&tray.menu, "关于与检查更新…")
        .ok_or_else(|| "missing about tray menu item id".to_owned())?;
    dispatch_tray_menu(&app, about_id);
    app.wait_for("版本更新")?;
    let about_state = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state after tray about".to_owned())?;
    assert!(about_state.visible && about_state.focused);

    Ok(())
}

#[test]
fn normal_launch_starts_visible_even_after_clearing_silent_test_override() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1120.0), Points(720.0)),
        environment: desktop_env(),
        ..EngineConfig::new(Root::of::<NormalAfterClearedSilentApp>())
    })
    .map_err(|e| e.to_string())?;

    app.wait_for("Sundae")?;
    let state = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state".to_owned())?;
    assert!(state.visible, "normal launch must start visible");
    assert!(
        !app.screen().commands().iter().any(|(_, cmd)| matches!(
            cmd,
            Command::Desktop(cmd) if matches!(cmd.as_ref(), DesktopCommand::Request(WindowRequest::Hide))
        )),
        "normal launch must not emit WindowRequest::Hide"
    );
    Ok(())
}

#[component]
fn SilentRealApp() -> impl IntoElement {
    set_silent_launch_for_test(true);
    nsh_app_sundae::app()
}

#[test]
fn silent_real_app_starts_hidden_in_tray_and_restores_on_reopen() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1080.0), Points(720.0)),
        environment: desktop_env(),
        ..EngineConfig::new(Root::of::<SilentRealApp>())
    })
    .map_err(|e| e.to_string())?;

    app.idle(Duration::from_millis(200))?;

    let state = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state".to_owned())?;
    assert!(!state.visible, "real App silent launch must start hidden");
    assert!(!app.screen().shows("Sundae"));
    assert!(latest_tray(&app).is_some(), "tray must still register while hidden");

    app.reopen()?;
    app.wait_for("Sundae")?;
    let reopened = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state after reopen".to_owned())?;
    assert!(reopened.visible && reopened.focused);
    Ok(())
}

#[test]
fn bucket_form_rejects_injection_and_config_updates_close_behavior() -> Result<(), String> {
    let mut app = start_seeded();
    app.wait_for("探索软件")?;

    // Navigate to Buckets and test validation guards before enqueueing.
    app.press("label:仓库源")?;
    app.wait_for("添加自定义第三方仓库源")?;

    // Valid name + insecure http:// URL -> rejected cleanly.
    app.type_text("label:自定义仓库源名称", "dorado")?;
    app.type_text("label:自定义仓库 Git 地址", "http://evil.example/dorado")?;
    app.press("添加源")?;
    app.wait_for("仓库地址无效：出于安全考虑，不支持明文 http:// 仓库地址，请使用 https:// 或 git://")?;
    assert!(!app.screen().shows("任务执行终端"));

    // Append injection chars to bucket name -> rejected before enqueueing.
    app.type_text("label:自定义仓库源名称", ";calc")?;
    app.press("添加源")?;
    app.wait_for("仓库源名称无效：名称仅允许包含字母、数字、点 (.)、下划线 (_) 和连字符 (-)")?;
    assert!(!app.screen().shows("任务执行终端"));

    // Navigate to Installed & Updates and verify keyboard-focusable row detail triggers work.
    app.press("label:已安装")?;
    app.wait_for("已安装应用")?;
    app.press("label:查看已安装应用 git 详情")?;
    app.wait_for("scoop install main/git")?;
    app.press("关闭")?;
    app.wait_for_gone("scoop install main/git", Duration::from_secs(2))?;

    app.press("label:更新中心")?;
    app.wait_for("更新中心")?;
    app.press("label:查看 git 更新详情（2.44.0 到 2.46.0）")?;
    app.wait_for("scoop install main/git")?;
    app.press("关闭")?;
    app.wait_for_gone("scoop install main/git", Duration::from_secs(2))?;

    // Navigate to Config and test Bento close_behavior_radio_group (Tray hides window on close).
    app.press("label:选项配置")?;
    app.wait_for("Sundae 窗口与托盘行为")?;
    app.press("label:最小化到托盘")?;
    app.idle(Duration::from_millis(50))?;
    app.press_window_close("main")?;
    assert!(!app.quit());
    let hidden = app
        .window_state("main")?
        .ok_or_else(|| "missing main window state after close to tray".to_owned())?;
    assert!(!hidden.visible, "CloseBehavior::Tray should hide window on close");

    Ok(())
}

#[test]
fn reduced_motion_mode_renders_all_views_cleanly() -> Result<(), String> {
    let mut env = desktop_env();
    env.reduce_motion = true;
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1120.0), Points(720.0)),
        environment: env,
        ..EngineConfig::new(Root::of::<SeededApp>())
    })
    .map_err(|e| e.to_string())?;

    app.wait_for("探索软件")?;
    app.press("label:已安装")?;
    app.wait_for("已安装应用")?;
    app.press("label:更新中心")?;
    app.wait_for("更新中心")?;
    app.press("label:切换终端抽屉")?;
    app.wait_for("任务执行终端")?;
    Ok(())
}

use bento::keymap::{
    KeymapRebindError, PersistedKeymap, ShortcutValidationError, actions as keymap_actions,
    validate_desktop_shortcut,
};
use nsh_core::platform::Os;

use crate::scoop::process::LogLine;

use super::keymap::{ACTION_TOGGLE_TERMINAL, build_sundae_keymap_registry};
use super::state::TaskbarProgress;
use super::tasks::{LOG_TRIM_TARGET, MAX_LOG_LINES, append_logs_buffer, compute_taskbar_progress};

#[test]
fn taskbar_progress_covers_idle_indeterminate_normal_and_error_states() {
    assert_eq!(
        compute_taskbar_progress(false, 0, 0, 0, false, false),
        TaskbarProgress::None
    );
    assert_eq!(
        compute_taskbar_progress(false, 0, 0, 0, true, false),
        TaskbarProgress::Indeterminate
    );
    assert_eq!(
        compute_taskbar_progress(true, 1, 1, 0, false, false),
        TaskbarProgress::Indeterminate
    );
    assert_eq!(
        compute_taskbar_progress(true, 2, 4, 2, false, false),
        TaskbarProgress::Normal(0.5)
    );
    assert_eq!(
        compute_taskbar_progress(false, 0, 0, 0, false, true),
        TaskbarProgress::Error
    );
    // Active task takes precedence over stale error flash.
    assert_eq!(
        compute_taskbar_progress(true, 1, 2, 1, false, true),
        TaskbarProgress::Normal(0.5)
    );
}

#[test]
fn append_logs_buffer_trims_above_cap_and_reports_trim_flag() {
    let mut buf = Vec::new();
    let initial: Vec<LogLine> = (1..=MAX_LOG_LINES as u64)
        .map(|id| LogLine {
            id,
            text: format!("line-{id}"),
            is_err: false,
        })
        .collect();
    let (added, trimmed) = append_logs_buffer(&mut buf, initial);
    assert_eq!(added, MAX_LOG_LINES as u64);
    assert!(!trimmed);
    assert_eq!(buf.len(), MAX_LOG_LINES);

    // Appending one more line crosses MAX_LOG_LINES and trims down to LOG_TRIM_TARGET.
    let (added2, trimmed2) = append_logs_buffer(
        &mut buf,
        vec![LogLine {
            id: MAX_LOG_LINES as u64 + 1,
            text: "overflow".to_owned(),
            is_err: false,
        }],
    );
    assert_eq!(added2, 1);
    assert!(trimmed2);
    assert_eq!(buf.len(), LOG_TRIM_TARGET);
    assert_eq!(buf.last().unwrap().text, "overflow");
    assert_eq!(
        buf.first().unwrap().id,
        (MAX_LOG_LINES - LOG_TRIM_TARGET + 2) as u64
    );
}

#[test]
fn sundae_keymap_registry_defaults_reject_f11_detect_conflicts_and_roundtrip_json() {
    let mut reg = build_sundae_keymap_registry();
    let os = Os::Windows;

    for id in [
        keymap_actions::APP_SETTINGS,
        keymap_actions::SEARCH_FOCUS,
        keymap_actions::APP_REFRESH,
        keymap_actions::NAVIGATION_BACK,
        keymap_actions::WINDOW_FULLSCREEN,
        ACTION_TOGGLE_TERMINAL,
    ] {
        let raw = reg
            .effective_shortcut(id)
            .expect("Sundae desktop action must have default shortcut");
        assert!(
            validate_desktop_shortcut(raw, os).is_ok(),
            "action `{id}` default `{raw}` must validate cleanly on Windows"
        );
    }
    assert_eq!(
        reg.effective_shortcut(keymap_actions::WINDOW_FULLSCREEN),
        Some("alt+enter")
    );
    assert_eq!(
        reg.effective_shortcut(ACTION_TOGGLE_TERMINAL),
        Some("mod+j")
    );

    // F11 is OS-reserved and must be rejected without panicking.
    assert!(matches!(
        reg.rebind(keymap_actions::WINDOW_FULLSCREEN, "F11", os),
        Err(KeymapRebindError::Validation(
            ShortcutValidationError::Reserved { .. }
        ))
    ));

    // Conflict between Global `terminal.toggle` and Page("main") `search.focus`.
    assert!(matches!(
        reg.rebind(keymap_actions::SEARCH_FOCUS, "ctrl+j", os),
        Err(KeymapRebindError::Conflict {
            ref existing_action_id,
            ..
        }) if existing_action_id == ACTION_TOGGLE_TERMINAL
    ));

    // Replace conflict displaces `terminal.toggle` and persists JSON cleanly.
    let displaced = reg
        .rebind_replacing_conflicts(keymap_actions::SEARCH_FOCUS, "ctrl+j", os)
        .unwrap();
    assert_eq!(displaced, vec![ACTION_TOGGLE_TERMINAL.to_owned()]);
    assert_eq!(reg.effective_shortcut(ACTION_TOGGLE_TERMINAL), None);
    assert_eq!(
        reg.effective_shortcut(keymap_actions::SEARCH_FOCUS),
        Some("ctrl+j")
    );

    let json = reg.to_persisted().to_json_string().unwrap();
    let parsed = PersistedKeymap::from_json_str(&json).unwrap();
    let mut restored = build_sundae_keymap_registry();
    restored.apply_persisted(&parsed, os);
    assert_eq!(restored.effective_shortcut(ACTION_TOGGLE_TERMINAL), None);
    assert_eq!(
        restored.effective_shortcut(keymap_actions::SEARCH_FOCUS),
        Some("ctrl+j")
    );

    restored.reset_all();
    assert_eq!(
        restored.effective_shortcut(ACTION_TOGGLE_TERMINAL),
        Some("mod+j")
    );
    assert_eq!(
        restored.effective_shortcut(keymap_actions::SEARCH_FOCUS),
        Some("mod+f")
    );
}

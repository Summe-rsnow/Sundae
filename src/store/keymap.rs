//! Desktop Keymap registry, persistence (`sundae.keymap.v1`), and recording state for Sundae.

use bento::keymap::{
    DesktopKeymap, KeymapAction, KeymapRebindError, KeymapRegistry, KeymapScope, KeymapStore,
    actions,
};
use nsh_core::prelude::*;

use super::getters::notices;

const KEYMAP_STORAGE_KEY: &str = "sundae.keymap.v1";

/// Sundae-specific desktop action ID for toggling the bottom terminal drawer.
pub const ACTION_TOGGLE_TERMINAL: &str = "terminal.toggle";

/// Builds Sundae's canonical desktop command registry (`NO F11`, `Alt+Enter` fullscreen).
pub fn build_sundae_keymap_registry() -> KeymapRegistry {
    let mut reg = KeymapRegistry::with_desktop_defaults();
    reg.register_action(KeymapAction::new(
        actions::APP_SETTINGS,
        KeymapScope::Global,
        "选项配置与快捷键",
        "Open Settings & Keymap",
        Some("mod+,"),
    ));
    reg.register_action(KeymapAction::new(
        actions::SEARCH_FOCUS,
        KeymapScope::Page("main".to_owned()),
        "聚焦搜索框",
        "Focus Search",
        Some("mod+f"),
    ));
    reg.register_action(KeymapAction::new(
        actions::APP_REFRESH,
        KeymapScope::Global,
        "刷新本地索引",
        "Refresh Scoop Index",
        Some("mod+r"),
    ));
    reg.register_action(KeymapAction::new(
        actions::NAVIGATION_BACK,
        KeymapScope::Global,
        "返回上一页 / 清除筛选",
        "Navigate Back / Clear Filter",
        Some("alt+left"),
    ));
    reg.register_action(KeymapAction::new(
        actions::WINDOW_FULLSCREEN,
        KeymapScope::Global,
        "切换全屏",
        "Toggle Fullscreen",
        Some("alt+enter"),
    ));
    reg.register_action(KeymapAction::new(
        ACTION_TOGGLE_TERMINAL,
        KeymapScope::Global,
        "切换任务终端抽屉",
        "Toggle Terminal Drawer",
        Some("mod+j"),
    ));
    reg
}

#[derive(Clone, Copy)]
struct DesktopKeymapSlot(KeymapStore);

impl Default for DesktopKeymapSlot {
    fn default() -> Self {
        Self(KeymapStore::new(
            KEYMAP_STORAGE_KEY,
            build_sundae_keymap_registry(),
        ))
    }
}

fn keymap_store() -> KeymapStore {
    global::<DesktopKeymapSlot>().with_untracked(|slot| slot.0)
}

/// Returns the surface-global [`DesktopKeymap`] controller for Sundae.
pub fn desktop_keymap() -> DesktopKeymap {
    keymap_store().keymap()
}

pub(super) fn load_persisted_keymap() {
    keymap_store().load();
}

/// Persists the current desktop keymap overrides to local storage.
pub fn persist_desktop_keymap() {
    let _ = keymap_store().persist();
}

/// Returns the active platform-formatted shortcut label for `action_id` (reactively tracked).
pub fn desktop_keymap_label(action_id: &str) -> Option<String> {
    keymap_store().display_label(action_id)
}

/// Validates and rebinds `action_id` to `new_shortcut`, persisting overrides on success.
pub fn rebind_desktop_shortcut(
    action_id: &str,
    new_shortcut: &str,
) -> Result<(), KeymapRebindError> {
    let _ = keymap_store().rebind(action_id, new_shortcut)?;
    Ok(())
}

/// Unbinds any conflicting overlapping-scope actions, binds `action_id`, and persists.
pub fn replace_desktop_shortcut_conflicts(
    action_id: &str,
    new_shortcut: &str,
) -> Result<Vec<String>, KeymapRebindError> {
    let (displaced, _) = keymap_store().rebind_replacing_conflicts(action_id, new_shortcut)?;
    Ok(displaced)
}

/// Explicitly unbinds `action_id` and persists.
pub fn unbind_desktop_shortcut(action_id: &str) -> Result<(), KeymapRebindError> {
    let _ = keymap_store().unbind(action_id)?;
    Ok(())
}

/// Restores `action_id` to its default shortcut and persists.
pub fn reset_desktop_shortcut(action_id: &str) -> Result<(), KeymapRebindError> {
    let _ = keymap_store().reset_action(action_id)?;
    Ok(())
}

/// Restores all desktop shortcuts to defaults and persists.
pub fn reset_all_desktop_shortcuts() {
    let _ = keymap_store().reset_all();
    notices().notify_info("已恢复全部应用内快捷键默认设置");
}

/// Marks whether a shortcut-recording input is active (suspends bound commands while recording).
pub fn set_keymap_recording(recording: bool) {
    keymap_store().set_recording(recording);
}

/// Reactively returns `true` when shortcut recording is active.
pub fn is_keymap_recording() -> bool {
    keymap_store().is_recording()
}

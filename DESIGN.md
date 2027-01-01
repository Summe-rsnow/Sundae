# Sundae Design Document

## 1. Product Purpose & Targets

**Sundae** is a native desktop GUI package manager for [Scoop](https://scoop.sh/), built on **Native Shell (NSH 0.12.0 · Bento v2.4.0 · Sundae v1.8.0)** (`bento::motion` / Motion 2.1, `bento::keymap`, semantic surface/control/border/text roles).

- **Primary target**: Windows desktop (`minSize: 880x600`, native hidden 48px title bar, system tray, keyboard-first desktop pointer controls).
- **Secondary compatibility**: macOS and Linux desktop builds compile cleanly (with Scoop-absent empty/guidance state when `~/scoop` is not present).
- **Visual family**: Shares the `Bento` / `Wonton` desktop family design language — calm, restrained, high-contrast Light & Dark semantic tokens (`theme.json`), 0.5rem base radius, crisp hairlines, and virtualized lists (`list()`) for zero-jank browsing of 5,000+ Scoop manifests.

---

## 2. Design System & Semantic Tokens

All colors in presentation code are consumed strictly via `nsh_base::theme()` (and `bento::ui` helpers). Zero raw `rgb(0x...)` or hex literals exist in `src/`.

| Role | Light (`theme.json`) | Dark (`theme.json`) | Usage |
|---|---|---|---|
| `background` / `foreground` | `#f8fafd` / `#1f1f1f` | `#0e1117` / `#e3e3e3` | Window root surface & primary copy |
| `sidebar` / `sidebar-foreground` | `#f0f4f9` / `#1f1f1f` | `#111620` / `#e3e3e3` | Left navigation rail & title bar chrome |
| `card` / `card-foreground` | `#ffffff` / `#1f1f1f` | `#151b26` / `#e3e3e3` | Package rows, bucket cards, config sections |
| `popover` / `popover-foreground` | `#ffffff` / `#1f1f1f` | `#1b2230` / `#e3e3e3` | Modal dialogs, toast, terminal surface |
| `primary` / `primary-foreground` | `#1a73e8` / `#ffffff` | `#8ab4f8` / `#062e6f` | Primary CTA (Install, Update All, Save), active filter chip |
| `secondary` / `secondary-foreground` | `#e8eef7` / `#1f1f1f` | `#232d3f` / `#e3e3e3` | Secondary actions, version badges |
| `muted` / `muted-foreground` | `#f0f4f9` / `#444746` | `#1b2230` / `#9aa8be` | Subtle containers, secondary metadata, paths |
| `accent` / `accent-foreground` | `#d3e3fd` / `#041e49` | `#25344d` / `#d3e3fd` | Active sidebar item, hover washes |
| `destructive` / `destructive-foreground` | `#b3261e` / `#ffffff` | `#f28b82` / `#0e1117` | Uninstall, Remove Bucket, Cancel Task, stderr logs |
| `success` | `#146c2e` | `#6dd58c` | Installed status, latest version delta, success toast |
| `warning` | `#b06000` | `#fdd663` | Held status, pending updates badge, running task |
| `border` / `input` / `ring` | `#dbe3ef` / `#c4cfe0` / `#1a73e8` | `#2c374b` / `#36445c` / `#8ab4f8` | Hairlines, input frames, keyboard focus-visible rings |
| `scrim` | `#041e4970` | `#000000cc` | Modal dialog backdrop |

### Typography & Spacing Scale
- **Hierarchy**: Page title (`text_lg` Semibold), section/card title (`text_sm` Semibold), body/controls (`text_sm` / `text_xs`), metadata & versions (`text_xs`, `tabular_nums`, monospace for CLI commands and terminal logs).
- **Spacing**: 4pt grid (`gap_1`=4pt, `gap_2`=8pt, `gap_3`=12pt, `gap_4`=16pt, `p_5`=20pt).
- **Radii**: `theme().radius` (`8px` / `0.5rem`) on controls, `radius + 4px` (`12px`) on cards & modals, `999px` only on intentional filter pills and status dots.

---

## 3. Window & Screen Architecture

```text
+-----------------------------------------------------------------------------+
| [logo-mark.svg] Sundae [v1.5.0]   <Installed · Updates · Buckets>   [R][T]|[S/L/D] [_][O][X] |  48px Hidden Title Bar
+-------------------+---------------------------------------------------------+
| Sidebar (212px)   | Active Workspace View (flex_1)                          |
|  - Discover       |   - Discover: Search + Bucket chips + list()            |
|  - Installed  [n] |   - Installed: Filter + list() (Hold/Open/Uninstall)    |
|  - Updates    [n] |   - Updates: Check/Update All + list()                  |
|  - Buckets    [n] |   - Buckets: Added + Recommended + Custom Git form      |
|  - Config         |   - Config: Proxy, Aria2, Repo/Branch, Advanced, App    |
|                   +---------------------------------------------------------+
| [Task Status]     | Collapsible Terminal Drawer (236px, list() logs)        |
+-------------------+---------------------------------------------------------+
  Overlays: Package Detail Dialog | Confirm Uninstall (--purge) | Confirm Remove Bucket
            Confirm Close Dialog  | About / Update Dialog       | Floating Notice Toast
```

### Key Architectural Invariants
1. **Store (`src/store/{mod.rs, state.rs, getters.rs, keymap.rs, tasks.rs, test_seed.rs, actions.rs, tests.rs}`)**: Module-level private signals only (zero `pub Signal`). `state.rs` owns reactive signals and atomic commits; `getters.rs` exposes tracked selectors (including merged `InstalledEntry` pairing installed apps with pending `AppUpdate`s); `keymap.rs` owns `DesktopKeymap` persisted under its own storage key (`sundae.keymap.v1`) so `SundaePrefs` (`~/.config/sundae/prefs.json`) stays untouched; `tasks.rs` manages serialized CLI queue polling, monotonic `log_seq` tracking, and taskbar progress; `actions.rs` executes non-blocking startup (`load`), scoped multi-thread Scoop scanning (`BucketScanner::scan_buckets`, `InstalledManager::scan_installed`, `UpdatesManager::check_updates`), off-UI-thread `ScoopEnv::detect()` / config loads & saves, queued CLI `scoop hold`/`unhold` commands, awaited `set_clipboard_text` writes, route-history `navigate_back`, and GitHub release checks via `bento::updater::trigger_update_check`.
2. **Command Injection Defense (`src/scoop/process.rs`, `src/views/buckets.rs`)**: All package/bucket names are validated against strict `[A-Za-z0-9._-]` (alphanumeric start) and bucket URLs against `https://`, `git://`, or existing absolute directories before enqueueing and again before spawning. Scoop executes via `powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand <utf16le-base64>` configuring UTF-8 output encoding and invoking single-quoted `<scoop.ps1>` (or `scoop` when `scoop.ps1` is absent) with single-quoted arguments, with zero `-Command` string interpolation.
3. **Virtualized Lists & Edge-to-Edge Scroll (`ISSUE-011`)**: `discover.rs`, `installed.rs`, and `terminal_drawer.rs` use edge-to-edge `list(count, |at| ...)` with stable keys, zero per-row local signals, and internal row horizontal padding so scrollbars never intrude on cards; `buckets.rs` and `config.rs` use `bento::ui::page_scroll_body`.
4. **Window Model v2, Silent Autostart & Window Memory**: Root UI is wrapped in `bento::shell::desktop_window` (`window().id("main")`, 880×600 minimum, 48px hidden title bar, `close_on_press = false`, automatic `on_reopen` single-instance restore via `bento::shell::restore_and_focus_window`, and silent tray launch when started with `--silent` / `--minimized` / `--tray`). `store::load()` registers `init_autostart("com.xcmm.sundae", Some("Sundae"))` with `--silent` (auto-migrating existing enabled/legacy entries on startup) so OS boot starts Sundae silently in the system tray without popping up a window, while tray click or `singleInstance` relaunch restores and focuses it. Uninstall (`confirm_uninstall_overlay`, with optional `--purge` checkbox) and bucket removal (`confirm_remove_bucket_overlay`) are built with `bento::ui::confirm_dialog`. Settings sections reuse `bento::ui::{section_title_with_icon, setting_row, close_behavior_radio_group, shortcut_recorder_button}`. Window close respects `CloseBehavior` (`Ask` / `Tray` / `Exit`), window size/position is remembered via `bento::shell::remember_window_placement` (without unhiding or overwriting bounds while hidden), Scoop indexing/task progress is mirrored to the OS taskbar via `bento::shell::set_window_progress` / `clear_window_progress`, workspace binds mouse side-button Back navigation via `bento::shell::bind_aux_navigation` (`on_aux_click`), and async action buttons surface busy state via `bento::ui::action_busy`. Title bar right controls use `bento::shell::title_bar_right_with_theme`.
5. **Native Directory Opening**: Delegates via `bento::shell::open_directory` and `bento::shell::open_local_file` (backed by NSH 0.12.0 `open_path`) inside background `blocking` tasks, keeping UI-thread responsiveness consistent.
6. **Unified Family Icons & Brand Assets**: All 24×24 `currentColor` stroke icons are centralized in `bento::ui::icons` and re-exported by `src/ui/icons.rs` (`CachedTrayIcon`) with zero local stroke SVGs. Sundae owns only its full-color brand mark (`assets/logo-mark.svg`, rendered via `bento::ui::icons::brand_mark_svg`), desktop icon (`assets/logo.svg`, `assets/icon.png`), and 64×64 tray icon (`assets/tray-icon.png`).

---

## 4. Component Ledger (M4 Verified)

Audit scope: all Bento components consumed by `Sundae/src/`, all Sundae app-local views/widgets, and all direct `nsh_base` / `nsh_core` UI calls (`reuse` = adopt Bento M2/M3 directly; `migrate` = updated Sundae local view/widget in M4 to Bento v2.4.0 semantic roles + Motion 2.1; `keep` = retain direct primitive/asset with rationale; `n/a` = non-visual OS/system API).

### 4.1 Bento Components Used

| 组件 ID | 导出名 | 使用页 | 变体 | 状态 | 负责人 | 证据 | 结论 |
|---|---|---|---|---|---|---|---|
| A01 | `bento::ui::action`, `action_sm`, `action_disabled`, `action_sm_disabled`, `action_busy` | `shell.rs`, `terminal_drawer.rs`, `dialogs.rs`, `discover.rs`, `installed.rs`, `updates.rs`, `buckets.rs`, `config.rs` | `ButtonKind::{Primary, Secondary, Ghost, Destructive}`, busy, disabled | 正常 / 悬停 / 按下 / 焦点 / 忙碌 / 禁用 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| A02 | `bento::ui::icon_action`, `icon_action_with_tip`, `icon_action_spinning_with_tip` | `shell.rs`, `ui/search.rs`, `installed.rs` | `IconKind::{Secondary, Subtle, Danger}`, spinning refresh, dynamic keymap tooltip | 正常 / 悬停 / 按下 / 焦点 / 忙碌 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| A03 | `bento::ui::external_link` | `dialogs.rs` | License URL & homepage link in Package Detail | 正常 / 悬停 / 焦点 | Sundae (M4) | `tests/screen.rs` (`runtime_reduce_motion_toggle_theme_and_long_copy_stress`) | `reuse` |
| A05 | `bento::shell::title_bar_right_with_theme` (wraps `segmented_icon_reactive`) | `shell.rs` | Theme mode (`System` / `Light` / `Dark`) + window controls | 正常 / 悬停 / 选中 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| B01 | `bento::ui::{text_field, text_field_reactive}` | `buckets.rs`, `config.rs` | Standard labeled, masked (`gh_token`), keymap rebind input, explicit `focus_visible` | 正常 / 悬停 / 焦点 / 遮罩 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| B02 | `ui::sundae_search_input` (`src/ui/search.rs`) | `discover.rs`, `installed.rs` | `ElementRef`-attached search input (`Ctrl+F`), fixed `26pt` clear button slot, `SurfaceRole::Raised` | 正常 / 悬停 / 焦点 / 非空清空 / IME | Sundae (M4) | `tests/screen.rs` (`discover_search_and_bucket_filtering_work`, `desktop_keymap_*`) | `migrate` (包裹 `ElementRef` 并对齐 M2 角色) |
| B04 | `bento::ui::checkbox` | `dialogs.rs` | `--purge` destructive option inside `confirm_uninstall_overlay` | 未选 / 已选 / 悬停 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| B06 | `bento::ui::toggle_switch`, `title_bar_autostart_toggle` | `config.rs`, `shell.rs` | Controlled setting switches (`aria2`, `sqlite`, `ignore_running`) & autostart | 开 / 关 / 悬停 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| C01/C02 | `bento::ui::hotkey_badge`, `bento::keymap::{DesktopKeymap, bind_desktop_keymap}` | `store/keymap.rs`, `shell.rs`, `config.rs` | Desktop keymap registry (`sundae.keymap.v1`), scope isolation, inline rebind, conflict & reset | 正常 / 录入隔离 / 冲突 / 禁用 | Sundae (M4) | `store::tests` + `tests/screen.rs` (`desktop_keymap_*`) | `reuse` |
| E01 | `bento::ui::sidebar_nav_item` | `shell.rs` | 5 routes with optional live `.tabular_nums()` count badge | 正常 / 悬停 / 选中 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| E03 | `bento::ui::filter_chip` | `discover.rs` | Bucket filter bar (`全部源` + dynamic `each` buckets) | 正常 / 悬停 / 按下 / 选中 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| G01 | `bento::ui::{section_title_with_icon, setting_row}` | `config.rs` | Config section headers & two-column switch rows | 静态 / 焦点传递 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| G03 | `bento::ui::close_behavior_radio_group` | `config.rs` | `CloseBehavior::{Ask, Tray, Exit}` selector | 选中 / 悬停 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I01 | `bento::ui::card` | `shell.rs`, `buckets.rs`, `config.rs` | Static surface cards (empty Scoop guidance, bucket items, config sections) | 静态 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I02 | `bento::ui::{meta_row, section_header}` | `dialogs.rs`, `buckets.rs` | Key/value manifest metadata rows & bucket section titles | 静态 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I03 | `bento::ui::divider` | `dialogs.rs` | Separator inside Package Detail metadata card | 静态 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I04 | `bento::ui::status_badge` | `shell.rs`, `terminal_drawer.rs`, `dialogs.rs`, `discover.rs`, `installed.rs`, `updates.rs`, `buckets.rs`, `config.rs` | `ValueTone::{Ok, Warn, Bad, Info, Neutral}` | 静态 / 文本切换 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I05 | `bento::ui::{empty_state, empty_state_with_action}` | `discover.rs`, `installed.rs`, `updates.rs` | Indexing placeholder, empty search/installed states, up-to-date state | 静态 / 切换显示 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I07 | `bento::ui::{modal_dialog, confirm_dialog}`, `bento::updater::about_dialog`, `bento::shell::confirm_close_dialog` | `dialogs.rs`, `shell.rs` | Package detail, uninstall (`--purge`), remove bucket, about/update, close confirm | 进入 / 打开 / 遮罩 / 退出 / Esc | Sundae (M4) | `tests/screen.rs` | `reuse` |
| I09 | `bento::shell::NoticeCenter` (`store::notices().overlay`) | `shell.rs` | Bottom floating toast (`Ok` / `Warn` / `Bad` / `Info`), suppressed when dialog open | 进入 / 队列 / 遮罩让位 / 自动消失 | Sundae (M4) | `tests/screen.rs` (`runtime_reduce_motion_*`, `missing_scoop_*`, `navigation_*`) | `reuse` |
| J01 | `bento::ui::icons::*`, `brand_mark_svg`, `CachedTrayIcon` | `src/ui/icons.rs`, 全应用 | 24×24 stroke icons + Sundae SVG mark + 64×64 tray icon | 静态 / 刷新旋转 | Sundae (M4) | `tests/screen.rs` | `reuse` |
| K01 | `bento::shell::{desktop_window, title_bar_shell, title_bar_brand_clickable, remember_window_placement, bind_close_handler, set_window_progress, clear_window_progress, restore_and_focus_window, autostart_tray_item, close_behavior_submenu, toggle_window_fullscreen}` | `src/lib.rs`, `src/shell.rs` | 48px hidden title bar, single-instance reopen, silent tray launch, taskbar progress, `Alt+Enter` fullscreen | 正常 / 隐藏 / 恢复 / 进度 / 焦点 | Sundae (M4) | `tests/screen.rs` | `reuse` |

### 4.2 Sundae App-Local Views, Custom Widgets & Direct NSH UI Calls

| 组件 ID | 导出名 | 使用页 | 变体 | 状态 | 负责人 | 证据 | 结论 |
|---|---|---|---|---|---|---|---|
| K03 / Local | `terminal_drawer` (`src/ui/terminal_drawer.rs`) | `shell.rs` | 236px collapsible drawer + `list()` log stream + `initial_scroll_at_end` + `on_scroll` 守卫 + `terminal-jump-bottom` 提示 | 收起 / 展开 / 运行中 / 向上回看防抢滚 / 新消息跳底 | Sundae (M4) | `tests/screen.rs` (`terminal_drawer_preserves_scroll_position_and_shows_jump_to_bottom`) | `migrate` (§06 已完成) |
| Local | Sidebar terminal footer (`src/shell.rs`) | `shell.rs` | `nsh_base::button` + `ControlDensity::Standard` + `MotionToken::Hover`/`PRESS_SCALE` + `.tabular_nums()` | 正常 / 悬停 / 按下 / 展开态 / 任务运行态 | Sundae (M4) | `tests/screen.rs` | `migrate` (已去除 `MOTION_FAST_MS` 与挂载快照) |
| I05 / Local | `missing_scoop_view` (`src/shell.rs`) | `shell.rs` | Empty Scoop guidance card (`SurfaceRole::Inset` cmd block) + `action_busy` | 静态 / 检测中 / 复制命令 | Sundae (M4) | `tests/screen.rs` (`missing_scoop_view_renders_and_copies_install_command`) | `migrate` (已对齐 M2 角色) |
| K03 / Local | `discover_view` (`src/views/discover.rs`) | `shell.rs` (`Route::Discover`) | Header + `sundae_search_input` + `filter_chip` bar + `list()` `SurfaceRole::Raised` cards + `.tabular_nums()` | 索引中 / 空结果 / 滚动回收 / 已安装态 | Sundae (M4) | `tests/screen.rs` | `migrate` (已对齐 M2 角色与 `H`/`I`) |
| K03 / Local | `installed_view` (`src/views/installed.rs`) | `shell.rs` (`Route::Installed`) | Header + `sundae_search_input` + `list()` cards (normal vs failed) + `MotionToken::Hover` | 正常 / 已锁定 / 安装异常 / 滚动回收 | Sundae (M4) | `tests/screen.rs` | `migrate` (已去除 `MOTION_INSTANT_MS` 改用 `MotionToken::Hover`) |
| K03 / I05 | `updates_view` (`src/views/updates.rs`) | `shell.rs` (`Route::Updates`) | Header + `list()` cards + `MotionToken::Hover` + `empty_state_with_action` | 待更新 / 同步中 / 全部最新空态 | Sundae (M4) | `tests/screen.rs` | `migrate` (已迁至 `MotionToken::Hover` + `empty_state_with_action`) |
| Local | `buckets_view` (`src/views/buckets.rs`) | `shell.rs` (`Route::Buckets`) | 3-section `scroll()` (Added `each` + `L` layout animation, Popular cards, Custom Git form) | 空源 / 已添加 / 校验错误 / 提交中 | Sundae (M4) | `tests/screen.rs` | `migrate` (已对齐 M2 角色与 `L`) |
| Local | `config_view` (`src/views/config.rs`) | `shell.rs` (`Route::Config`) | 6-section `scroll()` form (`card`, `setting_row`, `toggle_switch`, `text_field`, `close_behavior_radio_group`, `config_keymap_section`) | 加载同步 / 脏编辑 / 改绑录入 / 冲突提示 / 保存中 | Sundae (M4) | `tests/screen.rs` | `migrate` (已对齐 M2 角色与 Keymap UI) |
| I07 / Local | `package_detail_content` (`src/dialogs.rs`) | `dialogs.rs` | Custom `modal_dialog` body (`SurfaceRole::Inset` meta card, `ValueTone::Warn` notes card, `RadiusTier::Sm`/`Md`) | 打开 / 滚动 / 复制 / 关闭 / 安装 | Sundae (M4) | `tests/screen.rs` | `migrate` (已对齐 M2 角色与留白) |
| J01 | `ui::icons::{brand_mark, tray_icon_src}` (`src/ui/icons.rs`) | `lib.rs`, `shell.rs` | Sundae SVG logo-mark & cached 64×64 tray PNG | 静态 | Sundae | `tests/screen.rs` | `keep` (应用专属品牌资产) |
| Direct NSH | `nsh_base::button` (`src/views/{discover,installed,updates}.rs`, `shell.rs`, `terminal_drawer.rs`) | 全应用 | Row clickable container & footer/jump-bottom pills (`focus_visible(focus_ring)` + `accessibility_label`) | 正常 / 焦点 / 激活 | Sundae | `tests/screen.rs` | `keep` (虚拟列表行点击与自定义浮标容器) |
| Direct NSH | `nsh_base::theme` (`shell.rs`, `terminal_drawer.rs`, `buckets.rs`) | 局部 | Sidebar/theme tokens (`sidebar`, `primary`, `accent_foreground`, `destructive`) 配合 `bento::ui::{surface_color, border_color, text_color_role}` | 浅/深/自定义强调色 | Sundae (M4) | `tests/screen.rs` | `keep` (全部语义读数，零硬编码色值) |
| Direct NSH | `nsh_core::element::desktop::{current_window, quit, set_tray, tray, MenuItem}` (`src/shell.rs`) | `shell.rs` | Native desktop window handle & system tray menu | 正常 / 隐藏 / 退出 | Sundae | `tests/screen.rs` | `n/a` (原生系统托盘与窗口句柄，无自绘动效) |
| Direct NSH | `nsh_core::prelude::*` (`on_key_with`, `set_clipboard_text`, `element_ref`, `list`, `when`, `each`, `scroll`) | 全应用 | Escape recording/modal handler, clipboard write, scroll/input refs, reactive layout | 全局 | Sundae (M4) | `tests/screen.rs` | `keep` (`on_key` 已统一迁至 `bento::keymap::bind_desktop_keymap`) |

---

## 5. Motion 2.1 Tokens & Per-Screen Motion Inventory

### 5.1 Motion Tokens (M4 Active)
- **Motion 2.1 Presets (`bento::motion`, zero mount-time `reduce_motion()` snapshots)**:
  - `I` 即时 (`0ms`): 键盘焦点环、禁用态、命中、可读状态、无动画虚拟列表滚动
  - `P` 按压 (`80ms` 按下 / `120ms` 回位): 独立按钮与 `terminal-jump-bottom` 缩至 `PRESS_SCALE` (`0.97`)；列表行、输入框与窗口键不缩放
  - `H` 悬停 (`120ms` ease-out): 指针背景与前景过渡
  - `G` 替换 (`150ms`): 同槽图标/徽标/状态文案交叉淡化
  - `S` 选择 (`180ms` ease-in-out): 主题分段滑块、单选指示、侧栏选中切换
  - `O` 浮层 (入 `200ms` ease-out / 出 `140ms` ease-in): 模态弹窗、工具提示、通知 Toast
  - `L` 布局 (`220ms`): 终端抽屉显隐及 `Buckets` 列表增删局部过渡（禁止包裹虚拟列表滚动或窗口连续 resize）
  - `N` 导航 (`260ms`, `NAVIGATION_SHIFT_PT = 8pt`): 主工作区 5 路由切换淡入与轻微位移（初始挂载跳过，减弱模式归零）
  - `B` 忙碌 (~`1s` 周期): 刷新图标旋转与不确定进度提示（离屏、完成、卸载即停）
- **Reduced Motion**: Checked reactively via `bento::motion::is_reduced_motion()` (combining OS `reduce_motion()` and runtime `simulated_reduce_motion()`). When active, all scale/slide/rotation/reveal transitions collapse to `0ms` instant state changes; status remains legible via text, badges, static checkmarks, and OS taskbar progress.

### 5.2 Per-Screen Motion Inventory (All Screens, Drawers & Dialogs)

| 画面 / 浮层与变体 | 触发 → 终态 | 工具 / 预设 | 减弱与中断 (`is_reduced_motion` & 中断) | 键盘 / 返回路径 | 证据 / 结论 |
|---|---|---|---|---|---|
| **Desktop Shell & Title Bar (`shell.rs`)** | 刷新按钮旋转、主题分段切换 (`System`/`Light`/`Dark`)、任务栏进度 (`Indeterminate`/`Normal`/`Error`)、全屏切换 | `B` (刷新图标旋转) + `S` (主题分段滑块) + 原生 `set_window_progress` | 减弱：刷新保持静态 `disabled`/标签，分段切换 `I` (`0ms`)；中断：快速连切主题最后目标胜出，扫描完成/卸载即停旋转并 `clear_window_progress` | `Ctrl+R` 刷新索引；`Alt+Enter` 全屏 (无 `F11`)；`Tab` 遍历自启开关/刷新/终端/主题分段 | Verified (`tests/screen.rs`) |
| **Sidebar Navigation & Footer (`shell.rs`)** | 4 路由切换 (`Discover`/`Installed`/`Buckets`/`Config`，可用更新角标挂至 `Installed`)；底栏任务终端开关切换 | `S` (侧栏选中指示) + `N` (工作区路由切换) + `P`/`H` (底栏开关按钮) | 减弱：`scale` 与位移归零 (`0ms`)；数字徽章 `.tabular_nums()` 始终 `I` 不弹跳 | `Tab` 焦点环 (`I`) + `Enter`/`Space` 切路由；`Ctrl+J` 切终端抽屉；`Alt+Left` / 鼠标侧键返回 | Verified (`tests/screen.rs`) |
| **Missing Scoop View (`shell.rs`)** | 无 Scoop 时显示引导卡片 → 点击「复制安装命令」触发 Toast / 「重新检测环境」进入 `action_busy` | `I05` / `I01` 静态卡片 + `A01` `action_busy` (`G→B`) | 减弱：`action_busy` 保持静态「检测中…」与禁用透明度 | `Tab` 聚焦复制与重检按钮；始终允许切换到 `Config` 页 | Verified (`tests/screen.rs`: `missing_scoop_view_renders_and_copies_install_command`) |
| **Discover Screen (`discover.rs`)** | 搜索输入过滤 / 点击 Bucket `filter_chip`（`horizontal_fading_scroll` 边缘渐隐）筛选 / 滚动 120+ 项贴边 `list()` / 悬停行卡 / 点击进入详情 | `H` (行与 chip 悬停) + `I` (虚拟列表过滤、搜索与回收零逐行入场) + `B` (索引空态切换) | 减弱与正常一致：列表过滤与回收始终 `0ms` 防抖动；快速连续输入最后目标胜出，回收不串态 | `Ctrl+F` 聚焦搜索框；`Alt+Left` 清除 Bucket 筛选或搜索词；`Tab` 遍历 chip 与行按钮 | Verified (`tests/screen.rs`: `discover_*`, `desktop_keymap_*`) |
| **Installed & Updates Screen (`installed.rs`, `ISSUE-009`)** | 切换「全部 / 可更新」筛选 / 关键词过滤 / 滚动贴边 `list()` / 点击「同步仓库源」「一键全部更新」「更新」/ 切换 `锁定`/`解锁` 徽标 / 卸载或打开目录 | `H` (`MotionToken::Hover`) + `G→B` (`action_busy`) + `G` (`已锁定版本` / `v旧 → v新` 徽标) + `I` (列表回收) | 减弱：`H`/`G` 降为 `0ms`；目录/清单在 `blocking` 线程打开，不阻塞 UI 状态；无更新时静态展示「已全部为最新」 | `Ctrl+F` 聚焦过滤框；`Alt+Left` 先清过滤词与可更新筛选再返回；`Tab` 遍历同步、全部更新、筛选芯片与行操作 | Verified (`tests/screen.rs`) |
| **Buckets Screen (`buckets.rs`)** | 添加/移除仓库源后 `each` 列表更新、推荐源「添加」→「已添加」状态切换、自定义表单校验报错 Toast（`page_scroll_body` 贴边滚动） | `G` (已添加状态切换) + `L` (`trigger_layout_animation`) + `O` (校验错误 Toast) | 减弱：`0ms` 完成添加/错误反馈；表单提交前同步校验名称与 URL，失败不清空输入 | `Tab` 遍历已添加「移除」、推荐「添加」、自定义名称/URL 输入框及「添加源」 | Verified (`tests/screen.rs`: `bucket_form_*`, `navigation_*`) |
| **Config Screen (`config.rs`)** | `linked_signal` 自动同步异步配置 / 开关与 `CloseBehavior` 切换 / `shortcut_recorder_button` 按键录制、冲突替换、解绑与重置（`ISSUE-004`） | `S` (`toggle_switch` 与 `close_behavior_radio_group`) + `O` (保存结果 Toast) + `I` (Keymap 录制隔离) | 减弱：`S`/`O` 降为 `0ms`；卸载/离开路由自动清除录制态 | `Ctrl+,` 直达；`Esc` 取消录制、`Backspace`/`Delete` 解绑快捷键；`Tab` 遍历表单与快捷键行 | Verified (`tests/screen.rs`: `desktop_keymap_*`, `runtime_reduce_motion_*`) |
| **Terminal Drawer (`terminal_drawer.rs`, §06 重点)** | `Ctrl+J` 或按钮展开/收起 236px 抽屉；CLI 实时追加日志；用户上滚回看并点击「跳至底部」 | `L` (抽屉展开收起) + `I` (虚拟化日志行零逐行动画) + `H`/`P` (跳底浮标) + `G` (运行中/就绪徽标) | 减弱：`0ms` 显隐；**§06 验收约束**：连续追加日志时若用户向上滚动回看历史日志，严禁强行抢回底部，并显示「N 条新消息 · 跳至底部」 | `Ctrl+J` 随时展开/收起；`Tab` 遍历「停止任务」「清空」「收起」「跳至底部」 | Verified (`tests/screen.rs`: `terminal_drawer_preserves_scroll_position_and_shows_jump_to_bottom`) |
| **Package Detail Dialog (`dialogs.rs`)** | 点击列表行/详情打开 → 内部滚动 Shims/Depends/Notes → 复制命令 / 安装 / 关闭 | `O` (`modal_dialog` 遮罩淡化 + 居中入 `200ms`/出 `140ms`) + `O` (复制命令 Toast) | 减弱：`0ms` 显现/关闭；点击遮罩或「关闭」立即停止交互并归还焦点 | `Esc` 优先关闭顶层弹窗；弹窗打开时隔离底层 `Alt+Left`/`Ctrl+R` 等全局快捷键 | Verified (`tests/screen.rs`) |
| **Confirm Uninstall & Confirm Remove Bucket (`dialogs.rs`)** | 点击「卸载」/「移除」打开确认框 → 勾选 `--purge` 复选框 → 取消或确认入队 | `O` (`confirm_dialog` 遮罩 + 浮层) + `G` (`--purge` 勾选显隐) | 减弱：`0ms` 显现/关闭；危险按钮始终保留明确对象名称与操作后果文案 | `Esc` 取消并关闭；`Tab` 遍历 `--purge` 复选框、「取消」、「确认卸载/移除」 | Verified (`tests/screen.rs`) |
| **About & Confirm Close Dialogs (`dialogs.rs`, `shell.rs`)** | 标题栏/托盘点击「关于」检查更新；关闭按钮在 `CloseBehavior::Ask` 时弹出确认关闭 | `O` (`about_dialog` / `confirm_close_dialog`) + `B` (检查更新忙碌态) | 减弱：`0ms` 显现/关闭；检查更新取消/关闭不丢状态 | `Esc` 按最顶层优先关闭 (`is_keymap_recording` → `close_confirm_open` → `dismiss_top_dialog`) | Verified (`tests/screen.rs`) |
| **Notice Toast & Hint Tooltip (`shell.rs`, Bento)** | 操作完成/校验失败触发底部 Toast (3s/6s)；悬停/聚焦图标按钮显示 Tooltip | `O` (`notice_toast` / `hint_tooltip`) + `L` (Toast 队列) | 减弱：`0ms` 显隐；有模态弹窗打开时 Toast 自动隐藏 (`!any_dialog_open()`) 不抢焦点；悬停/焦点暂停超时 | 不抢焦点；`Esc` 可收起 Tooltip | Verified (`tests/screen.rs`) |

---

## 6. Accessibility & Keyboard Contract

- Every interactive control uses semantic `bento::ui` wrappers built on `nsh_base` (`button()`, `input()`, `checkbox()`, `switch()`, `link()`).
- Every icon-only button (`Refresh`, `Terminal`, `Theme System/Light/Dark`, `Clear Search`, `Close Dialog`, `Open Folder`, `Open Manifest`, `Uninstall`) carries an explicit `accessibility_label`.
- Desktop shortcuts managed via `bento::keymap::bind_desktop_keymap` (persisted independently under `sundae.keymap.v1`, `When::Auto` IME composition protection, modal isolation, and recording isolation):
  - `app.settings` (`mod+,`): Switch to Config & Keymap settings view
  - `search.focus` (`mod+f`): Focus active search box (or switch to Discover and focus)
  - `app.refresh` (`mod+r`): Refresh local Scoop index & installed apps
  - `navigation.back` (`alt+left`): Clear active filter/query or navigate back to previous route
  - `window.fullscreen` (`alt+enter`, never `F11`): Toggle window fullscreen mode
  - `terminal.toggle` (`mod+j`): Toggle bottom terminal drawer
  - `escape` (`When::Always`): Cancel active shortcut recording first, then close topmost open dialog (`close_confirm_open` → Detail / Uninstall / Remove Bucket / About)
- Status is never conveyed by color alone: every status badge pairs semantic tone with explicit Chinese text (`已安装`, `已锁定版本`, `安装异常`, `待更新`, `执行中`, `活跃`, `就绪`).

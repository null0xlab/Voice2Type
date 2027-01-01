pub mod autostart;
pub mod error;
pub mod hotkey;
pub mod inject;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "windows")]
pub use windows::{clipboard, input, overlay, target, watcher, window};

#[cfg(target_os = "linux")]
pub use linux::{clipboard, input, overlay, target, watcher, window};

#[cfg(target_os = "macos")]
pub use macos::{clipboard, input, overlay, target, watcher, window};

pub use autostart::Autostart;
pub use clipboard::{
    ClipboardSnapshot, DEFAULT_SNAPSHOT_LIMIT, RestoreOutcome, read_unicode_text, sequence_number,
    write_unicode_text,
};
pub use error::PlatformError;
pub use hotkey::{
    HotkeyEvent, HotkeyManager, HotkeyState, from_code, from_global_hotkey, install_wake_context,
    to_code, to_global_hotkey,
};
pub use inject::{
    CLIPBOARD_SETTLE_MS, InsertReport, MODIFIER_WAIT_MS, insert_text, recheck_before_insert,
};
pub use input::{
    HeldModifiers, held_modifiers, send_paste_cmd_v, send_paste_ctrl_shift_v, send_paste_ctrl_v,
    send_unicode_text, wait_modifiers_released,
};
pub use overlay::{OverlayCommand, OverlayEvent, OverlayHandle, OverlayPlacement, spawn_overlay};
pub use target::{
    FocusInfo, RecheckResult, TargetSnapshot, TargetState, capture_target, classify_control_type,
    current_process_elevated, focused_password, probe_focused_element, process_elevated,
    process_exe_name, recheck_target, target_requires_elevation,
};
pub use watcher::{SystemEvent, SystemWatcher};
pub use window::{
    MonitorArea, cursor_position, enable_per_monitor_dpi_awareness, monitor_areas,
    monitor_for_point,
};

pub mod error;
pub mod hotkey;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub use windows::autostart::Autostart;
#[cfg(target_os = "windows")]
pub use windows::clipboard::{
    ClipboardSnapshot, DEFAULT_SNAPSHOT_LIMIT, RestoreOutcome, read_unicode_text, sequence_number,
    write_unicode_text,
};
#[cfg(target_os = "windows")]
pub use windows::inject::{
    CLIPBOARD_SETTLE_MS, InsertReport, MODIFIER_WAIT_MS, insert_text, recheck_before_insert,
};
#[cfg(target_os = "windows")]
pub use windows::input::{
    HeldModifiers, held_modifiers, send_paste_ctrl_shift_v, send_paste_ctrl_v, send_unicode_text,
    wait_modifiers_released,
};
#[cfg(target_os = "windows")]
pub use windows::overlay::{
    OverlayCommand, OverlayEvent, OverlayHandle, OverlayPlacement, spawn_overlay,
};
#[cfg(target_os = "windows")]
pub use windows::target::{
    FocusInfo, RecheckResult, TargetSnapshot, TargetState, capture_target, classify_control_type,
    current_process_elevated, focused_password, probe_focused_element, process_elevated,
    process_exe_name, recheck_target, target_requires_elevation,
};
#[cfg(target_os = "windows")]
pub use windows::watcher::{SystemEvent, SystemWatcher};
#[cfg(target_os = "windows")]
pub use windows::window::{
    MonitorArea, cursor_position, enable_per_monitor_dpi_awareness, monitor_areas,
    monitor_for_point, monitor_for_window, outer_window_rect, window_dpi_scale,
};

pub use error::PlatformError;
pub use hotkey::{
    HotkeyEvent, HotkeyManager, HotkeyState, from_code, from_global_hotkey, to_code,
    to_global_hotkey,
};

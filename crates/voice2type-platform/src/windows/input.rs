use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY,
    VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_SHIFT, VK_V,
};

use crate::error::PlatformError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
}

impl HeldModifiers {
    pub fn any(self) -> bool {
        self.shift || self.ctrl || self.alt || self.win
    }
}

fn key_down(vk: i32) -> bool {
    let state = unsafe { GetAsyncKeyState(vk) };
    (state as u16 & 0x8000) != 0
}

pub fn held_modifiers() -> HeldModifiers {
    HeldModifiers {
        shift: key_down(VK_LSHIFT.0 as i32) || key_down(VK_RSHIFT.0 as i32),
        ctrl: key_down(VK_LCONTROL.0 as i32) || key_down(VK_RCONTROL.0 as i32),
        alt: key_down(VK_LMENU.0 as i32) || key_down(VK_RMENU.0 as i32),
        win: key_down(VK_LWIN.0 as i32) || key_down(VK_RWIN.0 as i32),
    }
}

pub fn wait_modifiers_released(timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if !held_modifiers().any() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn keyboard_input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> Result<(), PlatformError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(PlatformError::os(
            "SendInput was blocked or partially rejected",
            sent,
        ));
    }
    Ok(())
}

fn virtual_key_event(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let flags = if key_up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    keyboard_input(vk, scan, flags)
}

pub fn send_unicode_text(text: &str) -> Result<(), PlatformError> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut index = 0usize;
    while index < units.len() {
        let mut batch: Vec<INPUT> = Vec::with_capacity(64);
        while index < units.len() && batch.len() < 60 {
            let unit = units[index];
            let is_high_surrogate = (0xD800..=0xDBFF).contains(&unit);
            let mut pair_units = vec![unit];
            if is_high_surrogate && index + 1 < units.len() {
                pair_units.push(units[index + 1]);
                index += 1;
            }
            for code_unit in pair_units {
                batch.push(keyboard_input(VIRTUAL_KEY(0), code_unit, KEYEVENTF_UNICODE));
                batch.push(keyboard_input(
                    VIRTUAL_KEY(0),
                    code_unit,
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                ));
            }
            index += 1;
        }
        send(&batch)?;
    }
    Ok(())
}

pub fn send_paste_ctrl_v() -> Result<(), PlatformError> {
    let inputs = [
        virtual_key_event(VK_CONTROL, false),
        virtual_key_event(VK_V, false),
        virtual_key_event(VK_V, true),
        virtual_key_event(VK_CONTROL, true),
    ];
    send(&inputs)
}

pub fn send_paste_ctrl_shift_v() -> Result<(), PlatformError> {
    let inputs = [
        virtual_key_event(VK_CONTROL, false),
        virtual_key_event(VK_SHIFT, false),
        virtual_key_event(VK_V, false),
        virtual_key_event(VK_V, true),
        virtual_key_event(VK_SHIFT, true),
        virtual_key_event(VK_CONTROL, true),
    ];
    send(&inputs)
}

pub fn send_paste_cmd_v() -> Result<(), PlatformError> {
    send_paste_ctrl_v()
}

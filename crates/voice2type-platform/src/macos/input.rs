use enigo::{Direction, Enigo, Key, Keyboard, Settings};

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

pub fn held_modifiers() -> HeldModifiers {
    HeldModifiers::default()
}

pub fn wait_modifiers_released(_timeout_ms: u64) -> bool {
    true
}

fn with_enigo<T>(
    action: impl FnOnce(&mut Enigo) -> Result<T, enigo::InputError>,
) -> Result<T, PlatformError> {
    let mut enigo = Enigo::new(&Settings::default())
        .map_err(|error| PlatformError::message(format!("input backend unavailable: {error}")))?;
    action(&mut enigo)
        .map_err(|error| PlatformError::message(format!("input injection failed: {error}")))
}

pub fn send_unicode_text(text: &str) -> Result<(), PlatformError> {
    with_enigo(|enigo| enigo.text(text))
}

fn send_chord(modifiers: &[Key], key: char) -> Result<(), PlatformError> {
    with_enigo(|enigo| {
        for modifier in modifiers {
            enigo.key(*modifier, Direction::Press)?;
        }
        let result = enigo.key(Key::Unicode(key), Direction::Click);
        for modifier in modifiers.iter().rev() {
            let released = enigo.key(*modifier, Direction::Release);
            if result.is_ok() {
                released?;
            } else {
                let _ = released;
            }
        }
        result
    })
}

pub fn send_paste_ctrl_v() -> Result<(), PlatformError> {
    send_chord(&[Key::Control], 'v')
}

pub fn send_paste_ctrl_shift_v() -> Result<(), PlatformError> {
    send_chord(&[Key::Control, Key::Shift], 'v')
}

pub fn send_paste_cmd_v() -> Result<(), PlatformError> {
    send_chord(&[Key::Meta], 'v')
}

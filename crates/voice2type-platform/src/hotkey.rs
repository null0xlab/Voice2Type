use std::sync::{Mutex, OnceLock};

use crossbeam_channel::{Receiver, Sender, unbounded};
use global_hotkey::GlobalHotKeyEvent;
use global_hotkey::hotkey::{Code, HotKey, Modifiers as GlobalModifiers};
use global_hotkey::{GlobalHotKeyManager, HotKeyState as GlobalState};
use voice2type_core::shortcut::{Key, NamedKey, Shortcut, ShortcutAction};

use crate::error::PlatformError;

static RAW_EVENTS: OnceLock<(Sender<GlobalHotKeyEvent>, Receiver<GlobalHotKeyEvent>)> =
    OnceLock::new();
static WAKE_CONTEXT: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();

pub fn install_wake_context(ctx: &egui::Context) {
    let slot = WAKE_CONTEXT.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(ctx.clone());
    }
}

fn wake_ui() {
    if let Some(slot) = WAKE_CONTEXT.get()
        && let Ok(guard) = slot.lock()
        && let Some(ctx) = guard.as_ref()
    {
        ctx.request_repaint();
    }
}

fn raw_events() -> &'static (Sender<GlobalHotKeyEvent>, Receiver<GlobalHotKeyEvent>) {
    RAW_EVENTS.get_or_init(|| {
        let channel = unbounded();
        let sender = channel.0.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            let _ = sender.send(event);
            wake_ui();
        }));
        channel
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyState {
    Pressed,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyEvent {
    pub action: ShortcutAction,
    pub state: HotkeyState,
}

pub struct HotkeyManager {
    manager: GlobalHotKeyManager,
    registrations: Vec<(ShortcutAction, HotKey)>,
}

impl HotkeyManager {
    pub fn new() -> Result<Self, PlatformError> {
        let _ = raw_events();
        let manager = GlobalHotKeyManager::new()
            .map_err(|error| PlatformError::os("global shortcut manager", error))?;
        Ok(Self {
            manager,
            registrations: Vec::new(),
        })
    }

    pub fn register(
        &mut self,
        action: ShortcutAction,
        shortcut: Shortcut,
    ) -> Result<(), PlatformError> {
        let hotkey = match to_global_hotkey(shortcut) {
            Some(hotkey) => hotkey,
            None => {
                return Err(PlatformError::Unsupported(
                    "this key cannot be used as a global shortcut on this platform",
                ));
            }
        };
        if let Some((other_action, _)) = self
            .registrations
            .iter()
            .find(|(_, registered)| registered.id() == hotkey.id())
        {
            if *other_action == action {
                return Ok(());
            }
            return Err(PlatformError::Conflict(format!(
                "{} is already assigned to {}",
                shortcut.canonical(),
                other_action.label()
            )));
        }
        self.manager.register(hotkey).map_err(|error| {
            PlatformError::Conflict(format!(
                "{} could not be registered: {error}",
                shortcut.canonical()
            ))
        })?;
        self.unregister(action);
        self.registrations.push((action, hotkey));
        Ok(())
    }

    pub fn unregister(&mut self, action: ShortcutAction) {
        if let Some(position) = self
            .registrations
            .iter()
            .position(|(registered_action, _)| *registered_action == action)
        {
            let (_, hotkey) = self.registrations.remove(position);
            let _ = self.manager.unregister(hotkey);
        }
    }

    pub fn unregister_all(&mut self) {
        for (_, hotkey) in self.registrations.drain(..) {
            let _ = self.manager.unregister(hotkey);
        }
    }

    pub fn registered(&self, action: ShortcutAction) -> Option<Shortcut> {
        self.registrations
            .iter()
            .find(|(registered_action, _)| *registered_action == action)
            .map(|(_, hotkey)| from_global_hotkey(*hotkey))
    }

    pub fn poll(&self) -> Option<HotkeyEvent> {
        Self::drain_events(&self.registrations)
    }

    pub fn drain_events(registrations: &[(ShortcutAction, HotKey)]) -> Option<HotkeyEvent> {
        let (_, receiver) = raw_events();
        loop {
            let event = receiver.try_recv().ok()?;
            let Some((action, _)) = registrations
                .iter()
                .find(|(_, hotkey)| hotkey.id() == event.id)
            else {
                continue;
            };
            let state = match event.state {
                GlobalState::Pressed => HotkeyState::Pressed,
                GlobalState::Released => HotkeyState::Released,
            };
            return Some(HotkeyEvent {
                action: *action,
                state,
            });
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.unregister_all();
    }
}

pub fn to_global_hotkey(shortcut: Shortcut) -> Option<HotKey> {
    let mut modifiers = GlobalModifiers::empty();
    if shortcut.modifiers.ctrl {
        modifiers |= GlobalModifiers::CONTROL;
    }
    if shortcut.modifiers.alt {
        modifiers |= GlobalModifiers::ALT;
    }
    if shortcut.modifiers.shift {
        modifiers |= GlobalModifiers::SHIFT;
    }
    if shortcut.modifiers.super_key {
        modifiers |= GlobalModifiers::META;
    }
    let code = to_code(shortcut.key)?;
    let modifier_option = if modifiers.is_empty() {
        None
    } else {
        Some(modifiers)
    };
    Some(HotKey::new(modifier_option, code))
}

pub fn to_code(key: Key) -> Option<Code> {
    let code = match key {
        Key::Character(ch) => match ch.to_ascii_uppercase() {
            'A' => Code::KeyA,
            'B' => Code::KeyB,
            'C' => Code::KeyC,
            'D' => Code::KeyD,
            'E' => Code::KeyE,
            'F' => Code::KeyF,
            'G' => Code::KeyG,
            'H' => Code::KeyH,
            'I' => Code::KeyI,
            'J' => Code::KeyJ,
            'K' => Code::KeyK,
            'L' => Code::KeyL,
            'M' => Code::KeyM,
            'N' => Code::KeyN,
            'O' => Code::KeyO,
            'P' => Code::KeyP,
            'Q' => Code::KeyQ,
            'R' => Code::KeyR,
            'S' => Code::KeyS,
            'T' => Code::KeyT,
            'U' => Code::KeyU,
            'V' => Code::KeyV,
            'W' => Code::KeyW,
            'X' => Code::KeyX,
            'Y' => Code::KeyY,
            'Z' => Code::KeyZ,
            '0' => Code::Digit0,
            '1' => Code::Digit1,
            '2' => Code::Digit2,
            '3' => Code::Digit3,
            '4' => Code::Digit4,
            '5' => Code::Digit5,
            '6' => Code::Digit6,
            '7' => Code::Digit7,
            '8' => Code::Digit8,
            '9' => Code::Digit9,
            _ => return None,
        },
        Key::Function(number) => match number {
            1 => Code::F1,
            2 => Code::F2,
            3 => Code::F3,
            4 => Code::F4,
            5 => Code::F5,
            6 => Code::F6,
            7 => Code::F7,
            8 => Code::F8,
            9 => Code::F9,
            10 => Code::F10,
            11 => Code::F11,
            12 => Code::F12,
            13 => Code::F13,
            14 => Code::F14,
            15 => Code::F15,
            16 => Code::F16,
            17 => Code::F17,
            18 => Code::F18,
            19 => Code::F19,
            20 => Code::F20,
            21 => Code::F21,
            22 => Code::F22,
            23 => Code::F23,
            24 => Code::F24,
            _ => return None,
        },
        Key::Named(named) => match named {
            NamedKey::Space => Code::Space,
            NamedKey::Comma => Code::Comma,
            NamedKey::Period => Code::Period,
            NamedKey::Slash => Code::Slash,
            NamedKey::Semicolon => Code::Semicolon,
            NamedKey::Quote => Code::Quote,
            NamedKey::BracketLeft => Code::BracketLeft,
            NamedKey::BracketRight => Code::BracketRight,
            NamedKey::Backslash => Code::Backslash,
            NamedKey::Minus => Code::Minus,
            NamedKey::Equal => Code::Equal,
            NamedKey::Backquote => Code::Backquote,
            NamedKey::Tab => Code::Tab,
            NamedKey::Enter => Code::Enter,
            NamedKey::Backspace => Code::Backspace,
            NamedKey::Delete => Code::Delete,
            NamedKey::Insert => Code::Insert,
            NamedKey::Home => Code::Home,
            NamedKey::End => Code::End,
            NamedKey::PageUp => Code::PageUp,
            NamedKey::PageDown => Code::PageDown,
            NamedKey::Up => Code::ArrowUp,
            NamedKey::Down => Code::ArrowDown,
            NamedKey::Left => Code::ArrowLeft,
            NamedKey::Right => Code::ArrowRight,
            NamedKey::Escape => Code::Escape,
            NamedKey::PrintScreen => Code::PrintScreen,
            NamedKey::Pause => Code::Pause,
            NamedKey::Menu => Code::ContextMenu,
            NamedKey::CapsLock => Code::CapsLock,
        },
    };
    Some(code)
}

pub fn from_global_hotkey(hotkey: HotKey) -> Shortcut {
    let modifiers = voice2type_core::shortcut::Modifiers {
        ctrl: hotkey.mods.contains(GlobalModifiers::CONTROL),
        alt: hotkey.mods.contains(GlobalModifiers::ALT),
        shift: hotkey.mods.contains(GlobalModifiers::SHIFT),
        super_key: hotkey.mods.contains(GlobalModifiers::META),
    };
    let key = from_code(hotkey.key);
    Shortcut { modifiers, key }
}

pub fn from_code(code: Code) -> Key {
    let named = match code {
        Code::Space => Some(NamedKey::Space),
        Code::Comma => Some(NamedKey::Comma),
        Code::Period => Some(NamedKey::Period),
        Code::Slash => Some(NamedKey::Slash),
        Code::Semicolon => Some(NamedKey::Semicolon),
        Code::Quote => Some(NamedKey::Quote),
        Code::BracketLeft => Some(NamedKey::BracketLeft),
        Code::BracketRight => Some(NamedKey::BracketRight),
        Code::Backslash => Some(NamedKey::Backslash),
        Code::Minus => Some(NamedKey::Minus),
        Code::Equal => Some(NamedKey::Equal),
        Code::Backquote => Some(NamedKey::Backquote),
        Code::Tab => Some(NamedKey::Tab),
        Code::Enter => Some(NamedKey::Enter),
        Code::Backspace => Some(NamedKey::Backspace),
        Code::Delete => Some(NamedKey::Delete),
        Code::Insert => Some(NamedKey::Insert),
        Code::Home => Some(NamedKey::Home),
        Code::End => Some(NamedKey::End),
        Code::PageUp => Some(NamedKey::PageUp),
        Code::PageDown => Some(NamedKey::PageDown),
        Code::ArrowUp => Some(NamedKey::Up),
        Code::ArrowDown => Some(NamedKey::Down),
        Code::ArrowLeft => Some(NamedKey::Left),
        Code::ArrowRight => Some(NamedKey::Right),
        Code::Escape => Some(NamedKey::Escape),
        Code::PrintScreen => Some(NamedKey::PrintScreen),
        Code::Pause => Some(NamedKey::Pause),
        Code::ContextMenu => Some(NamedKey::Menu),
        Code::CapsLock => Some(NamedKey::CapsLock),
        _ => None,
    };
    if let Some(named) = named {
        return Key::Named(named);
    }
    if let Some(letter) = code_to_letter(code) {
        return Key::Character(letter);
    }
    if let Some(number) = code_to_function(code) {
        return Key::Function(number);
    }
    Key::Character('?')
}

fn code_to_letter(code: Code) -> Option<char> {
    let letter = match code {
        Code::KeyA => 'A',
        Code::KeyB => 'B',
        Code::KeyC => 'C',
        Code::KeyD => 'D',
        Code::KeyE => 'E',
        Code::KeyF => 'F',
        Code::KeyG => 'G',
        Code::KeyH => 'H',
        Code::KeyI => 'I',
        Code::KeyJ => 'J',
        Code::KeyK => 'K',
        Code::KeyL => 'L',
        Code::KeyM => 'M',
        Code::KeyN => 'N',
        Code::KeyO => 'O',
        Code::KeyP => 'P',
        Code::KeyQ => 'Q',
        Code::KeyR => 'R',
        Code::KeyS => 'S',
        Code::KeyT => 'T',
        Code::KeyU => 'U',
        Code::KeyV => 'V',
        Code::KeyW => 'W',
        Code::KeyX => 'X',
        Code::KeyY => 'Y',
        Code::KeyZ => 'Z',
        Code::Digit0 => '0',
        Code::Digit1 => '1',
        Code::Digit2 => '2',
        Code::Digit3 => '3',
        Code::Digit4 => '4',
        Code::Digit5 => '5',
        Code::Digit6 => '6',
        Code::Digit7 => '7',
        Code::Digit8 => '8',
        Code::Digit9 => '9',
        _ => return None,
    };
    Some(letter)
}

fn code_to_function(code: Code) -> Option<u8> {
    let number = match code {
        Code::F1 => 1,
        Code::F2 => 2,
        Code::F3 => 3,
        Code::F4 => 4,
        Code::F5 => 5,
        Code::F6 => 6,
        Code::F7 => 7,
        Code::F8 => 8,
        Code::F9 => 9,
        Code::F10 => 10,
        Code::F11 => 11,
        Code::F12 => 12,
        Code::F13 => 13,
        Code::F14 => 14,
        Code::F15 => 15,
        Code::F16 => 16,
        Code::F17 => 17,
        Code::F18 => 18,
        Code::F19 => 19,
        Code::F20 => 20,
        Code::F21 => 21,
        Code::F22 => 22,
        Code::F23 => 23,
        Code::F24 => 24,
        _ => return None,
    };
    Some(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use voice2type_core::shortcut::Shortcut;

    #[test]
    fn default_talk_shortcut_round_trips() {
        let shortcut = Shortcut::parse("Ctrl+Alt+Space").unwrap();
        let hotkey = to_global_hotkey(shortcut).unwrap();
        let back = from_global_hotkey(hotkey);
        assert_eq!(back.canonical(), shortcut.canonical());
    }

    #[test]
    fn suggested_shortcuts_round_trip() {
        for text in [
            "Ctrl+Alt+H",
            "Ctrl+Alt+L",
            "Ctrl+Alt+Comma",
            "Ctrl+Shift+F9",
        ] {
            let shortcut = Shortcut::parse(text).unwrap();
            let hotkey = to_global_hotkey(shortcut).unwrap();
            assert_eq!(from_global_hotkey(hotkey).canonical(), shortcut.canonical());
        }
    }
}

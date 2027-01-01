use egui::{Context, Event, Key as EguiKey, Modifiers as EguiModifiers};
use voice2type_core::shortcut::{Key, Modifiers, NamedKey, Shortcut};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordInput {
    Cancel,
    Incomplete { display: String },
    Complete(Shortcut),
}

pub fn capture_chord(ctx: &Context, platform: voice2type_core::shortcut::Platform) -> ChordInput {
    let mut input_result = ChordInput::Incomplete {
        display: String::new(),
    };
    ctx.input(|input| {
        let mut pressed: Option<EguiKey> = None;
        let mut escape = false;
        for event in &input.events {
            if let Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } = event
            {
                if *key == EguiKey::Escape && !input.modifiers.any() {
                    escape = true;
                    break;
                }
                pressed = Some(*key);
                break;
            }
        }
        if escape {
            input_result = ChordInput::Cancel;
            return;
        }
        let modifiers = Modifiers {
            ctrl: input.modifiers.ctrl,
            alt: input.modifiers.alt,
            shift: input.modifiers.shift,
            super_key: matches!(platform, voice2type_core::shortcut::Platform::MacOs)
                && input.modifiers.command
                || !matches!(platform, voice2type_core::shortcut::Platform::MacOs)
                    && input.modifiers.mac_cmd,
        };
        match pressed {
            Some(egui_key) => match map_key(egui_key) {
                Some(key) => {
                    input_result = ChordInput::Complete(Shortcut { modifiers, key });
                }
                None => {
                    input_result = ChordInput::Incomplete {
                        display: chord_hint(input.modifiers, platform),
                    };
                }
            },
            None => {
                input_result = ChordInput::Incomplete {
                    display: if input.modifiers.any() {
                        chord_hint(input.modifiers, platform)
                    } else {
                        voice2type_core::i18n::t("Press the keys...").to_string()
                    },
                };
            }
        }
    });
    input_result
}

fn chord_hint(modifiers: EguiModifiers, platform: voice2type_core::shortcut::Platform) -> String {
    let hint = modifier_display(modifiers, platform);
    if hint.is_empty() {
        voice2type_core::i18n::t("Press the keys...").to_string()
    } else {
        hint
    }
}

fn modifier_display(
    modifiers: EguiModifiers,
    platform: voice2type_core::shortcut::Platform,
) -> String {
    let core = Modifiers {
        ctrl: modifiers.ctrl,
        alt: modifiers.alt,
        shift: modifiers.shift,
        super_key: matches!(platform, voice2type_core::shortcut::Platform::MacOs)
            && modifiers.command
            || !matches!(platform, voice2type_core::shortcut::Platform::MacOs) && modifiers.mac_cmd,
    };
    Shortcut {
        modifiers: core,
        key: Key::Named(NamedKey::Space),
    }
    .modifier_prefix(platform)
}

pub fn map_key(key: EguiKey) -> Option<Key> {
    let named = match key {
        EguiKey::Space => Some(NamedKey::Space),
        EguiKey::Comma => Some(NamedKey::Comma),
        EguiKey::Period => Some(NamedKey::Period),
        EguiKey::Slash => Some(NamedKey::Slash),
        EguiKey::Semicolon => Some(NamedKey::Semicolon),
        EguiKey::Quote => Some(NamedKey::Quote),
        EguiKey::OpenBracket => Some(NamedKey::BracketLeft),
        EguiKey::CloseBracket => Some(NamedKey::BracketRight),
        EguiKey::Backslash => Some(NamedKey::Backslash),
        EguiKey::Minus => Some(NamedKey::Minus),
        EguiKey::Equals => Some(NamedKey::Equal),
        EguiKey::Backtick => Some(NamedKey::Backquote),
        EguiKey::Tab => Some(NamedKey::Tab),
        EguiKey::Enter => Some(NamedKey::Enter),
        EguiKey::Backspace => Some(NamedKey::Backspace),
        EguiKey::Delete => Some(NamedKey::Delete),
        EguiKey::Insert => Some(NamedKey::Insert),
        EguiKey::Home => Some(NamedKey::Home),
        EguiKey::End => Some(NamedKey::End),
        EguiKey::PageUp => Some(NamedKey::PageUp),
        EguiKey::PageDown => Some(NamedKey::PageDown),
        EguiKey::ArrowUp => Some(NamedKey::Up),
        EguiKey::ArrowDown => Some(NamedKey::Down),
        EguiKey::ArrowLeft => Some(NamedKey::Left),
        EguiKey::ArrowRight => Some(NamedKey::Right),
        EguiKey::Escape => Some(NamedKey::Escape),
        EguiKey::PrintScreen => Some(NamedKey::PrintScreen),
        EguiKey::Pause => Some(NamedKey::Pause),
        EguiKey::CapsLock => Some(NamedKey::CapsLock),
        _ => None,
    };
    if let Some(named) = named {
        return Some(Key::Named(named));
    }
    let character = match key {
        EguiKey::A => Some('A'),
        EguiKey::B => Some('B'),
        EguiKey::C => Some('C'),
        EguiKey::D => Some('D'),
        EguiKey::E => Some('E'),
        EguiKey::F => Some('F'),
        EguiKey::G => Some('G'),
        EguiKey::H => Some('H'),
        EguiKey::I => Some('I'),
        EguiKey::J => Some('J'),
        EguiKey::K => Some('K'),
        EguiKey::L => Some('L'),
        EguiKey::M => Some('M'),
        EguiKey::N => Some('N'),
        EguiKey::O => Some('O'),
        EguiKey::P => Some('P'),
        EguiKey::Q => Some('Q'),
        EguiKey::R => Some('R'),
        EguiKey::S => Some('S'),
        EguiKey::T => Some('T'),
        EguiKey::U => Some('U'),
        EguiKey::V => Some('V'),
        EguiKey::W => Some('W'),
        EguiKey::X => Some('X'),
        EguiKey::Y => Some('Y'),
        EguiKey::Z => Some('Z'),
        EguiKey::Num0 => Some('0'),
        EguiKey::Num1 => Some('1'),
        EguiKey::Num2 => Some('2'),
        EguiKey::Num3 => Some('3'),
        EguiKey::Num4 => Some('4'),
        EguiKey::Num5 => Some('5'),
        EguiKey::Num6 => Some('6'),
        EguiKey::Num7 => Some('7'),
        EguiKey::Num8 => Some('8'),
        EguiKey::Num9 => Some('9'),
        _ => None,
    };
    if let Some(character) = character {
        return Some(Key::Character(character));
    }
    let function = match key {
        EguiKey::F1 => Some(1),
        EguiKey::F2 => Some(2),
        EguiKey::F3 => Some(3),
        EguiKey::F4 => Some(4),
        EguiKey::F5 => Some(5),
        EguiKey::F6 => Some(6),
        EguiKey::F7 => Some(7),
        EguiKey::F8 => Some(8),
        EguiKey::F9 => Some(9),
        EguiKey::F10 => Some(10),
        EguiKey::F11 => Some(11),
        EguiKey::F12 => Some(12),
        EguiKey::F13 => Some(13),
        EguiKey::F14 => Some(14),
        EguiKey::F15 => Some(15),
        EguiKey::F16 => Some(16),
        EguiKey::F17 => Some(17),
        EguiKey::F18 => Some(18),
        EguiKey::F19 => Some(19),
        EguiKey::F20 => Some(20),
        _ => None,
    };
    function.map(Key::Function)
}

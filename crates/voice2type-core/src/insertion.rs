use crate::config::{InsertionMode, PasteChord};
use crate::shortcut::Platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertionMethod {
    DirectUnicode,
    ClipboardPaste,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteShortcut {
    CtrlV,
    CtrlShiftV,
    CmdV,
}

pub fn is_ascii_latin(text: &str) -> bool {
    text.is_ascii()
}

pub fn choose_method(platform: Platform, mode: InsertionMode, text: &str) -> InsertionMethod {
    match mode {
        InsertionMode::Direct => InsertionMethod::DirectUnicode,
        InsertionMode::Clipboard => InsertionMethod::ClipboardPaste,
        InsertionMode::Auto => match platform {
            Platform::Windows | Platform::MacOs if is_ascii_latin(text) => {
                InsertionMethod::DirectUnicode
            }
            _ => InsertionMethod::ClipboardPaste,
        },
    }
}

pub fn is_known_terminal(wm_class: &str, app_id: &str, exe_name: &str) -> bool {
    let values = [wm_class, app_id, exe_name]
        .into_iter()
        .map(|value| value.to_ascii_lowercase());
    values.into_iter().any(|value| {
        [
            "xterm",
            "uxterm",
            "konsole",
            "gnome-terminal",
            "gnome-terminal-server",
            "org.gnome.console",
            "gnome-console",
            "kgx",
            "alacritty",
            "kitty",
            "wezterm",
            "org.wezfurlong.wezterm",
            "foot",
            "terminator",
            "tilix",
            "xfce4-terminal",
            "lxterminal",
            "sakura",
            "rio",
            "contour",
        ]
        .iter()
        .any(|terminal| value == *terminal || value.ends_with(&format!(".{terminal}")))
    })
}

pub fn paste_shortcut(
    platform: Platform,
    configured: PasteChord,
    terminal_detected: bool,
) -> PasteShortcut {
    match configured {
        PasteChord::CtrlV => PasteShortcut::CtrlV,
        PasteChord::CtrlShiftV => PasteShortcut::CtrlShiftV,
        PasteChord::Auto => match platform {
            Platform::MacOs => PasteShortcut::CmdV,
            Platform::Windows => PasteShortcut::CtrlV,
            Platform::Linux if terminal_detected => PasteShortcut::CtrlShiftV,
            Platform::Linux => PasteShortcut::CtrlV,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_uses_direct_for_ascii_on_windows_and_macos() {
        assert_eq!(
            choose_method(Platform::Windows, InsertionMode::Auto, "Hello world."),
            InsertionMethod::DirectUnicode
        );
        assert_eq!(
            choose_method(Platform::MacOs, InsertionMode::Auto, "ASCII 123"),
            InsertionMethod::DirectUnicode
        );
    }

    #[test]
    fn auto_uses_clipboard_for_non_ascii_everywhere() {
        let bengali = "ক্ষুদ্র জ্ঞান বাংলাদেশ।";
        for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
            assert_eq!(
                choose_method(platform, InsertionMode::Auto, bengali),
                InsertionMethod::ClipboardPaste
            );
        }
        assert_eq!(
            choose_method(Platform::Windows, InsertionMode::Auto, "café"),
            InsertionMethod::ClipboardPaste
        );
    }

    #[test]
    fn auto_uses_clipboard_for_all_text_on_linux() {
        assert_eq!(
            choose_method(Platform::Linux, InsertionMode::Auto, "plain ascii"),
            InsertionMethod::ClipboardPaste
        );
    }

    #[test]
    fn explicit_mode_overrides_auto_table() {
        assert_eq!(
            choose_method(Platform::Linux, InsertionMode::Direct, "abc"),
            InsertionMethod::DirectUnicode
        );
        assert_eq!(
            choose_method(Platform::Windows, InsertionMode::Clipboard, "abc"),
            InsertionMethod::ClipboardPaste
        );
    }

    #[test]
    fn terminal_paste_chords_follow_platform() {
        assert_eq!(
            paste_shortcut(Platform::Windows, PasteChord::Auto, true),
            PasteShortcut::CtrlV
        );
        assert_eq!(
            paste_shortcut(Platform::MacOs, PasteChord::Auto, true),
            PasteShortcut::CmdV
        );
        assert_eq!(
            paste_shortcut(Platform::Linux, PasteChord::Auto, true),
            PasteShortcut::CtrlShiftV
        );
        assert_eq!(
            paste_shortcut(Platform::Linux, PasteChord::Auto, false),
            PasteShortcut::CtrlV
        );
        assert_eq!(
            paste_shortcut(Platform::Linux, PasteChord::CtrlV, true),
            PasteShortcut::CtrlV
        );
        assert_eq!(
            paste_shortcut(Platform::Windows, PasteChord::CtrlShiftV, false),
            PasteShortcut::CtrlShiftV
        );
    }

    #[test]
    fn terminal_detection_handles_common_classes_and_reverse_dns() {
        assert!(is_known_terminal("Gnome-terminal", "", ""));
        assert!(is_known_terminal("", "org.wezfurlong.wezterm", ""));
        assert!(is_known_terminal("", "", "xterm"));
        assert!(is_known_terminal("", "org.gnome.Console", "kgx"));
        assert!(!is_known_terminal("firefox", "", "firefox"));
        assert!(!is_known_terminal("notepad", "", "notepad.exe"));
    }
}

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl Modifiers {
    pub const fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.super_key
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Character(char),
    Function(u8),
    Named(NamedKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NamedKey {
    Space,
    Comma,
    Period,
    Slash,
    Semicolon,
    Quote,
    BracketLeft,
    BracketRight,
    Backslash,
    Minus,
    Equal,
    Backquote,
    Tab,
    Enter,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Escape,
    PrintScreen,
    Pause,
    Menu,
    CapsLock,
}

impl NamedKey {
    pub const fn canonical(self) -> &'static str {
        match self {
            Self::Space => "Space",
            Self::Comma => "Comma",
            Self::Period => "Period",
            Self::Slash => "Slash",
            Self::Semicolon => "Semicolon",
            Self::Quote => "Quote",
            Self::BracketLeft => "BracketLeft",
            Self::BracketRight => "BracketRight",
            Self::Backslash => "Backslash",
            Self::Minus => "Minus",
            Self::Equal => "Equal",
            Self::Backquote => "Backquote",
            Self::Tab => "Tab",
            Self::Enter => "Enter",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::Insert => "Insert",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Escape => "Escape",
            Self::PrintScreen => "PrintScreen",
            Self::Pause => "Pause",
            Self::Menu => "Menu",
            Self::CapsLock => "CapsLock",
        }
    }

    pub fn parse(token: &str) -> Option<Self> {
        let normalized = token.to_ascii_lowercase();
        let value = match normalized.as_str() {
            "space" | "spacebar" => Self::Space,
            "comma" => Self::Comma,
            "period" | "dot" => Self::Period,
            "slash" => Self::Slash,
            "semicolon" => Self::Semicolon,
            "quote" | "apostrophe" => Self::Quote,
            "bracketleft" | "leftbracket" | "[" => Self::BracketLeft,
            "bracketright" | "rightbracket" | "]" => Self::BracketRight,
            "backslash" | "\\" => Self::Backslash,
            "minus" | "-" => Self::Minus,
            "equal" | "equals" | "=" => Self::Equal,
            "backquote" | "grave" | "`" => Self::Backquote,
            "tab" => Self::Tab,
            "enter" | "return" => Self::Enter,
            "backspace" => Self::Backspace,
            "delete" | "del" => Self::Delete,
            "insert" | "ins" => Self::Insert,
            "home" => Self::Home,
            "end" => Self::End,
            "pageup" | "pgup" => Self::PageUp,
            "pagedown" | "pgdn" => Self::PageDown,
            "up" | "arrowup" => Self::Up,
            "down" | "arrowdown" => Self::Down,
            "left" | "arrowleft" => Self::Left,
            "right" | "arrowright" => Self::Right,
            "escape" | "esc" => Self::Escape,
            "printscreen" | "prtsc" => Self::PrintScreen,
            "pause" => Self::Pause,
            "menu" | "contextmenu" => Self::Menu,
            "capslock" | "caps" => Self::CapsLock,
            _ => return None,
        };
        Some(value)
    }
}

impl Key {
    pub fn parse(token: &str) -> Option<Self> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(named) = NamedKey::parse(trimmed) {
            return Some(Self::Named(named));
        }
        let upper = trimmed.to_ascii_uppercase();
        if let Some(rest) = upper.strip_prefix('F')
            && let Ok(number) = rest.parse::<u8>()
            && (1..=24).contains(&number)
            && rest == number.to_string()
        {
            return Some(Self::Function(number));
        }
        if trimmed.chars().count() == 1 {
            let ch = trimmed.chars().next().unwrap();
            if ch.is_ascii_alphanumeric() {
                return Some(Self::Character(ch.to_ascii_uppercase()));
            }
        }
        None
    }

    pub fn canonical_name(self) -> String {
        match self {
            Self::Character(ch) => ch.to_string(),
            Self::Function(number) => format!("F{number}"),
            Self::Named(named) => named.canonical().to_string(),
        }
    }

    pub const fn is_function(self) -> bool {
        matches!(self, Self::Function(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Shortcut {
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut modifiers = Modifiers::default();
        let mut key: Option<Key> = None;
        for token in trimmed
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => {
                    if modifiers.ctrl {
                        return None;
                    }
                    modifiers.ctrl = true;
                }
                "alt" | "option" | "opt" => {
                    if modifiers.alt {
                        return None;
                    }
                    modifiers.alt = true;
                }
                "shift" => {
                    if modifiers.shift {
                        return None;
                    }
                    modifiers.shift = true;
                }
                "super" | "win" | "meta" | "cmd" | "command" => {
                    if modifiers.super_key {
                        return None;
                    }
                    modifiers.super_key = true;
                }
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(Key::parse(token)?);
                }
            }
        }
        let key = key?;
        Some(Self { modifiers, key })
    }

    pub fn canonical(self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if self.modifiers.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers.alt {
            parts.push("Alt".to_string());
        }
        if self.modifiers.shift {
            parts.push("Shift".to_string());
        }
        if self.modifiers.super_key {
            parts.push("Super".to_string());
        }
        parts.push(self.key.canonical_name());
        parts.join("+")
    }

    pub fn display(self, platform: Platform) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if self.modifiers.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers.alt {
            parts.push(if platform == Platform::MacOs {
                "Option".to_string()
            } else {
                "Alt".to_string()
            });
        }
        if self.modifiers.shift {
            parts.push("Shift".to_string());
        }
        if self.modifiers.super_key {
            parts.push(match platform {
                Platform::MacOs => "Cmd".to_string(),
                Platform::Windows => "Win".to_string(),
                Platform::Linux => "Super".to_string(),
            });
        }
        parts.push(self.key.canonical_name());
        parts.join("+")
    }

    pub fn modifier_prefix(self, platform: Platform) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(4);
        if self.modifiers.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers.alt {
            parts.push(if platform == Platform::MacOs {
                "Option".to_string()
            } else {
                "Alt".to_string()
            });
        }
        if self.modifiers.shift {
            parts.push("Shift".to_string());
        }
        if self.modifiers.super_key {
            parts.push(match platform {
                Platform::MacOs => "Cmd".to_string(),
                Platform::Windows => "Win".to_string(),
                Platform::Linux => "Super".to_string(),
            });
        }
        if parts.is_empty() {
            return String::new();
        }
        format!("{} + ...", parts.join("+"))
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutError {
    InvalidChord,
    ModifierOnly,
    NeedsModifier,
    Reserved(String),
    Conflict(String),
    DuplicateAction,
}

impl ShortcutError {
    pub fn message(&self) -> String {
        match self {
            Self::InvalidChord => crate::i18n::t("That is not a valid shortcut.").to_string(),
            Self::ModifierOnly => {
                crate::i18n::t("A shortcut needs a non-modifier key.").to_string()
            }
            Self::NeedsModifier => {
                crate::i18n::t("A shortcut needs Ctrl, Alt, Shift, Command or Super.").to_string()
            }
            Self::Reserved(reason) => {
                crate::i18n::tf("Reserved by the system: {reason}", &[("reason", reason)])
            }
            Self::Conflict(chord) => crate::i18n::tf(
                "{chord} is already used by another app or reserved by the system",
                &[("chord", chord)],
            ),
            Self::DuplicateAction => {
                crate::i18n::t("That shortcut is already assigned to another Voice2Type action.")
                    .to_string()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    Talk,
    PauseResume,
    ToggleMic,
    SwitchLanguage,
    OpenSettings,
}

impl ShortcutAction {
    pub const ALL: [ShortcutAction; 5] = [
        ShortcutAction::Talk,
        ShortcutAction::PauseResume,
        ShortcutAction::ToggleMic,
        ShortcutAction::SwitchLanguage,
        ShortcutAction::OpenSettings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Talk => crate::i18n::t("Talk"),
            Self::PauseResume => crate::i18n::t("Pause/Resume continuous listening"),
            Self::ToggleMic => crate::i18n::t("Show/Hide microphone"),
            Self::SwitchLanguage => crate::i18n::t("Switch language"),
            Self::OpenSettings => crate::i18n::t("Open settings"),
        }
    }

    pub const fn config_field(self) -> &'static str {
        match self {
            Self::Talk => "talk_shortcut",
            Self::PauseResume => "pause_shortcut",
            Self::ToggleMic => "toggle_mic_shortcut",
            Self::SwitchLanguage => "switch_language_shortcut",
            Self::OpenSettings => "open_settings_shortcut",
        }
    }

    pub fn default_shortcut(self) -> Option<Shortcut> {
        match self {
            Self::Talk => Shortcut::parse("Ctrl+Alt+Space"),
            Self::PauseResume => Shortcut::parse("Ctrl+Alt+P"),
            Self::SwitchLanguage => Shortcut::parse("Ctrl+Alt+L"),
            Self::ToggleMic | Self::OpenSettings => None,
        }
    }

    pub fn suggested_shortcut(self) -> Option<Shortcut> {
        match self {
            Self::ToggleMic => Shortcut::parse("Ctrl+Alt+H"),
            Self::SwitchLanguage => Shortcut::parse("Ctrl+Alt+L"),
            Self::OpenSettings => Shortcut::parse("Ctrl+Alt+Comma"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortcutBinding {
    pub enabled: bool,
    pub shortcut: Option<Shortcut>,
}

impl ShortcutBinding {
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            shortcut: None,
        }
    }

    pub const fn enabled(shortcut: Shortcut) -> Self {
        Self {
            enabled: true,
            shortcut: Some(shortcut),
        }
    }

    pub fn active_shortcut(self) -> Option<Shortcut> {
        if self.enabled { self.shortcut } else { None }
    }
}

pub fn default_bindings() -> [ShortcutBinding; 5] {
    [
        ShortcutBinding::enabled(Shortcut::parse("Ctrl+Alt+Space").unwrap()),
        ShortcutBinding::enabled(Shortcut::parse("Ctrl+Alt+P").unwrap()),
        ShortcutBinding::disabled(),
        ShortcutBinding::enabled(Shortcut::parse("Ctrl+Alt+L").unwrap()),
        ShortcutBinding::disabled(),
    ]
}

pub fn validate_candidate(
    candidate: Shortcut,
    platform: Platform,
    other_active: Option<Shortcut>,
) -> Result<(), ShortcutError> {
    if candidate.key.is_function() {
        if platform == Platform::Windows && candidate.key == Key::Function(12) {
            return Err(ShortcutError::Reserved(
                "F12 is reserved by Windows".to_string(),
            ));
        }
    } else if !candidate.modifiers.any() {
        return Err(ShortcutError::NeedsModifier);
    }
    if platform == Platform::Windows && candidate.modifiers.super_key {
        return Err(ShortcutError::Reserved(
            "Windows-key combinations are reserved by Windows, including Win+H voice typing"
                .to_string(),
        ));
    }
    if platform == Platform::MacOs && candidate.modifiers.super_key {
        let reserved = match candidate.key {
            Key::Named(NamedKey::Space) => Some("Cmd+Space opens Spotlight"),
            Key::Named(NamedKey::Tab) => Some("Cmd+Tab switches applications"),
            Key::Character('H') => Some("Cmd+H hides the current application"),
            Key::Character('Q') => Some("Cmd+Q quits the current application"),
            _ => None,
        };
        if let Some(reason) = reserved {
            return Err(ShortcutError::Reserved(reason.to_string()));
        }
    }
    if let Some(other) = other_active
        && other == candidate
    {
        return Err(ShortcutError::DuplicateAction);
    }
    Ok(())
}

pub fn render_binding(binding: ShortcutBinding, platform: Platform) -> String {
    match binding {
        ShortcutBinding {
            enabled: true,
            shortcut: Some(shortcut),
        } => shortcut.display(platform),
        _ => "Disabled - Record".to_string(),
    }
}

pub fn parse_config_binding(value: &str, platform: Platform) -> Option<Shortcut> {
    let candidate = Shortcut::parse(value)?;
    validate_candidate(candidate, platform, None).ok()?;
    Some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_canonicalises_default_chords() {
        let shortcut = Shortcut::parse("alt + ctrl + space").unwrap();
        assert_eq!(shortcut.canonical(), "Ctrl+Alt+Space");
        assert_eq!(shortcut.display(Platform::Windows), "Ctrl+Alt+Space");
        assert_eq!(shortcut.display(Platform::MacOs), "Ctrl+Option+Space");
        assert_eq!(shortcut.display(Platform::Linux), "Ctrl+Alt+Space");
    }

    #[test]
    fn super_alias_rendering_is_platform_specific() {
        let shortcut = Shortcut::parse("Super+L").unwrap();
        assert_eq!(shortcut.canonical(), "Super+L");
        assert_eq!(shortcut.display(Platform::Windows), "Win+L");
        assert_eq!(shortcut.display(Platform::MacOs), "Cmd+L");
        assert_eq!(shortcut.display(Platform::Linux), "Super+L");
    }

    #[test]
    fn rejects_modifier_only_and_plain_letters() {
        assert_eq!(Shortcut::parse("Ctrl+Alt+Shift"), None);
        let plain = Shortcut::parse("A").unwrap();
        assert_eq!(
            validate_candidate(plain, Platform::Linux, None),
            Err(ShortcutError::NeedsModifier)
        );
        let modified = Shortcut::parse("Ctrl+A").unwrap();
        assert_eq!(validate_candidate(modified, Platform::Linux, None), Ok(()));
    }

    #[test]
    fn function_keys_standalone_except_f12_on_windows() {
        let f8 = Shortcut::parse("F8").unwrap();
        assert_eq!(validate_candidate(f8, Platform::Windows, None), Ok(()));
        assert_eq!(validate_candidate(f8, Platform::MacOs, None), Ok(()));
        let f12 = Shortcut::parse("F12").unwrap();
        assert!(matches!(
            validate_candidate(f12, Platform::Windows, None),
            Err(ShortcutError::Reserved(_))
        ));
        assert_eq!(validate_candidate(f12, Platform::Linux, None), Ok(()));
        assert_eq!(Shortcut::parse("F25"), None);
        assert_eq!(Shortcut::parse("F01"), None);
    }

    #[test]
    fn windows_key_chords_are_reserved_on_windows() {
        let chord = Shortcut::parse("Super+H").unwrap();
        assert!(matches!(
            validate_candidate(chord, Platform::Windows, None),
            Err(ShortcutError::Reserved(_))
        ));
        assert_eq!(validate_candidate(chord, Platform::Linux, None), Ok(()));
        assert!(matches!(
            validate_candidate(chord, Platform::MacOs, None),
            Err(ShortcutError::Reserved(_))
        ));
    }

    #[test]
    fn macos_system_chords_are_reserved() {
        for chord in ["Super+Space", "Super+Tab", "Super+H", "Super+Q"] {
            let parsed = Shortcut::parse(chord).unwrap();
            assert!(matches!(
                validate_candidate(parsed, Platform::MacOs, None),
                Err(ShortcutError::Reserved(_))
            ));
        }
        let allowed = Shortcut::parse("Super+L").unwrap();
        assert_eq!(validate_candidate(allowed, Platform::MacOs, None), Ok(()));
    }

    #[test]
    fn duplicate_action_is_rejected() {
        let chord = Shortcut::parse("Ctrl+Alt+P").unwrap();
        assert_eq!(
            validate_candidate(chord, Platform::Windows, Some(chord)),
            Err(ShortcutError::DuplicateAction)
        );
    }

    #[test]
    fn reset_defaults_match_specification() {
        let bindings = default_bindings();
        assert_eq!(
            bindings[0].active_shortcut().unwrap().canonical(),
            "Ctrl+Alt+Space"
        );
        assert_eq!(
            bindings[1].active_shortcut().unwrap().canonical(),
            "Ctrl+Alt+P"
        );
        assert!(!bindings[2].enabled);
        assert_eq!(
            bindings[3].active_shortcut().unwrap().canonical(),
            "Ctrl+Alt+L"
        );
        assert!(!bindings[4].enabled);
        assert_eq!(
            ShortcutAction::ToggleMic
                .suggested_shortcut()
                .unwrap()
                .canonical(),
            "Ctrl+Alt+H"
        );
        assert_eq!(
            ShortcutAction::SwitchLanguage
                .suggested_shortcut()
                .unwrap()
                .canonical(),
            "Ctrl+Alt+L"
        );
        assert_eq!(
            ShortcutAction::OpenSettings
                .suggested_shortcut()
                .unwrap()
                .canonical(),
            "Ctrl+Alt+Comma"
        );
    }

    #[test]
    fn render_binding_uses_platform_names() {
        let binding = ShortcutBinding::enabled(Shortcut::parse("Super+Space").unwrap());
        assert_eq!(render_binding(binding, Platform::MacOs), "Cmd+Space");
        assert_eq!(
            render_binding(ShortcutBinding::disabled(), Platform::Windows),
            "Disabled - Record"
        );
    }

    #[test]
    fn invalid_syntax_is_rejected() {
        assert_eq!(Shortcut::parse(""), None);
        assert_eq!(Shortcut::parse("Ctrl+Alt"), None);
        assert_eq!(Shortcut::parse("Ctrl+A+B"), None);
        assert_eq!(Shortcut::parse("Ctrl+Ctrl+A"), None);
        assert_eq!(Shortcut::parse("Ctrl+NotAKey"), None);
    }
}

use std::fmt;
use std::str::FromStr;

pub const MAX_IPC_MESSAGE_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IpcCommand {
    OpenSettings,
    Talk,
    TogglePauseContinuous,
    ToggleMicVisibility,
    NextLanguage,
    Quit,
    Ping,
}

impl IpcCommand {
    pub const ALL: [IpcCommand; 7] = [
        IpcCommand::OpenSettings,
        IpcCommand::Talk,
        IpcCommand::TogglePauseContinuous,
        IpcCommand::ToggleMicVisibility,
        IpcCommand::NextLanguage,
        IpcCommand::Quit,
        IpcCommand::Ping,
    ];

    pub const fn to_wire(self) -> &'static str {
        match self {
            Self::OpenSettings => "OpenSettings",
            Self::Talk => "Talk",
            Self::TogglePauseContinuous => "TogglePauseContinuous",
            Self::ToggleMicVisibility => "ToggleMicVisibility",
            Self::NextLanguage => "NextLanguage",
            Self::Quit => "Quit",
            Self::Ping => "Ping",
        }
    }

    pub fn from_wire(input: &str) -> Option<Self> {
        match input {
            "OpenSettings" => Some(Self::OpenSettings),
            "Talk" => Some(Self::Talk),
            "TogglePauseContinuous" => Some(Self::TogglePauseContinuous),
            "ToggleMicVisibility" => Some(Self::ToggleMicVisibility),
            "NextLanguage" => Some(Self::NextLanguage),
            "Quit" => Some(Self::Quit),
            "Ping" => Some(Self::Ping),
            _ => None,
        }
    }

    pub fn from_cli_action(input: &str) -> Option<Self> {
        match input {
            "talk" => Some(Self::Talk),
            "pause" => Some(Self::TogglePauseContinuous),
            "toggle-mic" => Some(Self::ToggleMicVisibility),
            "next-language" => Some(Self::NextLanguage),
            "settings" => Some(Self::OpenSettings),
            _ => None,
        }
    }

    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, IpcError> {
        if bytes.is_empty() {
            return Err(IpcError::Empty);
        }
        if bytes.len() > MAX_IPC_MESSAGE_BYTES {
            return Err(IpcError::TooLong);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| IpcError::NotUtf8)?;
        let text = text
            .strip_suffix("\r\n")
            .or_else(|| text.strip_suffix('\n'))
            .unwrap_or(text);
        Self::from_wire(text).ok_or(IpcError::UnknownCommand)
    }
}

impl fmt::Display for IpcCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.to_wire())
    }
}

impl FromStr for IpcCommand {
    type Err = IpcError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_wire(value.trim()).ok_or(IpcError::UnknownCommand)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcError {
    Empty,
    TooLong,
    NotUtf8,
    UnknownCommand,
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty IPC command"),
            Self::TooLong => f.write_str("IPC command is too long"),
            Self::NotUtf8 => f.write_str("IPC command is not UTF-8"),
            Self::UnknownCommand => f.write_str("unknown IPC command"),
        }
    }
}

impl std::error::Error for IpcError {}

pub fn encode_command(command: IpcCommand) -> &'static [u8] {
    match command {
        IpcCommand::OpenSettings => b"OpenSettings",
        IpcCommand::Talk => b"Talk",
        IpcCommand::TogglePauseContinuous => b"TogglePauseContinuous",
        IpcCommand::ToggleMicVisibility => b"ToggleMicVisibility",
        IpcCommand::NextLanguage => b"NextLanguage",
        IpcCommand::Quit => b"Quit",
        IpcCommand::Ping => b"Ping",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_roundtrips_over_wire() {
        for command in IpcCommand::ALL {
            assert_eq!(IpcCommand::from_wire(command.to_wire()), Some(command));
            assert_eq!(
                IpcCommand::parse_bytes(command.to_wire().as_bytes()),
                Ok(command)
            );
            let mut with_newline = command.to_wire().as_bytes().to_vec();
            with_newline.push(b'\n');
            assert_eq!(IpcCommand::parse_bytes(&with_newline), Ok(command));
        }
    }

    #[test]
    fn cli_action_names_map_to_fixed_commands() {
        assert_eq!(IpcCommand::from_cli_action("talk"), Some(IpcCommand::Talk));
        assert_eq!(
            IpcCommand::from_cli_action("pause"),
            Some(IpcCommand::TogglePauseContinuous)
        );
        assert_eq!(
            IpcCommand::from_cli_action("toggle-mic"),
            Some(IpcCommand::ToggleMicVisibility)
        );
        assert_eq!(
            IpcCommand::from_cli_action("next-language"),
            Some(IpcCommand::NextLanguage)
        );
        assert_eq!(
            IpcCommand::from_cli_action("settings"),
            Some(IpcCommand::OpenSettings)
        );
        assert_eq!(IpcCommand::from_cli_action("quit"), None);
    }

    #[test]
    fn arbitrary_text_is_rejected() {
        assert_eq!(
            IpcCommand::parse_bytes(b"Hello world"),
            Err(IpcError::UnknownCommand)
        );
        assert_eq!(
            IpcCommand::parse_bytes("Talk\nQuit".as_bytes()),
            Err(IpcError::UnknownCommand)
        );
        assert_eq!(
            IpcCommand::parse_bytes(b"Talk "),
            Err(IpcError::UnknownCommand)
        );
        assert_eq!(
            IpcCommand::parse_bytes(b"talk"),
            Err(IpcError::UnknownCommand)
        );
    }

    #[test]
    fn malformed_and_oversized_messages_are_rejected() {
        assert_eq!(IpcCommand::parse_bytes(b""), Err(IpcError::Empty));
        assert_eq!(
            IpcCommand::parse_bytes(&[0xff, 0xfe]),
            Err(IpcError::NotUtf8)
        );
        let oversized = vec![b'A'; MAX_IPC_MESSAGE_BYTES + 1];
        assert_eq!(IpcCommand::parse_bytes(&oversized), Err(IpcError::TooLong));
    }

    #[test]
    fn encoded_bytes_match_wire_names() {
        for command in IpcCommand::ALL {
            assert_eq!(encode_command(command), command.to_wire().as_bytes());
        }
    }

    #[test]
    fn from_str_trims_outer_whitespace() {
        assert_eq!("Ping\n".parse::<IpcCommand>(), Ok(IpcCommand::Ping));
        assert!("Nope".parse::<IpcCommand>().is_err());
    }
}

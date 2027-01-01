use voice2type_core::ipc::IpcCommand;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    Run { autostart: bool },
    Forward(IpcCommand),
    Settings,
    Quit,
    Version,
    Diagnose,
    AutostartStatus,
    Help,
    Error(String),
}

pub fn parse_args(args: &[String]) -> CliCommand {
    if args.is_empty() {
        return CliCommand::Run { autostart: false };
    }
    match args[0].as_str() {
        "--autostart" => CliCommand::Run { autostart: true },
        "--action" => match args
            .get(1)
            .and_then(|value| IpcCommand::from_cli_action(value))
        {
            Some(command) => CliCommand::Forward(command),
            None => CliCommand::Error(format!(
                "unknown action {:?}; expected talk, pause, toggle-mic, next-language or settings",
                args.get(1).map(String::as_str).unwrap_or("")
            )),
        },
        "--trigger" => CliCommand::Forward(IpcCommand::Talk),
        "--settings" => CliCommand::Settings,
        "--quit" => CliCommand::Quit,
        "--version" | "-V" => CliCommand::Version,
        "--diagnose" => CliCommand::Diagnose,
        "--autostart-status" => CliCommand::AutostartStatus,
        "--help" | "-h" => CliCommand::Help,
        other => CliCommand::Error(format!("unknown argument {other:?}")),
    }
}

pub fn help_text() -> String {
    [
        "Voice2Type",
        "",
        "Usage: voice2type [option]",
        "",
        "  (no arguments)        Start Voice2Type, or open Settings if it is already running",
        "  --autostart           Start quietly for login autostart",
        "  --action <action>     Forward a fixed action to the running instance:",
        "                        talk, pause, toggle-mic, next-language, settings",
        "  --trigger             Alias for --action talk",
        "  --settings            Open Settings in the running instance",
        "  --quit                Ask the running instance to quit",
        "  --version             Print the version",
        "  --diagnose            Print local diagnostics without transcripts",
        "  --autostart-status    Show whether Voice2Type starts when you sign in",
        "  --help                Show this help",
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn no_arguments_starts_resident() {
        assert_eq!(parse_args(&[]), CliCommand::Run { autostart: false });
    }

    #[test]
    fn autostart_flag_is_recognized() {
        assert_eq!(
            parse_args(&args(&["--autostart"])),
            CliCommand::Run { autostart: true }
        );
    }

    #[test]
    fn fixed_actions_forward_commands() {
        assert_eq!(
            parse_args(&args(&["--action", "talk"])),
            CliCommand::Forward(IpcCommand::Talk)
        );
        assert_eq!(
            parse_args(&args(&["--action", "pause"])),
            CliCommand::Forward(IpcCommand::TogglePauseContinuous)
        );
        assert_eq!(
            parse_args(&args(&["--action", "toggle-mic"])),
            CliCommand::Forward(IpcCommand::ToggleMicVisibility)
        );
        assert_eq!(
            parse_args(&args(&["--action", "next-language"])),
            CliCommand::Forward(IpcCommand::NextLanguage)
        );
        assert_eq!(
            parse_args(&args(&["--action", "settings"])),
            CliCommand::Forward(IpcCommand::OpenSettings)
        );
        assert_eq!(
            parse_args(&args(&["--trigger"])),
            CliCommand::Forward(IpcCommand::Talk)
        );
        assert_eq!(parse_args(&args(&["--settings"])), CliCommand::Settings);
        assert_eq!(parse_args(&args(&["--quit"])), CliCommand::Quit);
    }

    #[test]
    fn invalid_arguments_are_reported() {
        assert!(matches!(
            parse_args(&args(&["--action", "quit-hack"])),
            CliCommand::Error(_)
        ));
        assert!(matches!(
            parse_args(&args(&["--action"])),
            CliCommand::Error(_)
        ));
        assert!(matches!(
            parse_args(&args(&["--bogus"])),
            CliCommand::Error(_)
        ));
    }

    #[test]
    fn informational_flags_parse() {
        assert_eq!(parse_args(&args(&["--version"])), CliCommand::Version);
        assert_eq!(parse_args(&args(&["--diagnose"])), CliCommand::Diagnose);
        assert_eq!(
            parse_args(&args(&["--autostart-status"])),
            CliCommand::AutostartStatus
        );
        assert_eq!(parse_args(&args(&["--help"])), CliCommand::Help);
    }
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod asr_worker;
mod audio;
mod cli;
mod config_saver;
mod controller;
mod download_worker;
mod injector;
mod instance;
mod logging;
mod paths;
mod tray;
mod ui_host;

use std::process::ExitCode;

use eframe::egui;
use voice2type_asr::store::ModelStore;
use voice2type_core::config;
use voice2type_core::ipc::IpcCommand;
use voice2type_core::shortcut::Platform;
use voice2type_platform::Autostart;
use voice2type_ui::IconImage;

use crate::cli::CliCommand;
use crate::controller::StartError;
use crate::paths::AppPaths;
use crate::ui_host::UiHost;

const APP_ID: &str = "dev.voice2type.app";
const INITIAL_TITLE: &str = "Voice2Type";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = cli::parse_args(&args);
    let paths = AppPaths::discover();
    let platform = Platform::current();
    match command {
        CliCommand::Version => {
            attach_parent_console();
            println!("Voice2Type {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        CliCommand::Help => {
            attach_parent_console();
            println!("{}", cli::help_text());
            ExitCode::SUCCESS
        }
        CliCommand::Error(message) => {
            attach_parent_console();
            eprintln!("{message}");
            eprintln!();
            eprintln!("{}", cli::help_text());
            ExitCode::from(2)
        }
        CliCommand::Diagnose => {
            attach_parent_console();
            print_diagnostics(&paths, platform);
            ExitCode::SUCCESS
        }
        CliCommand::AutostartStatus => {
            attach_parent_console();
            print_autostart_status();
            ExitCode::SUCCESS
        }
        CliCommand::Quit => handle_quit(&paths),
        CliCommand::Settings => handle_forward(&paths, platform, IpcCommand::OpenSettings),
        CliCommand::Forward(command) => handle_forward(&paths, platform, command),
        CliCommand::Run { autostart } => handle_run(&paths, platform, autostart),
    }
}

fn handle_quit(paths: &AppPaths) -> ExitCode {
    if instance::send_command(&paths.ipc_name, IpcCommand::Quit).is_ok() {
        return ExitCode::SUCCESS;
    }
    match instance::acquire_lock(&paths.lock_file) {
        Ok(None) => match instance::forward_with_retries(&paths.ipc_name, IpcCommand::Quit) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report_failure(&error),
        },
        Ok(Some(lock)) => {
            drop(lock);
            ExitCode::SUCCESS
        }
        Err(error) => report_failure(&error),
    }
}

fn handle_forward(paths: &AppPaths, platform: Platform, command: IpcCommand) -> ExitCode {
    if instance::send_command(&paths.ipc_name, command).is_ok() {
        return ExitCode::SUCCESS;
    }
    match instance::acquire_lock(&paths.lock_file) {
        Ok(None) => match instance::forward_with_retries(&paths.ipc_name, command) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report_failure(&error),
        },
        Ok(Some(lock)) => {
            drop(lock);
            if command == IpcCommand::Quit {
                return ExitCode::SUCCESS;
            }
            launch(paths.clone(), platform, Some(command), false)
        }
        Err(error) => report_failure(&error),
    }
}

fn handle_run(paths: &AppPaths, platform: Platform, autostart: bool) -> ExitCode {
    if !autostart && instance::send_command(&paths.ipc_name, IpcCommand::OpenSettings).is_ok() {
        return ExitCode::SUCCESS;
    }
    match instance::acquire_lock(&paths.lock_file) {
        Ok(None) => {
            if autostart {
                return ExitCode::SUCCESS;
            }
            match instance::forward_with_retries(&paths.ipc_name, IpcCommand::OpenSettings) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => report_failure(&error),
            }
        }
        Ok(Some(lock)) => {
            drop(lock);
            launch(paths.clone(), platform, None, autostart)
        }
        Err(error) => {
            if autostart {
                ExitCode::from(1)
            } else {
                report_failure(&error)
            }
        }
    }
}

fn launch(
    paths: AppPaths,
    platform: Platform,
    pending_command: Option<IpcCommand>,
    autostart: bool,
) -> ExitCode {
    voice2type_platform::enable_per_monitor_dpi_awareness();
    logging::init(paths.log_file.clone());
    let outcome = config::load_from(&paths.config_file, platform);
    if let Some(warning) = outcome.warning.as_ref() {
        logging::warn(warning.clone());
    }
    let startup_warning = outcome.warning;
    let config = outcome.config;
    voice2type_core::i18n::set_ui_language(&config.interface_language);
    let onboarding_visible = !config.onboarding_complete;
    let title = if onboarding_visible {
        voice2type_core::i18n::t("Voice2Type Setup")
    } else {
        voice2type_core::i18n::t("Voice2Type Settings")
    };
    let (size, min_size) = if onboarding_visible {
        (egui::vec2(560.0, 700.0), egui::vec2(520.0, 580.0))
    } else {
        (egui::vec2(780.0, 620.0), egui::vec2(680.0, 520.0))
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id(APP_ID)
        .with_icon(icon_data(voice2type_ui::app_icon(64)))
        .with_inner_size(size)
        .with_min_inner_size(min_size)
        .with_visible(onboarding_visible)
        .with_resizable(true);
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let result = eframe::run_native(
        INITIAL_TITLE,
        options,
        Box::new(move |cc| {
            let host = UiHost::new(
                cc,
                paths,
                config,
                platform,
                pending_command,
                autostart,
                startup_warning,
            )?;
            Ok(Box::new(host))
        }),
    );
    config_saver::flush();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(eframe::Error::AppCreation(error)) => match error.downcast_ref::<StartError>() {
            Some(StartError::AlreadyRunning) => {
                if autostart {
                    return ExitCode::SUCCESS;
                }
                let paths = AppPaths::discover();
                match instance::forward_with_retries(&paths.ipc_name, IpcCommand::OpenSettings) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(message) => report_failure(&message),
                }
            }
            Some(StartError::Failed(message)) => {
                logging::error(message.clone());
                report_failure(message)
            }
            None => {
                let message = format!("Could not start Voice2Type: {error}");
                logging::error(message.clone());
                report_failure(&message)
            }
        },
        Err(error) => {
            let message = format!("Could not start the user interface: {error}");
            logging::error(message.clone());
            report_failure(&message)
        }
    }
}

fn icon_data(image: IconImage) -> egui::IconData {
    egui::IconData {
        rgba: image.rgba,
        width: image.width,
        height: image.height,
    }
}

fn attach_parent_console() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

fn report_failure(message: &str) -> ExitCode {
    attach_parent_console();
    eprintln!("{message}");
    ExitCode::from(1)
}

fn print_autostart_status() {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            println!("Autostart is unavailable: {error}");
            return;
        }
    };
    match Autostart::new(&exe) {
        Ok(handle) => match handle.is_enabled() {
            Ok(true) => println!("Autostart is enabled"),
            Ok(false) => println!("Autostart is disabled"),
            Err(error) => println!("Autostart status is unavailable: {error}"),
        },
        Err(error) => println!("Autostart is unavailable: {error}"),
    }
}

fn print_diagnostics(paths: &AppPaths, platform: Platform) {
    let outcome = load_diagnostic_config(paths, platform);
    let config = &outcome.config;
    println!("Voice2Type {}", env!("CARGO_PKG_VERSION"));
    println!("Platform: {}", platform_label(platform));
    println!(
        "Config file: {} ({})",
        paths.config_file.display(),
        if paths.config_file.exists() {
            "present"
        } else {
            "not created yet"
        }
    );
    if let Some(warning) = outcome.warning.as_ref() {
        println!("Config warning: {warning}");
    }
    if let Some(preserved) = outcome.preserved_invalid_at.as_ref() {
        println!("Preserved invalid config: {}", preserved.display());
    }
    println!("Data directory: {}", paths.data_dir.display());
    println!("Log file: {}", paths.log_file.display());
    println!("IPC endpoint: {}", paths.ipc_name);
    println!(
        "Onboarding complete: {}",
        yes_no(config.onboarding_complete)
    );
    println!("Active language: {}", config.active_language);
    println!(
        "Microphone: {}",
        if config.microphone == "default" {
            "system default"
        } else {
            config.microphone.as_str()
        }
    );
    println!(
        "Insertion mode: {}",
        insertion_mode_label(config.insertion_mode)
    );
    println!(
        "Floating microphone: visible={} size={} opacity={:.2} live_text={}",
        yes_no(config.mic_visible),
        config.mic_size.label(),
        config.mic_opacity,
        yes_no(config.live_text)
    );
    match config.mic_position.as_ref() {
        Some(position) => println!(
            "Microphone position: display={} x={:.1} y={:.1}",
            position.display, position.x, position.y
        ),
        None => println!("Microphone position: default"),
    }
    println!(
        "Continuous resume at startup: {}",
        yes_no(config.resume_continuous)
    );
    println!("Autostart setting: {}", yes_no(config.autostart));
    let store = ModelStore::new(&paths.data_dir);
    match store.load_registry() {
        Ok(registry) => {
            println!("Installed packs: {}", registry.packs.len());
            for pack in &registry.packs {
                println!(
                    "  {} languages={} verified={} bytes={}",
                    pack.id,
                    pack.languages.join(","),
                    yes_no(pack.verified),
                    pack.bytes
                );
            }
            println!(
                "Shared VAD asset verified: {}",
                yes_no(store.shared_verified(&registry))
            );
        }
        Err(error) => println!("Installed packs: registry unreadable ({error})"),
    }
    let lock_state = match instance::acquire_lock(&paths.lock_file) {
        Ok(Some(lock)) => {
            drop(lock);
            "not held"
        }
        Ok(None) => "held by a running instance",
        Err(_) => "unavailable",
    };
    println!("Instance lock: {lock_state}");
    match std::env::current_exe() {
        Ok(exe) => match Autostart::new(&exe) {
            Ok(handle) => match handle.is_enabled() {
                Ok(enabled) => println!(
                    "Autostart entry: {}",
                    if enabled { "enabled" } else { "disabled" }
                ),
                Err(error) => println!("Autostart entry: unreadable ({error})"),
            },
            Err(error) => println!("Autostart entry: unavailable ({error})"),
        },
        Err(error) => println!("Autostart entry: unavailable ({error})"),
    }
    println!("A diagnostic report contains no audio and no transcripts.");
}

fn load_diagnostic_config(paths: &AppPaths, platform: Platform) -> config::LoadOutcome {
    if !paths.config_file.exists() {
        return config::load_from(&paths.config_file, platform);
    }
    let temp_dir = std::env::temp_dir();
    let stamp = std::process::id();
    let copy = temp_dir.join(format!("voice2type-diagnose-{stamp}.toml"));
    let outcome = match std::fs::copy(&paths.config_file, &copy) {
        Ok(_) => config::load_from(&copy, platform),
        Err(error) => config::LoadOutcome {
            config: config::Config::for_platform(platform),
            warning: Some(format!("Could not read configuration: {error}")),
            preserved_invalid_at: None,
        },
    };
    let _ = std::fs::remove_file(&copy);
    if let Some(preserved) = outcome.preserved_invalid_at.as_ref() {
        let _ = std::fs::remove_file(preserved);
        return config::LoadOutcome {
            config: outcome.config,
            warning: Some(
                "Configuration is invalid; Voice2Type would preserve it and start with defaults"
                    .to_string(),
            ),
            preserved_invalid_at: None,
        };
    }
    outcome
}

fn platform_label(platform: Platform) -> &'static str {
    match platform {
        Platform::Windows => "Windows",
        Platform::MacOs => "macOS",
        Platform::Linux => "Linux",
    }
}

fn insertion_mode_label(mode: config::InsertionMode) -> &'static str {
    match mode {
        config::InsertionMode::Auto => "Auto",
        config::InsertionMode::Direct => "Direct typing",
        config::InsertionMode::Clipboard => "Clipboard paste",
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

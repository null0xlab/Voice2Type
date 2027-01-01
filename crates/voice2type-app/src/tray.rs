use std::sync::{Arc, OnceLock};

use crossbeam_channel::{Receiver, Sender, unbounded};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use voice2type_core::catalog;
use voice2type_core::i18n::{t, tf};
use voice2type_ui::{MicState, app_icon};

use crate::controller::Controller;

const ID_PAUSE_LISTENING: &str = "pause_listening";
const ID_MIC_VISIBLE: &str = "mic_visible";
const ID_OPEN_SETTINGS: &str = "open_settings";
const ID_QUIT: &str = "quit";
const ID_LANGUAGE_PREFIX: &str = "lang:";
const TRAY_ICON_PX: u32 = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Menu(String),
    LeftClick,
    DoubleClick,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    PauseListening,
    SwitchLanguage(String),
    ToggleMicVisible,
    OpenSettings,
    Quit,
}

fn event_channel() -> &'static (Sender<TrayEvent>, Receiver<TrayEvent>) {
    static CHANNEL: OnceLock<(Sender<TrayEvent>, Receiver<TrayEvent>)> = OnceLock::new();
    CHANNEL.get_or_init(unbounded)
}

pub fn install_event_bridge(ctx: &egui::Context) {
    let (tx, _) = event_channel();
    let menu_tx = tx.clone();
    let menu_repaint = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = menu_tx.send(TrayEvent::Menu(event.id.0));
        menu_repaint.request_repaint();
    })));
    let tray_tx = tx.clone();
    let tray_repaint = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                let _ = tray_tx.send(TrayEvent::LeftClick);
            }
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                let _ = tray_tx.send(TrayEvent::DoubleClick);
            }
            _ => {}
        }
        tray_repaint.request_repaint();
    }));
}

pub fn drain_tray_events() -> Vec<TrayCommand> {
    let (_, rx) = event_channel();
    let mut commands = Vec::new();
    while let Ok(event) = rx.try_recv() {
        match event {
            TrayEvent::Menu(id) => match id.as_str() {
                ID_PAUSE_LISTENING => commands.push(TrayCommand::PauseListening),
                ID_MIC_VISIBLE => commands.push(TrayCommand::ToggleMicVisible),
                ID_OPEN_SETTINGS => commands.push(TrayCommand::OpenSettings),
                ID_QUIT => commands.push(TrayCommand::Quit),
                other => {
                    if let Some(code) = other.strip_prefix(ID_LANGUAGE_PREFIX) {
                        commands.push(TrayCommand::SwitchLanguage(code.to_string()));
                    }
                }
            },
            TrayEvent::LeftClick | TrayEvent::DoubleClick => {
                commands.push(TrayCommand::OpenSettings);
            }
        }
    }
    commands
}

pub fn icon_for_state(_state: MicState) -> Result<Icon, String> {
    let image = app_icon(TRAY_ICON_PX);
    Icon::from_rgba(image.rgba, image.width, image.height)
        .map_err(|error| format!("could not create the tray icon: {error}"))
}

pub struct TrayState {
    tray: TrayIcon,
    menu: Option<Menu>,
    open_settings: MenuItem,
    pause_listening: MenuItem,
    language_menu: Submenu,
    mic_visible: MenuItem,
    quit: MenuItem,
    last_state: Option<MicState>,
    last_tooltip: String,
    last_pause_label: String,
    last_pause_enabled: Option<bool>,
    last_mic_label: String,
    last_languages_key: String,
    last_ui_language: String,
}

impl TrayState {
    pub fn new(state: MicState, tooltip: &str) -> Result<Self, String> {
        let open_settings = MenuItem::with_id(ID_OPEN_SETTINGS, t("Open Settings"), true, None);
        let pause_listening =
            MenuItem::with_id(ID_PAUSE_LISTENING, t("Pause Listening"), true, None);
        let language_menu = Submenu::new(t("Switch Language"), true);
        let mic_visible = MenuItem::with_id(ID_MIC_VISIBLE, t("Hide Mic"), true, None);
        let quit = MenuItem::with_id(ID_QUIT, t("Quit"), true, None);
        let menu = Menu::new();
        let icon = icon_for_state(state)?;
        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(tooltip)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|error| format!("could not create the tray icon: {error}"))?;
        let mut state = Self {
            tray,
            menu: None,
            open_settings,
            pause_listening,
            language_menu,
            mic_visible,
            quit,
            last_state: Some(state),
            last_tooltip: tooltip.to_string(),
            last_pause_label: String::new(),
            last_pause_enabled: None,
            last_mic_label: String::new(),
            last_languages_key: String::new(),
            last_ui_language: voice2type_core::i18n::ui_language().code.to_string(),
        };
        state.rebuild_menu();
        Ok(state)
    }

    pub fn initial_tooltip(state: MicState, continuous_listening: bool) -> String {
        if continuous_listening && state == MicState::Listening {
            tf(
                "Voice2Type - {state}",
                &[("state", t("Listening continuously"))],
            )
        } else {
            state.tray_tooltip()
        }
    }

    fn rebuild_menu(&mut self) {
        let menu = Menu::new();
        let _ = menu.append(&self.open_settings);
        let _ = menu.append(&self.pause_listening);
        let _ = menu.append(&self.language_menu);
        let _ = menu.append(&self.mic_visible);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&self.quit);
        self.tray.set_menu(Some(Box::new(menu.clone())));
        self.menu = Some(menu);
    }

    fn rebuild_languages(&mut self, languages: &[String], active: &str) {
        while self.language_menu.remove_at(0).is_some() {}
        for code in languages {
            let label = catalog::language_label(code);
            let item = CheckMenuItem::with_id(
                format!("{ID_LANGUAGE_PREFIX}{code}"),
                label,
                true,
                code == active,
                None,
            );
            let _ = self.language_menu.append(&item);
        }
    }

    pub fn sync(&mut self, controller: &Controller) {
        let state = controller.mic_state();
        if self.last_state != Some(state) {
            if let Ok(icon) = icon_for_state(state) {
                let _ = self.tray.set_icon(Some(icon));
            }
            self.last_state = Some(state);
        }
        let ui_code = voice2type_core::i18n::ui_language().code.to_string();
        if self.last_ui_language != ui_code {
            self.last_ui_language = ui_code;
            self.open_settings.set_text(t("Open Settings"));
            self.language_menu.set_text(t("Switch Language"));
            self.quit.set_text(t("Quit"));
            self.last_pause_label.clear();
            self.last_mic_label.clear();
            self.last_languages_key.clear();
            self.last_tooltip.clear();
        }
        let continuous_listening = controller.continuous_enabled()
            && matches!(state, MicState::Listening | MicState::Processing);
        let active_language = controller.config().active_language.clone();
        let language_label = catalog::language_label(&active_language);
        let state_label = if continuous_listening && state == MicState::Listening {
            t("Listening continuously")
        } else {
            state.label()
        };
        let tooltip = tf(
            "Voice2Type - {state} - {language}",
            &[("state", state_label), ("language", &language_label)],
        );
        if self.last_tooltip != tooltip {
            let _ = self.tray.set_tooltip(Some(tooltip.as_str()));
            self.last_tooltip = tooltip;
        }
        let continuous_on = controller.continuous_on();
        let pause_label = if continuous_on && controller.continuous_paused() {
            t("Resume Listening")
        } else {
            t("Pause Listening")
        };
        if self.last_pause_label != pause_label {
            self.pause_listening.set_text(pause_label);
            self.last_pause_label = pause_label.to_string();
        }
        let pause_enabled = continuous_on;
        if self.last_pause_enabled != Some(pause_enabled) {
            self.pause_listening.set_enabled(pause_enabled);
            self.last_pause_enabled = Some(pause_enabled);
        }
        let mic_label = if controller.config().mic_visible {
            t("Hide Mic")
        } else {
            t("Show Mic")
        };
        if self.last_mic_label != mic_label {
            self.mic_visible.set_text(mic_label);
            self.last_mic_label = mic_label.to_string();
        }
        let languages = controller.installed_languages();
        let active = controller.config().active_language.clone();
        let key = format!(
            "{}|{}|{}",
            voice2type_core::i18n::ui_language().code,
            active,
            languages
                .iter()
                .map(|code| format!("{code}:{}", catalog::language_label(code)))
                .collect::<Vec<_>>()
                .join(",")
        );
        if self.last_languages_key != key {
            self.rebuild_languages(&languages, &active);
            self.last_languages_key = key;
        }
    }
}

impl Drop for TrayState {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);
    }
}

use std::sync::{Arc, OnceLock};

use crossbeam_channel::{Receiver, Sender, unbounded};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use voice2type_core::catalog;
use voice2type_core::i18n::{t, tf};
use voice2type_ui::{MicState, state_icon};

use crate::controller::Controller;

const ID_CONTINUOUS: &str = "continuous";
const ID_PAUSE_RESUME: &str = "pause_resume";
const ID_DICTATION: &str = "dictation";
const ID_MIC_VISIBLE: &str = "mic_visible";
const ID_COPY_LAST: &str = "copy_last";
const ID_INSERT_LAST: &str = "insert_last";
const ID_SETTINGS: &str = "settings";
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
    SetContinuous(bool),
    PauseResume,
    StartStopDictation,
    Language(String),
    ToggleMicVisible,
    CopyLastTranscript,
    InsertLastTranscript,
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
                ID_CONTINUOUS => commands.push(TrayCommand::SetContinuous(true)),
                ID_PAUSE_RESUME => commands.push(TrayCommand::PauseResume),
                ID_DICTATION => commands.push(TrayCommand::StartStopDictation),
                ID_MIC_VISIBLE => commands.push(TrayCommand::ToggleMicVisible),
                ID_COPY_LAST => commands.push(TrayCommand::CopyLastTranscript),
                ID_INSERT_LAST => commands.push(TrayCommand::InsertLastTranscript),
                ID_SETTINGS => commands.push(TrayCommand::OpenSettings),
                ID_QUIT => commands.push(TrayCommand::Quit),
                other => {
                    if let Some(code) = other.strip_prefix(ID_LANGUAGE_PREFIX) {
                        commands.push(TrayCommand::Language(code.to_string()));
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

pub fn icon_for_state(state: MicState) -> Result<Icon, String> {
    let image = state_icon(state, TRAY_ICON_PX);
    Icon::from_rgba(image.rgba, image.width, image.height)
        .map_err(|error| format!("could not create the tray icon: {error}"))
}

pub struct TrayState {
    tray: TrayIcon,
    menu: Option<Menu>,
    continuous: CheckMenuItem,
    pause_resume: MenuItem,
    dictation: MenuItem,
    language_menu: Submenu,
    mic_visible: MenuItem,
    copy_last: MenuItem,
    insert_last: MenuItem,
    settings: MenuItem,
    quit: MenuItem,
    last_state: Option<MicState>,
    last_tooltip: String,
    last_cont_on: Option<bool>,
    last_pause_label: String,
    last_dictation_label: String,
    last_mic_label: String,
    last_languages_key: String,
    last_has_transcript: Option<bool>,
    last_ui_language: String,
}

impl TrayState {
    pub fn new(state: MicState, tooltip: &str) -> Result<Self, String> {
        let continuous =
            CheckMenuItem::with_id(ID_CONTINUOUS, t("Continuous listening"), true, false, None);
        let pause_resume =
            MenuItem::with_id(ID_PAUSE_RESUME, t("Pause continuous listening"), true, None);
        let dictation = MenuItem::with_id(ID_DICTATION, t("Start dictation"), true, None);
        let language_menu = Submenu::new(t("Language"), true);
        let mic_visible = MenuItem::with_id(ID_MIC_VISIBLE, t("Hide microphone"), true, None);
        let copy_last = MenuItem::with_id(ID_COPY_LAST, t("Copy last transcript"), true, None);
        let insert_last =
            MenuItem::with_id(ID_INSERT_LAST, t("Insert last transcript"), true, None);
        let settings = MenuItem::with_id(ID_SETTINGS, t("Settings..."), true, None);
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
            continuous,
            pause_resume,
            dictation,
            language_menu,
            mic_visible,
            copy_last,
            insert_last,
            settings,
            quit,
            last_state: Some(state),
            last_tooltip: tooltip.to_string(),
            last_cont_on: None,
            last_pause_label: String::new(),
            last_dictation_label: String::new(),
            last_mic_label: String::new(),
            last_languages_key: String::new(),
            last_has_transcript: None,
            last_ui_language: voice2type_core::i18n::ui_language().code.to_string(),
        };
        state.rebuild_menu(true, false);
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

    fn rebuild_menu(&mut self, continuous_on: bool, has_transcript: bool) {
        let menu = Menu::new();
        let _ = menu.append(&self.continuous);
        if continuous_on {
            let _ = menu.append(&self.pause_resume);
        } else {
            let _ = menu.append(&self.dictation);
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&self.language_menu);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&self.mic_visible);
        if has_transcript {
            let _ = menu.append(&self.copy_last);
            let _ = menu.append(&self.insert_last);
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&self.settings);
        let _ = menu.append(&self.quit);
        self.tray.set_menu(Some(Box::new(menu.clone())));
        self.menu = Some(menu);
        self.last_cont_on = Some(continuous_on);
        self.last_has_transcript = Some(has_transcript);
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
            self.continuous.set_text(t("Continuous listening"));
            self.language_menu.set_text(t("Language"));
            self.copy_last.set_text(t("Copy last transcript"));
            self.insert_last.set_text(t("Insert last transcript"));
            self.settings.set_text(t("Settings..."));
            self.quit.set_text(t("Quit"));
            self.last_pause_label.clear();
            self.last_dictation_label.clear();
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
        let has_transcript = controller.has_transcript();
        if self.last_cont_on != Some(continuous_on)
            || self.last_has_transcript != Some(has_transcript)
        {
            self.rebuild_menu(continuous_on, has_transcript);
        }
        if self.continuous.is_checked() != continuous_on {
            self.continuous.set_checked(continuous_on);
        }
        let pause_label = if controller.continuous_paused() || state == MicState::Paused {
            t("Resume continuous listening")
        } else {
            t("Pause continuous listening")
        };
        if self.last_pause_label != pause_label {
            self.pause_resume.set_text(pause_label);
            self.last_pause_label = pause_label.to_string();
        }
        let dictation_label = if controller.one_off_listening() {
            t("Stop dictation")
        } else {
            t("Start dictation")
        };
        if self.last_dictation_label != dictation_label {
            self.dictation.set_text(dictation_label);
            self.last_dictation_label = dictation_label.to_string();
        }
        let mic_label = if controller.config().mic_visible {
            t("Hide microphone")
        } else {
            t("Show microphone")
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

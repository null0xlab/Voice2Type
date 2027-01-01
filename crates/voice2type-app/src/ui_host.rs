use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use voice2type_core::catalog;
use voice2type_core::config::{Config, MicPosition, MicSize};
use voice2type_core::i18n::{self, t, tf};
use voice2type_core::ipc::IpcCommand;
use voice2type_core::position::{self, WorkArea};
use voice2type_core::shortcut::{
    Platform, Shortcut, ShortcutAction, ShortcutBinding, ShortcutError, default_bindings,
    render_binding, validate_candidate,
};
use voice2type_platform::{
    Autostart, HotkeyManager, MonitorArea, OverlayEvent, OverlayHandle, OverlayPlacement,
    PlatformError, monitor_areas, monitor_for_point, spawn_overlay,
};
use voice2type_ui::view::{
    LanguageRowSnapshot, MicDeviceOption, OnboardingSnapshot, SettingsSnapshot, ShortcutConflict,
    ShortcutRowSnapshot, SystemStatusSnapshot, binding_from_config_field, conflict_from_error,
};
use voice2type_ui::{
    DownloadRowStatus, LanguageOption, OnboardingAction, OnboardingStep, OnboardingUi,
    OverlayModel, SettingsAction, SettingsUi, onboarding_ui, settings_ui,
};

use crate::controller::{Controller, StartError, UiCommand};
use crate::download_worker::DownloadCommand;
use crate::paths::AppPaths;
use crate::tray::{self, TrayCommand, TrayState};

const ACTIVE_TICK: Duration = Duration::from_millis(50);
const SETTLE_WINDOW: Duration = Duration::from_millis(250);
const ONBOARDING_SIZE: [f32; 2] = [560.0, 700.0];
const ONBOARDING_MIN: [f32; 2] = [520.0, 580.0];
const SETTINGS_SIZE: [f32; 2] = [780.0, 620.0];
const SETTINGS_MIN: [f32; 2] = [680.0, 520.0];

pub struct UiHost {
    controller: Controller,
    tray: Option<TrayState>,
    overlay: Option<OverlayHandle>,
    overlay_rx: Receiver<OverlayEvent>,
    overlay_model: Option<OverlayModel>,
    overlay_key: Option<(Option<MicPosition>, MicSize)>,
    hotkeys: Option<HotkeyManager>,
    hotkey_error: Option<String>,
    shortcut_conflict: Option<ShortcutConflict>,
    talk_conflict: Option<String>,
    settings: SettingsUi,
    onboarding: OnboardingUi,
    onboarding_mode: bool,
    root_visible: bool,
    quitting: bool,
    pending_command: Option<IpcCommand>,
    autostart: Option<Autostart>,
    autostart_note: Option<String>,
    settle_until: Option<Instant>,
    shutdown_done: bool,
}

impl UiHost {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: AppPaths,
        config: Config,
        platform: Platform,
        pending_command: Option<IpcCommand>,
        autostart_launch: bool,
        startup_warning: Option<String>,
    ) -> Result<Self, StartError> {
        voice2type_ui::init_context(&cc.egui_ctx);
        tray::install_event_bridge(&cc.egui_ctx);
        let mut controller =
            Controller::start(&cc.egui_ctx, paths, config, platform, autostart_launch)?;
        i18n::set_ui_language(&controller.config().interface_language);
        voice2type_ui::apply_theme_preference(&cc.egui_ctx, controller.config().theme);
        voice2type_ui::install_fonts_for(&cc.egui_ctx, &controller.config().active_language);
        if let Some(warning) = startup_warning {
            crate::logging::warn(warning.clone());
            controller.show_message(warning, true);
        }
        let onboarding_mode = !controller.config().onboarding_complete;
        let (overlay_tx, overlay_rx) = channel();
        let mut host = Self {
            controller,
            tray: None,
            overlay: None,
            overlay_rx,
            overlay_model: None,
            overlay_key: None,
            hotkeys: None,
            hotkey_error: None,
            shortcut_conflict: None,
            talk_conflict: None,
            settings: SettingsUi::default(),
            onboarding: OnboardingUi::default(),
            onboarding_mode,
            root_visible: onboarding_mode,
            quitting: false,
            pending_command,
            autostart: None,
            autostart_note: None,
            settle_until: None,
            shutdown_done: false,
        };
        host.setup_autostart();
        voice2type_platform::install_wake_context(&cc.egui_ctx);
        host.setup_hotkeys();
        host.setup_overlay(&cc.egui_ctx, overlay_tx);
        host.setup_tray();
        host.controller
            .set_availability(host.tray.is_some(), host.overlay.is_some());
        host.controller.refresh_devices();
        Ok(host)
    }

    fn setup_autostart(&mut self) {
        match std::env::current_exe() {
            Ok(exe) => match Autostart::new(&exe) {
                Ok(handle) => self.autostart = Some(handle),
                Err(error) => {
                    let note = tf(
                        "Autostart is unavailable: {error}",
                        &[("error", &error.to_string())],
                    );
                    crate::logging::warn(note.clone());
                    self.autostart_note = Some(note);
                }
            },
            Err(error) => {
                let note = tf(
                    "Autostart is unavailable: {error}",
                    &[("error", &error.to_string())],
                );
                crate::logging::warn(note.clone());
                self.autostart_note = Some(note);
            }
        }
    }

    fn setup_hotkeys(&mut self) {
        match HotkeyManager::new() {
            Ok(manager) => self.hotkeys = Some(manager),
            Err(error) => {
                crate::logging::error(format!("Global shortcuts are unavailable: {error}"));
                self.hotkey_error = Some(error.to_string());
            }
        }
        let platform = self.controller.platform;
        let config = self.controller.config().clone();
        for action in ShortcutAction::ALL {
            let Some(shortcut) =
                binding_from_config_field(&config, action.config_field(), platform)
                    .active_shortcut()
            else {
                continue;
            };
            if let Err(conflict) = self.try_register(action, shortcut) {
                crate::logging::warn(format!("Shortcut was not registered: {}", conflict.message));
                if action == ShortcutAction::Talk {
                    self.talk_conflict = Some(conflict.message.clone());
                }
                if self.shortcut_conflict.is_none() {
                    self.shortcut_conflict = Some(conflict);
                }
            }
        }
    }

    fn setup_overlay(&mut self, ctx: &egui::Context, events: Sender<OverlayEvent>) {
        let placement = config_placement(self.controller.config());
        let model = make_overlay_model(&self.controller, self.onboarding_mode, is_dark(ctx), true);
        match spawn_overlay(placement, model.clone(), events) {
            Ok(handle) => {
                crate::logging::info("Floating microphone host started");
                self.overlay = Some(handle);
                self.overlay_model = Some(model);
                self.overlay_key = Some((
                    self.controller.config().mic_position.clone(),
                    self.controller.config().mic_size,
                ));
            }
            Err(error) => {
                crate::logging::error(format!("Floating microphone host unavailable: {error}"));
                self.overlay = None;
                self.overlay_model = None;
                self.overlay_key = None;
            }
        }
    }

    fn setup_tray(&mut self) {
        let state = self.controller.mic_state();
        let continuous_listening =
            self.controller.continuous_on() && state == voice2type_ui::MicState::Listening;
        let tooltip = TrayState::initial_tooltip(state, continuous_listening);
        match TrayState::new(state, &tooltip) {
            Ok(tray) => self.tray = Some(tray),
            Err(error) => {
                crate::logging::error(format!("Tray icon unavailable: {error}"));
                self.tray = None;
            }
        }
    }

    fn try_register(
        &mut self,
        action: ShortcutAction,
        shortcut: Shortcut,
    ) -> Result<(), ShortcutConflict> {
        let platform = self.controller.platform;
        let Some(manager) = self.hotkeys.as_mut() else {
            let reason = self
                .hotkey_error
                .clone()
                .unwrap_or_else(|| t("the global shortcut manager could not start").to_string());
            return Err(ShortcutConflict {
                action,
                chord: shortcut.display(platform),
                message: tf(
                    "Global shortcuts are unavailable: {reason}",
                    &[("reason", &reason)],
                ),
                retryable: false,
            });
        };
        match manager.register(action, shortcut) {
            Ok(()) => Ok(()),
            Err(error) => {
                let shortcut_error = match error {
                    PlatformError::Unsupported(reason) => {
                        ShortcutError::Reserved(reason.to_string())
                    }
                    _ => ShortcutError::Conflict(shortcut.canonical()),
                };
                Err(conflict_from_error(
                    action,
                    shortcut.display(platform),
                    &shortcut_error,
                    platform,
                ))
            }
        }
    }

    fn validate_shortcut(
        &self,
        action: ShortcutAction,
        candidate: Shortcut,
    ) -> Result<(), ShortcutConflict> {
        let platform = self.controller.platform;
        let config = self.controller.config();
        if let Err(error) = validate_candidate(candidate, platform, None) {
            return Err(conflict_from_error(
                action,
                candidate.display(platform),
                &error,
                platform,
            ));
        }
        for other in ShortcutAction::ALL {
            if other == action {
                continue;
            }
            if let Some(existing) =
                binding_from_config_field(config, other.config_field(), platform).active_shortcut()
                && let Err(error) = validate_candidate(candidate, platform, Some(existing))
            {
                return Err(conflict_from_error(
                    action,
                    candidate.display(platform),
                    &error,
                    platform,
                ));
            }
        }
        Ok(())
    }

    fn apply_config_change(&mut self, change: impl FnOnce(&mut Config)) {
        let mut next = self.controller.config().clone();
        change(&mut next);
        next.normalize();
        if next != *self.controller.config() {
            self.controller.update_config(next);
            self.persist_config();
        }
    }

    fn persist_config(&mut self) {
        let result = voice2type_core::config::save_to(
            &self.controller.paths.config_file,
            self.controller.config(),
        );
        if let Err(error) = result {
            crate::logging::error(format!("Could not save configuration: {error}"));
            self.controller
                .show_message(t("Could not save settings"), true);
        }
    }

    fn apply_autostart(&mut self, enabled: bool) -> bool {
        let Some(handle) = self.autostart.as_ref() else {
            if self.autostart_note.is_none() {
                self.autostart_note = Some(t("Autostart is unavailable").to_string());
            }
            return false;
        };
        let result = if enabled {
            handle.enable()
        } else {
            handle.disable()
        };
        match result {
            Ok(()) => {
                self.autostart_note = None;
                true
            }
            Err(error) => {
                let note = tf(
                    "Autostart could not be updated: {error}",
                    &[("error", &error.to_string())],
                );
                crate::logging::error(note.clone());
                self.autostart_note = Some(note);
                self.controller
                    .show_message(t("Autostart could not be updated"), true);
                false
            }
        }
    }

    fn set_microphone(&mut self, id: String) {
        let was_testing = self.controller.meter_running();
        self.apply_config_change(|config| config.microphone = id);
        if was_testing {
            self.controller.start_meter_test(false);
            self.controller.start_meter_test(true);
        }
        let running = self.controller.meter_running();
        if !running {
            self.settings.testing_microphone = false;
            self.onboarding.testing_microphone = false;
        }
    }

    fn set_meter_test(&mut self, enabled: bool, onboarding: bool) {
        self.controller.start_meter_test(enabled);
        let running = self.controller.meter_running();
        if onboarding {
            self.onboarding.testing_microphone = running;
        } else {
            self.settings.testing_microphone = running;
        }
    }

    fn clear_shortcut_conflict(&mut self) {
        self.shortcut_conflict = None;
        self.talk_conflict = None;
        self.settings.conflict = None;
    }

    fn record_shortcut(&mut self, action: ShortcutAction, candidate: Shortcut) {
        if let Err(conflict) = self.validate_shortcut(action, candidate) {
            self.shortcut_conflict = Some(conflict);
            return;
        }
        match self.try_register(action, candidate) {
            Ok(()) => {
                let mut next = self.controller.config().clone();
                set_shortcut_field(&mut next, action, candidate.canonical());
                next.normalize();
                self.controller.update_config(next);
                self.persist_config();
                if self
                    .shortcut_conflict
                    .as_ref()
                    .is_some_and(|conflict| conflict.action == action)
                {
                    self.shortcut_conflict = None;
                }
                if action == ShortcutAction::Talk {
                    self.talk_conflict = None;
                }
            }
            Err(conflict) => {
                crate::logging::warn(format!("Shortcut was rejected: {}", conflict.message));
                if action == ShortcutAction::Talk {
                    self.talk_conflict = Some(conflict.message.clone());
                }
                self.shortcut_conflict = Some(conflict);
            }
        }
    }

    fn disable_shortcut(&mut self, action: ShortcutAction) {
        if let Some(manager) = self.hotkeys.as_mut() {
            manager.unregister(action);
        }
        let mut next = self.controller.config().clone();
        set_shortcut_field(&mut next, action, String::new());
        next.normalize();
        self.controller.update_config(next);
        self.persist_config();
        if self
            .shortcut_conflict
            .as_ref()
            .is_some_and(|conflict| conflict.action == action)
        {
            self.shortcut_conflict = None;
        }
        if action == ShortcutAction::Talk {
            self.talk_conflict = None;
        }
    }

    fn reset_shortcuts(&mut self) {
        if let Some(manager) = self.hotkeys.as_mut() {
            manager.unregister_all();
        }
        let mut next = self.controller.config().clone();
        let mut conflict: Option<ShortcutConflict> = None;
        let mut talk_conflict: Option<String> = None;
        for action in ShortcutAction::ALL {
            match action.default_shortcut() {
                Some(default) => match self.try_register(action, default) {
                    Ok(()) => set_shortcut_field(&mut next, action, default.canonical()),
                    Err(error) => {
                        set_shortcut_field(&mut next, action, String::new());
                        if action == ShortcutAction::Talk {
                            talk_conflict = Some(error.message.clone());
                        }
                        if conflict.is_none() {
                            conflict = Some(error);
                        }
                    }
                },
                None => set_shortcut_field(&mut next, action, String::new()),
            }
        }
        next.normalize();
        self.controller.update_config(next);
        self.persist_config();
        self.shortcut_conflict = conflict;
        self.talk_conflict = talk_conflict;
    }

    fn import_pack(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(t("Import a TinyASR language pack"))
            .add_filter(t("TinyASR language pack"), &["tzf", "gz"])
            .pick_file()
        else {
            return;
        };
        self.controller.import_model(path);
    }

    fn set_interface_language(&mut self, ctx: &egui::Context, code: &str) {
        if i18n::language_by_code(code).is_none()
            || code == self.controller.config().interface_language
        {
            return;
        }
        i18n::set_ui_language(code);
        self.apply_config_change(|config| config.interface_language = code.to_string());
        let speech = self.controller.config().active_language.clone();
        voice2type_ui::install_fonts_for(ctx, &speech);
        let title = if self.onboarding_mode {
            t("Voice2Type Setup")
        } else {
            t("Voice2Type Settings")
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        ctx.request_repaint();
    }

    fn handle_settings_action(&mut self, ctx: &egui::Context, action: SettingsAction) {
        match action {
            SettingsAction::SetAutostart(enabled) => {
                if self.apply_autostart(enabled) {
                    self.apply_config_change(|config| {
                        config.autostart = enabled;
                        if !enabled {
                            config.resume_continuous = false;
                        }
                    });
                }
            }
            SettingsAction::SetResumeContinuous(enabled) => {
                if enabled && self.controller.continuous_on() && self.controller.config().autostart
                {
                    self.apply_config_change(|config| config.resume_continuous = true);
                } else if !enabled {
                    self.apply_config_change(|config| config.resume_continuous = false);
                }
            }
            SettingsAction::SetContinuous(enabled) => {
                if enabled {
                    self.controller.enable_continuous();
                } else {
                    self.controller.stop_continuous(true);
                    self.apply_config_change(|config| config.resume_continuous = false);
                }
            }
            SettingsAction::SetMicrophone(id) => self.set_microphone(id),
            SettingsAction::TestMicrophone(enabled) => self.set_meter_test(enabled, false),
            SettingsAction::SetAutoStop(enabled) => {
                self.apply_config_change(|config| config.auto_stop = enabled);
            }
            SettingsAction::SetSilenceMs(ms) => {
                self.apply_config_change(|config| config.silence_ms = ms);
            }
            SettingsAction::SetPhrasePauseMs(ms) => {
                self.apply_config_change(|config| config.phrase_pause_ms = ms);
            }
            SettingsAction::SetSpaceBetweenPhrases(enabled) => {
                self.apply_config_change(|config| config.space_between_phrases = enabled);
            }
            SettingsAction::SetIdleUnloadMinutes(minutes) => {
                self.apply_config_change(|config| config.idle_unload_minutes = minutes);
            }
            SettingsAction::SetInsertionMode(mode) => {
                self.apply_config_change(|config| config.insertion_mode = mode);
            }
            SettingsAction::SetPasteChord(chord) => {
                self.apply_config_change(|config| config.paste_chord = chord);
            }
            SettingsAction::RecordShortcut { action, shortcut } => {
                self.record_shortcut(action, shortcut);
            }
            SettingsAction::DisableShortcut(action) => self.disable_shortcut(action),
            SettingsAction::SetTalkBehavior(behavior) => {
                self.apply_config_change(|config| config.talk_behavior = behavior);
            }
            SettingsAction::ResetShortcuts => self.reset_shortcuts(),
            SettingsAction::ClearShortcutConflict => self.clear_shortcut_conflict(),
            SettingsAction::InstallPacks(ids) => {
                self.controller.send_download(DownloadCommand::Install(ids));
            }
            SettingsAction::CancelDownload(id) => {
                self.controller.send_download(DownloadCommand::Cancel(id));
            }
            SettingsAction::ResumeDownload(id) => {
                self.controller.send_download(DownloadCommand::Resume(id));
            }
            SettingsAction::RemovePack(id) => {
                self.controller.send_download(DownloadCommand::Remove(id));
            }
            SettingsAction::SetActiveLanguage(code) => self.controller.switch_language(&code),
            SettingsAction::ImportPack => self.import_pack(),
            SettingsAction::ClearPartials => {
                self.controller
                    .send_download(DownloadCommand::ClearPartials);
            }
            SettingsAction::SetMicVisible(visible) => self.controller.set_mic_visible(visible),
            SettingsAction::SetMicSize(size) => {
                self.apply_config_change(|config| config.mic_size = size);
            }
            SettingsAction::SetMicOpacity(opacity) => {
                self.apply_config_change(|config| config.mic_opacity = opacity);
            }
            SettingsAction::SetLiveText(enabled) => {
                self.apply_config_change(|config| config.live_text = enabled);
            }
            SettingsAction::ResetMicPosition => {
                self.apply_config_change(|config| config.mic_position = None);
            }
            SettingsAction::SetInterfaceLanguage(code) => {
                self.set_interface_language(ctx, &code);
            }
            SettingsAction::SetTheme(mode) => {
                self.apply_config_change(|config| config.theme = mode);
                voice2type_ui::apply_theme_preference(ctx, mode);
                self.sync_overlay(ctx);
                ctx.request_repaint();
            }
        }
    }

    fn record_talk_shortcut(&mut self, candidate: Shortcut) {
        if let Err(conflict) = self.validate_shortcut(ShortcutAction::Talk, candidate) {
            self.talk_conflict = Some(conflict.message);
            return;
        }
        match self.try_register(ShortcutAction::Talk, candidate) {
            Ok(()) => {
                let mut next = self.controller.config().clone();
                next.talk_shortcut = candidate.canonical();
                next.normalize();
                self.controller.update_config(next);
                self.persist_config();
                self.talk_conflict = None;
                if self
                    .shortcut_conflict
                    .as_ref()
                    .is_some_and(|conflict| conflict.action == ShortcutAction::Talk)
                {
                    self.shortcut_conflict = None;
                }
            }
            Err(conflict) => {
                crate::logging::warn(format!("Talk shortcut was rejected: {}", conflict.message));
                self.talk_conflict = Some(conflict.message.clone());
                self.shortcut_conflict = Some(conflict);
            }
        }
    }

    fn finish_onboarding(&mut self, ctx: &egui::Context, autostart: bool) {
        let autostart_applied = self.apply_autostart(autostart);
        if self.controller.meter_running() {
            self.controller.start_meter_test(false);
        }
        self.settings.testing_microphone = false;
        self.onboarding.testing_microphone = false;
        let mut next = self.controller.config().clone();
        next.onboarding_complete = true;
        next.autostart = autostart_applied && autostart;
        let installed = self.controller.installed_languages();
        if !installed.is_empty() && !installed.iter().any(|code| code == &next.active_language) {
            let refs: Vec<&str> = installed.iter().map(String::as_str).collect();
            next.active_language = catalog::default_active_language(None, &refs);
        }
        next.normalize();
        self.controller.update_config(next);
        self.persist_config();
        crate::logging::info("First-run setup completed");
        self.onboarding_mode = false;
        self.onboarding = OnboardingUi::default();
        self.hide_root(ctx);
    }

    fn handle_onboarding_action(&mut self, ctx: &egui::Context, action: OnboardingAction) {
        match action {
            OnboardingAction::InstallPacks(ids) => {
                self.controller.send_download(DownloadCommand::Install(ids));
            }
            OnboardingAction::CancelDownload(id) => {
                self.controller.send_download(DownloadCommand::Cancel(id));
            }
            OnboardingAction::ResumeDownload(id) => {
                self.controller.send_download(DownloadCommand::Resume(id));
            }
            OnboardingAction::SkipLanguages | OnboardingAction::ContinueAfterInstall => {
                self.onboarding.selecting_languages = false;
                self.onboarding.step = OnboardingStep::ShortcutAndMicrophone;
            }
            OnboardingAction::RecordTalkShortcut(shortcut) => self.record_talk_shortcut(shortcut),
            OnboardingAction::SetTalkBehavior(behavior) => {
                self.apply_config_change(|config| config.talk_behavior = behavior);
            }
            OnboardingAction::SetMicrophone(id) => self.set_microphone(id),
            OnboardingAction::TestMicrophone(enabled) => self.set_meter_test(enabled, true),
            OnboardingAction::SetAutostart(enabled) => {
                if self.apply_autostart(enabled) {
                    self.apply_config_change(|config| {
                        config.autostart = enabled;
                        if !enabled {
                            config.resume_continuous = false;
                        }
                    });
                }
            }
            OnboardingAction::SetInterfaceLanguage(code) => {
                self.set_interface_language(ctx, &code);
            }
            OnboardingAction::Finish { autostart } => {
                self.finish_onboarding(ctx, autostart);
            }
        }
    }

    fn open_settings(&mut self, ctx: &egui::Context) {
        if self.quitting {
            return;
        }
        if self.onboarding_mode {
            if self.root_visible {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else {
                self.show_root(ctx, true);
            }
            return;
        }
        if self.root_visible {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        } else {
            self.show_root(ctx, false);
        }
    }

    fn show_root(&mut self, ctx: &egui::Context, onboarding: bool) {
        self.onboarding_mode = onboarding;
        self.root_visible = true;
        let (title, size, min) = if onboarding {
            (t("Voice2Type Setup"), ONBOARDING_SIZE, ONBOARDING_MIN)
        } else {
            (t("Voice2Type Settings"), SETTINGS_SIZE, SETTINGS_MIN)
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            min[0], min[1],
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            size[0], size[1],
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_root(&mut self, ctx: &egui::Context) {
        if self.root_visible {
            self.root_visible = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn request_quit(&mut self, ctx: &egui::Context) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn shutdown(&mut self) {
        if self.shutdown_done {
            return;
        }
        self.shutdown_done = true;
        self.controller.shutdown();
        if let Some(handle) = self.overlay.take() {
            handle.shutdown();
        }
        self.overlay_model = None;
        self.overlay_key = None;
        if let Some(manager) = self.hotkeys.as_mut() {
            manager.unregister_all();
        }
        self.hotkeys = None;
        self.tray = None;
        crate::logging::info("Voice2Type stopped");
    }

    fn apply_command(&mut self, ctx: &egui::Context, command: IpcCommand) {
        if self.onboarding_mode {
            match command {
                IpcCommand::OpenSettings => self.open_settings(ctx),
                IpcCommand::Quit => self.request_quit(ctx),
                _ => {}
            }
            return;
        }
        match command {
            IpcCommand::OpenSettings => self.open_settings(ctx),
            IpcCommand::Talk => self.controller.talk_once(),
            IpcCommand::TogglePauseContinuous => self.controller.pause_resume(),
            IpcCommand::ToggleMicVisibility => self.controller.toggle_mic_visibility(),
            IpcCommand::NextLanguage => self.controller.next_language(),
            IpcCommand::Quit => self.request_quit(ctx),
            IpcCommand::Ping => {}
        }
    }

    fn drain_hotkeys(&mut self) {
        let Some(manager) = self.hotkeys.as_ref() else {
            return;
        };
        let mut events = Vec::new();
        while let Some(event) = manager.poll() {
            events.push(event);
        }
        let recording = self.settings.recording.is_some() || self.onboarding.recording_talk;
        if recording || self.onboarding_mode {
            return;
        }
        for event in events {
            self.controller.keyboard_event(event.state, event.action);
        }
    }

    fn drain_tray(&mut self, ctx: &egui::Context) {
        for command in tray::drain_tray_events() {
            if self.onboarding_mode {
                match command {
                    TrayCommand::OpenSettings => self.open_settings(ctx),
                    TrayCommand::Quit => self.request_quit(ctx),
                    _ => {}
                }
                continue;
            }
            match command {
                TrayCommand::PauseListening => self.controller.pause_resume(),
                TrayCommand::SwitchLanguage(code) => self.controller.switch_language(&code),
                TrayCommand::ToggleMicVisible => self.controller.toggle_mic_visibility(),
                TrayCommand::OpenSettings => self.open_settings(ctx),
                TrayCommand::Quit => self.request_quit(ctx),
            }
        }
    }

    fn drain_overlay(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        while let Ok(event) = self.overlay_rx.try_recv() {
            events.push(event);
        }
        for event in events {
            match event {
                OverlayEvent::LeftClick => {
                    if !self.onboarding_mode {
                        self.controller.mic_click();
                    }
                }
                OverlayEvent::DragCommitted { mic_center_px } => {
                    if !self.onboarding_mode {
                        self.commit_drag(mic_center_px);
                    }
                }
                OverlayEvent::MenuToggled(_) => {}
                OverlayEvent::SelectLanguage(code) => {
                    if !self.onboarding_mode {
                        self.controller.switch_language(&code);
                    }
                }
                OverlayEvent::PauseResume => {
                    if !self.onboarding_mode {
                        self.controller.pause_resume();
                    }
                }
                OverlayEvent::HideMic => {
                    if !self.onboarding_mode {
                        self.controller.set_mic_visible(false);
                    }
                }
                OverlayEvent::OpenSettings => self.open_settings(ctx),
                OverlayEvent::Quit => self.request_quit(ctx),
                OverlayEvent::RenderError(message) => self.handle_overlay_error(&message),
            }
        }
    }

    fn commit_drag(&mut self, mic_center_px: (f32, f32)) {
        let monitor = monitor_for_point(
            mic_center_px.0.round() as i32,
            mic_center_px.1.round() as i32,
        );
        let scale = monitor.dpi_scale();
        let mut next = self.controller.config().clone();
        next.mic_position = Some(position::save_position(
            (mic_center_px.0 / scale, mic_center_px.1 / scale),
            display_key(&monitor),
        ));
        next.normalize();
        self.controller.update_config(next);
        self.persist_config();
        let placement = config_placement(self.controller.config());
        if let Some(overlay) = self.overlay.as_ref() {
            overlay.set_placement(placement);
        }
        self.overlay_key = Some((
            self.controller.config().mic_position.clone(),
            self.controller.config().mic_size,
        ));
    }

    fn handle_overlay_error(&mut self, message: &str) {
        crate::logging::error(format!("Floating microphone renderer failed: {message}"));
        if let Some(handle) = self.overlay.take() {
            handle.shutdown();
        }
        self.overlay_model = None;
        self.overlay_key = None;
        self.controller.set_availability(self.tray.is_some(), false);
        self.controller
            .show_message(t("Floating microphone unavailable"), true);
    }

    fn sync_overlay(&mut self, ctx: &egui::Context) {
        if self.overlay.is_none() {
            self.overlay_model = None;
            self.overlay_key = None;
            return;
        }
        let key = {
            let config = self.controller.config();
            (config.mic_position.clone(), config.mic_size)
        };
        if self.overlay_key.as_ref() != Some(&key) {
            let placement = config_placement(self.controller.config());
            if let Some(overlay) = self.overlay.as_ref() {
                overlay.set_placement(placement);
            }
            self.overlay_key = Some(key);
        }
        let model = make_overlay_model(&self.controller, self.onboarding_mode, is_dark(ctx), true);
        if self.overlay_model.as_ref() != Some(&model) {
            if let Some(overlay) = self.overlay.as_ref() {
                overlay.update(model.clone());
            }
            self.overlay_model = Some(model);
        }
    }

    fn mic_device_options(&self) -> Vec<MicDeviceOption> {
        let mut devices = vec![MicDeviceOption {
            id: "default".to_string(),
            label: t("System default").to_string(),
        }];
        for (id, label) in self.controller.mic_devices() {
            if id != "default" {
                devices.push(MicDeviceOption {
                    id: id.clone(),
                    label: label.clone(),
                });
            }
        }
        devices
    }

    fn settings_snapshot(&self, ctx: &egui::Context) -> SettingsSnapshot {
        let config = self.controller.config().clone();
        let platform = self.controller.platform;
        let ids = self.controller.installed_ids();
        let installed_languages = language_options(&self.controller, &ids, &config.active_language);
        let active_language_installed = installed_languages.iter().any(|language| language.active);
        let active_language_provider = catalog::provider_for(&config.active_language, &ids)
            .map(|pack| pack.file_name.to_string());
        let shortcuts = shortcut_rows(&config, platform);
        let default_shortcuts = shortcuts_are_default(&config, platform);
        let dark = is_dark(ctx);
        let system_dark = ctx
            .system_theme()
            .map(|theme| theme == egui::Theme::Dark)
            .unwrap_or(dark);
        let system = SystemStatusSnapshot {
            microphone: self
                .controller
                .device_fallback_note()
                .unwrap_or_else(|| self.controller.mic_device_label().to_string()),
            accessibility: t("Available").to_string(),
            model: model_status(&self.controller),
            password_pause: t("Paused on password fields").to_string(),
            theme_dark: dark,
            theme_label: if system_dark { t("Dark") } else { t("Light") }.to_string(),
            autostart_available: self.autostart.is_some(),
            autostart_note: self.autostart_note.clone(),
            continuous_label: self.controller.continuous_label(),
            continuous_on: self.controller.continuous_on(),
            tray_available: self.tray.is_some(),
            overlay_available: self.overlay.is_some(),
            mic_devices: self.mic_device_options(),
            mic_level_db: self.controller.mic_level_db(),
        };
        SettingsSnapshot {
            space_between_phrases: config.space_between_phrases,
            config,
            platform,
            installed_languages,
            active_language_installed,
            active_language_provider,
            shortcuts,
            conflict: self.shortcut_conflict.clone(),
            rows: language_rows(&self.controller),
            system,
            partials_exist: self.controller.partials_exist(),
            message: self.controller.message_text(),
            default_shortcuts,
        }
    }

    fn onboarding_snapshot(&self) -> OnboardingSnapshot {
        let config = self.controller.config().clone();
        let platform = self.controller.platform;
        let installed_ids = self.controller.installed_ids();
        let talk_binding = binding_from_config_field(&config, "talk_shortcut", platform);
        let talk_registered = talk_binding.active_shortcut().is_some()
            && self
                .hotkeys
                .as_ref()
                .is_some_and(|manager| manager.registered(ShortcutAction::Talk).is_some());
        OnboardingSnapshot {
            installed_languages: self.controller.installed_languages(),
            config,
            platform,
            rows: language_rows(&self.controller),
            installed_ids,
            mic_devices: self.mic_device_options(),
            mic_level_db: self.controller.mic_level_db(),
            testing_microphone: self.controller.meter_running(),
            autostart_available: self.autostart.is_some(),
            autostart_note: self.autostart_note.clone(),
            talk_registered,
            talk_conflict: self.talk_conflict.clone(),
        }
    }
}

impl eframe::App for UiHost {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(command) = self.pending_command.take() {
            self.apply_command(ctx, command);
        }
        self.controller.tick(Instant::now());
        self.drain_hotkeys();
        self.drain_tray(ctx);
        self.drain_overlay(ctx);
        match self.controller.take_ui_command() {
            Some(UiCommand::OpenSettings) => self.open_settings(ctx),
            Some(UiCommand::Quit) => self.request_quit(ctx),
            None => {}
        }
        self.sync_overlay(ctx);
        if let Some(tray) = self.tray.as_mut() {
            tray.sync(&self.controller);
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            if self.quitting {
                self.shutdown();
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_root(ctx);
            }
        }
        let now = Instant::now();
        if self.controller.needs_fast_tick() {
            self.settle_until = Some(now + SETTLE_WINDOW);
            ctx.request_repaint_after(ACTIVE_TICK);
            return;
        }
        let mut next = self.controller.next_idle_deadline();
        if let Some(settle) = self.settle_until {
            if settle > now {
                next = Some(next.map_or(settle, |deadline| deadline.min(settle)));
            } else {
                self.settle_until = None;
            }
        }
        if let Some(deadline) = next {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.root_visible {
            return;
        }
        if self.onboarding_mode {
            let snapshot = self.onboarding_snapshot();
            let actions = onboarding_ui(ui, &mut self.onboarding, &snapshot);
            let ctx = ui.ctx().clone();
            for action in actions {
                self.handle_onboarding_action(&ctx, action);
            }
        } else {
            let snapshot = self.settings_snapshot(ui.ctx());
            let actions = settings_ui(ui, &mut self.settings, &snapshot);
            let ctx = ui.ctx().clone();
            for action in actions {
                self.handle_settings_action(&ctx, action);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

fn is_dark(ctx: &egui::Context) -> bool {
    ctx.theme() == egui::Theme::Dark
}

fn display_key(area: &MonitorArea) -> String {
    format!("{},{}x{}", area.x, area.y, area.width)
}

fn scaled_work_area(area: &MonitorArea) -> WorkArea {
    let scale = area.dpi_scale();
    let work = area.work_area();
    WorkArea::new(
        work.x / scale,
        work.y / scale,
        work.width / scale,
        work.height / scale,
    )
}

fn config_placement(config: &Config) -> OverlayPlacement {
    let mut monitors = monitor_areas();
    if monitors.is_empty() {
        monitors.push(monitor_for_point(0, 0));
    }
    let primary = monitor_for_point(0, 0);
    let primary_logical = scaled_work_area(&primary);
    let logical_areas: Vec<(String, WorkArea)> = monitors
        .iter()
        .map(|monitor| (display_key(monitor), scaled_work_area(monitor)))
        .collect();
    let center = position::resolve_center(
        config.mic_position.as_ref(),
        &logical_areas,
        primary_logical,
        config.mic_size,
    );
    let target = config
        .mic_position
        .as_ref()
        .and_then(|saved| {
            monitors
                .iter()
                .find(|monitor| display_key(monitor) == saved.display)
        })
        .unwrap_or(&primary);
    OverlayPlacement::from_monitor(center, target.dpi_scale(), target.work_area())
}

fn set_shortcut_field(config: &mut Config, action: ShortcutAction, value: String) {
    match action {
        ShortcutAction::Talk => config.talk_shortcut = value,
        ShortcutAction::PauseResume => config.pause_shortcut = value,
        ShortcutAction::ToggleMic => config.toggle_mic_shortcut = value,
        ShortcutAction::SwitchLanguage => config.switch_language_shortcut = value,
        ShortcutAction::OpenSettings => config.open_settings_shortcut = value,
    }
}

fn language_options(controller: &Controller, ids: &[String], active: &str) -> Vec<LanguageOption> {
    controller
        .installed_languages()
        .into_iter()
        .map(|code| {
            let provider = catalog::provider_for(&code, ids)
                .map(|pack| pack.file_name.to_string())
                .unwrap_or_default();
            LanguageOption {
                label: catalog::language_label(&code),
                active: code == active,
                code,
                provider,
            }
        })
        .collect()
}

fn shortcut_rows(config: &Config, platform: Platform) -> Vec<ShortcutRowSnapshot> {
    ShortcutAction::ALL
        .iter()
        .map(|action| {
            let binding = binding_from_config_field(config, action.config_field(), platform);
            ShortcutRowSnapshot {
                action: binding,
                action_kind: *action,
                rendered: render_binding(binding, platform),
                active: binding.enabled,
                suggested: action
                    .suggested_shortcut()
                    .map(|shortcut| shortcut.display(platform))
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn shortcuts_are_default(config: &Config, platform: Platform) -> bool {
    let defaults: [ShortcutBinding; 5] = default_bindings();
    ShortcutAction::ALL
        .iter()
        .enumerate()
        .all(|(index, action)| {
            binding_from_config_field(config, action.config_field(), platform) == defaults[index]
        })
}

fn model_status(controller: &Controller) -> String {
    let ids = controller.installed_ids();
    let active = &controller.config().active_language;
    match catalog::provider_for(active, &ids) {
        None if ids.is_empty() => t("No language installed").to_string(),
        None => t("No model for this language").to_string(),
        Some(pack) => {
            let verified = controller
                .registry()
                .pack(pack.id)
                .is_some_and(|installed| installed.verified);
            let shared_ok = controller.store.shared_verified(controller.registry());
            if verified && shared_ok {
                tf("Installed - {file}", &[("file", pack.file_name)])
            } else {
                tf(
                    "Installed - unverified - {file}",
                    &[("file", pack.file_name)],
                )
            }
        }
    }
}

fn language_rows(controller: &Controller) -> Vec<LanguageRowSnapshot> {
    let registry = controller.registry();
    let active_rows = controller.rows();
    let mut rows = Vec::with_capacity(catalog::PACKS.len() + registry.packs.len());
    for pack in &catalog::PACKS {
        let status =
            active_rows
                .get(pack.id)
                .cloned()
                .unwrap_or_else(|| match registry.pack(pack.id) {
                    Some(installed) => DownloadRowStatus::Installed {
                        verified: installed.verified,
                    },
                    None => DownloadRowStatus::NotInstalled,
                });
        rows.push(LanguageRowSnapshot {
            pack_id: pack.id.to_string(),
            file_name: pack.file_name.to_string(),
            compressed_size: pack.compressed_size,
            coverage_label: pack.coverage_label(),
            coverage_note: pack.language_chips(),
            languages: pack
                .languages
                .iter()
                .map(|code| (*code).to_string())
                .collect(),
            status,
            is_local: false,
        });
    }
    for installed in &registry.packs {
        if catalog::pack_by_id(&installed.id).is_some() {
            continue;
        }
        let status =
            active_rows
                .get(&installed.id)
                .cloned()
                .unwrap_or(DownloadRowStatus::Installed {
                    verified: installed.verified,
                });
        let names: Vec<String> = installed
            .languages
            .iter()
            .map(|code| catalog::language_label(code))
            .collect();
        rows.push(LanguageRowSnapshot {
            pack_id: installed.id.clone(),
            file_name: format!("{}.tzf", installed.id),
            compressed_size: installed.bytes,
            coverage_label: tf("Local pack: {names}", &[("names", &names.join(", "))]),
            coverage_note: t("Imported model file").to_string(),
            languages: installed.languages.clone(),
            status,
            is_local: true,
        });
    }
    rows
}

fn make_overlay_model(
    controller: &Controller,
    onboarding_mode: bool,
    dark: bool,
    overlay_available: bool,
) -> OverlayModel {
    let config = controller.config();
    let ids = controller.installed_ids();
    let (bubble_text, bubble_is_error) = controller.bubble();
    OverlayModel {
        visible: overlay_available && !onboarding_mode && config.mic_visible,
        state: controller.mic_state(),
        mic_logical_px: config.mic_size.logical_px(),
        opacity: position::clamp_opacity(config.mic_opacity),
        dark,
        reduced_motion: false,
        time_seconds: 0.0,
        live_text: config.live_text,
        bubble_text,
        bubble_is_error,
        menu_open: false,
        language_submenu_open: false,
        languages: language_options(controller, &ids, &config.active_language),
        continuous_on: controller.continuous_on(),
        continuous_paused: controller.continuous_paused(),
        hover_menu: None,
        hover_submenu: None,
    }
}

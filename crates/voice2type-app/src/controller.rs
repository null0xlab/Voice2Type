use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use voice2type_asr::{EngineConfig, ModelStore, Registry};
use voice2type_core::catalog;
use voice2type_core::config::{Config, TalkBehavior};
use voice2type_core::gate::{EO_U_EARLY_SILENCE_MS, FRAME_SAMPLES};
use voice2type_core::ipc::IpcCommand;
use voice2type_core::shortcut::Platform;
use voice2type_core::state::{
    AutoPauseReason, ContinuousCommand, ContinuousMachine, ContinuousPhase, OneOffMachine,
    OneOffOutcome, OneOffPhase, PENDING_EXPIRY_SECONDS,
};
use voice2type_core::text::phrase_separator;
use voice2type_platform::{
    HotkeyState, SystemEvent, SystemWatcher, TargetSnapshot, TargetState, capture_target,
    focused_password, recheck_target, write_unicode_text,
};
use voice2type_ui::{DownloadRowStatus, MicState};

use crate::asr_worker::{AsrCommand, AsrEvent, AsrHandle, ModelTarget, spawn_asr_worker};
use crate::audio::{AudioCommand, AudioEvent, AudioHandle, AudioMode, spawn_audio_service};
use crate::download_worker::{
    DownloadCommand, DownloadEvent, DownloadHandle, spawn_download_worker,
};
use crate::injector::{InjectCommand, InjectOutcome, Injector, spawn_injector};
use crate::instance::{IpcServer, acquire_lock};
use crate::paths::AppPaths;

const PRE_ROLL_SAMPLES: usize = 4_800;
const MAX_UTTERANCE_SAMPLES: usize = 120 * 16_000;
const NEXT_PHRASE_RING_SAMPLES: usize = 5 * 16_000;
const PRE_SPEECH_TIMEOUT_MS: u64 = 8_000;
const MESSAGE_MS: u64 = 4_000;
const PASSWORD_POLL_MS: u64 = 250;
const UI_TIMEOUT_MS: u64 = 150;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiCommand {
    OpenSettings,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    AlreadyRunning,
    Failed(String),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning => {
                f.write_str(voice2type_core::i18n::t("Voice2Type is already running"))
            }
            Self::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for StartError {}

enum InjectKind {
    OneOff {
        text: String,
    },
    Continuous {
        phrase: String,
        target_key: Option<String>,
    },
    Manual {
        text: String,
    },
}

struct InjectFlight {
    id: u64,
    kind: InjectKind,
}

struct Transient {
    text: String,
    error: bool,
    expires_at: Instant,
}

pub struct Controller {
    pub paths: AppPaths,
    pub platform: Platform,
    pub config: Config,
    pub store: ModelStore,
    audio: AudioHandle,
    asr: AsrHandle,
    injector: Injector,
    downloads: DownloadHandle,
    _watcher: Option<SystemWatcher>,
    _ipc_server: Option<IpcServer>,
    _lock: Option<crate::instance::InstanceLock>,
    system_rx: Option<Receiver<SystemEvent>>,
    ipc_rx: Option<Receiver<IpcCommand>>,
    registry: Registry,
    rows: BTreeMap<String, DownloadRowStatus>,
    one_off: OneOffMachine,
    continuous: ContinuousMachine,
    loaded_pack: Option<(String, String)>,
    one_off_target: Option<TargetSnapshot>,
    one_off_started: Instant,
    one_off_speech_seen: bool,
    one_off_samples: usize,
    one_off_pending_finalize: bool,
    one_off_session_active: bool,
    one_off_partial: String,
    talk_pressed_at: Option<Instant>,
    pre_roll: Vec<f32>,
    next_ring: Vec<f32>,
    next_onset: bool,
    next_target: Option<TargetSnapshot>,
    busy_ignoring: bool,
    cont_target: Option<TargetSnapshot>,
    cont_target_key: Option<String>,
    cont_samples: usize,
    cont_session_active: bool,
    cont_awaiting_final: bool,
    cont_partial: String,
    cont_last_trailing_ms: u32,
    cont_last_target_key: Option<String>,
    cont_ignoring: bool,
    cont_last: Option<String>,
    held_transcript: Option<String>,
    held_at: Option<Instant>,
    in_flight: Option<InjectFlight>,
    next_insert_id: u64,
    message: Option<Transient>,
    error_until: Option<Instant>,
    ui_command: Option<UiCommand>,
    dirty: bool,
    last_activity: Instant,
    last_password_poll: Instant,
    password_detected: bool,
    mic_devices: Vec<(String, String)>,
    mic_device_label: String,
    mic_level_db: Option<f32>,
    meter_active: bool,
    audio_device_fallback: Option<String>,
    tray_available: bool,
    overlay_available: bool,
    startup_resume_pending: bool,
    started_at: Instant,
}

impl Controller {
    pub fn start(
        ctx: &egui::Context,
        paths: AppPaths,
        mut config: Config,
        platform: Platform,
        autostart_launch: bool,
    ) -> Result<Self, StartError> {
        let now = Instant::now();
        config.normalize();
        let store = ModelStore::new(&paths.data_dir);
        let registry = store.load_registry().unwrap_or_default();
        let Some(lock) = acquire_lock(&paths.lock_file).map_err(StartError::Failed)? else {
            return Err(StartError::AlreadyRunning);
        };
        let audio = spawn_audio_service().map_err(StartError::Failed)?;
        let asr = spawn_asr_worker().map_err(StartError::Failed)?;
        let injector = spawn_injector().map_err(StartError::Failed)?;
        let downloads = spawn_download_worker(store.clone()).map_err(StartError::Failed)?;
        let (system_tx, system_rx) = crossbeam_channel::unbounded();
        let repaint = ctx.clone();
        let watcher = SystemWatcher::start(move |event| {
            let _ = system_tx.send(event);
            repaint.request_repaint();
        })
        .ok();
        let (ipc_tx, ipc_rx) = crossbeam_channel::unbounded();
        let repaint = ctx.clone();
        let ipc_server = match IpcServer::start(paths.ipc_name.clone(), move |command| {
            let _ = ipc_tx.send(command);
            repaint.request_repaint();
        }) {
            Ok(server) => Some(server),
            Err(error) => {
                crate::logging::error(format!("IPC listener unavailable: {error}"));
                None
            }
        };
        let mic_devices = crate::audio::input_device_options();
        let startup_resume_pending =
            autostart_launch && config.onboarding_complete && config.resume_continuous;
        let mut controller = Self {
            paths,
            platform,
            config,
            store,
            audio,
            asr,
            injector,
            downloads,
            _watcher: watcher,
            _ipc_server: ipc_server,
            _lock: Some(lock),
            system_rx: Some(system_rx),
            ipc_rx: Some(ipc_rx),
            registry,
            rows: BTreeMap::new(),
            one_off: OneOffMachine::new(),
            continuous: ContinuousMachine::new(),
            loaded_pack: None,
            one_off_target: None,
            one_off_started: now,
            one_off_speech_seen: false,
            one_off_samples: 0,
            one_off_pending_finalize: false,
            one_off_session_active: false,
            one_off_partial: String::new(),
            talk_pressed_at: None,
            pre_roll: Vec::new(),
            next_ring: Vec::new(),
            next_onset: false,
            next_target: None,
            busy_ignoring: false,
            cont_target: None,
            cont_target_key: None,
            cont_samples: 0,
            cont_session_active: false,
            cont_awaiting_final: false,
            cont_partial: String::new(),
            cont_last_trailing_ms: 0,
            cont_last_target_key: None,
            cont_ignoring: false,
            cont_last: None,
            held_transcript: None,
            held_at: None,
            in_flight: None,
            next_insert_id: 1,
            message: None,
            error_until: None,
            ui_command: None,
            dirty: true,
            last_activity: now,
            last_password_poll: now,
            password_detected: false,
            mic_devices,
            mic_device_label: "System default".to_string(),
            mic_level_db: None,
            meter_active: false,
            audio_device_fallback: None,
            tray_available: true,
            overlay_available: true,
            startup_resume_pending,
            started_at: now,
        };
        controller
            .continuous
            .set_insertion_mode(controller.config.insertion_mode);
        Ok(controller)
    }

    pub fn set_availability(&mut self, tray_available: bool, overlay_available: bool) {
        if self.tray_available != tray_available || self.overlay_available != overlay_available {
            self.tray_available = tray_available;
            self.overlay_available = overlay_available;
            self.dirty = true;
        }
    }

    pub fn schedule_startup_resume(&mut self) {
        self.startup_resume_pending = true;
        self.started_at = Instant::now();
        self.dirty = true;
    }

    pub fn take_ui_command(&mut self) -> Option<UiCommand> {
        self.ui_command.take()
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn rows(&self) -> &BTreeMap<String, DownloadRowStatus> {
        &self.rows
    }

    pub fn mic_devices(&self) -> &[(String, String)] {
        &self.mic_devices
    }

    pub fn mic_level_db(&self) -> Option<f32> {
        self.mic_level_db
    }

    pub fn installed_ids(&self) -> Vec<String> {
        self.registry.installed_ids()
    }

    pub fn installed_languages(&self) -> Vec<String> {
        catalog::installed_languages(&self.registry.installed_ids())
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    pub fn partials_exist(&self) -> bool {
        let dir = self.store.partial_dir();
        std::fs::read_dir(&dir)
            .map(|entries| entries.flatten().next().is_some())
            .unwrap_or(false)
    }

    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn message_text(&self) -> Option<String> {
        self.message
            .as_ref()
            .filter(|message| message.expires_at > Instant::now())
            .map(|message| message.text.clone())
    }

    pub fn show_message(&mut self, text: impl Into<String>, error: bool) {
        let now = Instant::now();
        let text = voice2type_core::i18n::translate_error(&text.into());
        self.message = Some(Transient {
            text,
            error,
            expires_at: now + Duration::from_millis(MESSAGE_MS),
        });
        if error {
            self.error_until = Some(now + Duration::from_millis(MESSAGE_MS));
        }
        self.last_activity = now;
        self.dirty = true;
    }

    pub fn bubble(&self) -> (String, bool) {
        let now = Instant::now();
        if let Some(message) = &self.message
            && message.expires_at > now
            && !message.text.is_empty()
        {
            return (message.text.clone(), message.error);
        }
        if self.config.live_text {
            let phase = self.continuous.phase();
            if matches!(
                phase,
                ContinuousPhase::PhraseCapturing
                    | ContinuousPhase::PhraseFinalizing
                    | ContinuousPhase::Inserting
            ) && !self.cont_partial.is_empty()
            {
                return (self.cont_partial.clone(), false);
            }
            if !self.continuous.enabled()
                && self.continuous.phase() == ContinuousPhase::Off
                && !self.one_off_partial.is_empty()
                && matches!(
                    self.one_off.phase(),
                    OneOffPhase::Listening | OneOffPhase::Finalizing | OneOffPhase::Inserting
                )
            {
                return (self.one_off_partial.clone(), false);
            }
        }
        (String::new(), false)
    }

    pub fn mic_state(&self) -> MicState {
        let now = Instant::now();
        if self.continuous.phase() == ContinuousPhase::Error {
            return MicState::Error;
        }
        if self.continuous.phase() != ContinuousPhase::Off {
            return match self.continuous.phase() {
                ContinuousPhase::Active | ContinuousPhase::PhraseCapturing => MicState::Listening,
                ContinuousPhase::Arming
                | ContinuousPhase::PhraseFinalizing
                | ContinuousPhase::Inserting => MicState::Processing,
                ContinuousPhase::Paused => MicState::Paused,
                ContinuousPhase::Error => MicState::Error,
                ContinuousPhase::Off => MicState::Idle,
            };
        }
        if self.error_until.is_some_and(|until| until > now) {
            return MicState::Error;
        }
        match self.one_off.phase() {
            OneOffPhase::Idle => MicState::Idle,
            OneOffPhase::Loading => MicState::Processing,
            OneOffPhase::Listening => MicState::Listening,
            OneOffPhase::Finalizing | OneOffPhase::Inserting => MicState::Processing,
        }
    }

    pub fn continuous_on(&self) -> bool {
        self.continuous.phase() != ContinuousPhase::Off
    }

    pub fn continuous_enabled(&self) -> bool {
        self.continuous.enabled()
    }

    pub fn overlay_visible(&self) -> bool {
        self.overlay_available && self.config.mic_visible
    }

    pub fn needs_fast_tick(&self) -> bool {
        self.meter_active
            || self.startup_resume_pending
            || self.message.is_some()
            || self.error_until.is_some()
            || self.one_off.phase() != OneOffPhase::Idle
            || matches!(
                self.continuous.phase(),
                ContinuousPhase::Arming
                    | ContinuousPhase::Active
                    | ContinuousPhase::PhraseCapturing
                    | ContinuousPhase::PhraseFinalizing
                    | ContinuousPhase::Inserting
                    | ContinuousPhase::Paused
            )
            || self.rows.values().any(|row| row.is_active())
    }

    pub fn continuous_paused(&self) -> bool {
        self.continuous.phase() == ContinuousPhase::Paused
    }

    pub fn continuous_label(&self) -> String {
        use voice2type_core::i18n::{t, tf, translate_error};
        match self.continuous.phase() {
            ContinuousPhase::Off => t("Off").to_string(),
            ContinuousPhase::Arming => t("Starting...").to_string(),
            ContinuousPhase::Active | ContinuousPhase::PhraseCapturing => {
                t("On - listening").to_string()
            }
            ContinuousPhase::PhraseFinalizing | ContinuousPhase::Inserting => {
                t("On - processing").to_string()
            }
            ContinuousPhase::Paused => translate_error(
                &self
                    .continuous
                    .pause_label()
                    .unwrap_or_else(|| t("Paused").to_string()),
            ),
            ContinuousPhase::Error => {
                let error = translate_error(self.continuous.error().unwrap_or(t("unknown error")));
                tf("Error - {error}", &[("error", &error)])
            }
        }
    }

    pub fn one_off_listening(&self) -> bool {
        matches!(
            self.one_off.phase(),
            OneOffPhase::Listening | OneOffPhase::Loading
        )
    }

    pub fn last_transcript(&self) -> Option<String> {
        self.held_transcript
            .clone()
            .or_else(|| self.continuous.pending_phrases().last().cloned())
    }

    pub fn has_transcript(&self) -> bool {
        self.held_transcript.is_some() || !self.continuous.pending_phrases().is_empty()
    }

    pub fn meter_running(&self) -> bool {
        self.meter_active
    }

    pub fn engine_config(&self) -> EngineConfig {
        let threads = voice2type_asr::default_thread_count();
        let cores = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(4);
        EngineConfig {
            threads,
            beam: voice2type_asr::engine::DEFAULT_BEAM,
            low_cpu: cores <= 4,
        }
    }

    fn resolve_model(&self, language: &str) -> Option<ModelTarget> {
        let ids = self.registry.installed_ids();
        let pack = catalog::provider_for(language, &ids)?;
        if !self.store.shared_verified(&self.registry) && !self.store.vad_path().is_file() {
            return None;
        }
        Some(ModelTarget {
            pack_id: pack.id.to_string(),
            language: language.to_string(),
            asr_path: self.store.asr_path(pack.id),
            vad_path: self.store.vad_path(),
        })
    }

    fn active_model(&self) -> Option<ModelTarget> {
        self.resolve_model(&self.config.active_language)
    }

    fn model_present(&self) -> bool {
        self.active_model().is_some()
    }

    fn persist(&mut self) {
        if let Err(error) = voice2type_core::config::save_to(&self.paths.config_file, &self.config)
        {
            crate::logging::error(format!("Could not save configuration: {error}"));
        }
    }

    fn target_key(snapshot: &TargetSnapshot) -> String {
        format!("{}:{}", snapshot.hwnd, snapshot.control_identity)
    }

    fn next_insert(&mut self, text: String, target: Option<TargetSnapshot>, kind: InjectKind) {
        let id = self.next_insert_id;
        self.next_insert_id = self.next_insert_id.wrapping_add(1);
        self.in_flight = Some(InjectFlight { id, kind });
        self.injector.send(InjectCommand::Insert {
            id,
            text,
            mode: self.config.insertion_mode,
            chord: self.config.paste_chord,
            target: target.map(Box::new),
        });
    }

    pub fn update_config(&mut self, config: Config) {
        let previous = self.config.clone();
        self.config = config;
        self.config.normalize();
        self.continuous
            .set_insertion_mode(self.config.insertion_mode);
        if self.continuous.phase() == ContinuousPhase::Active
            && (previous.microphone != self.config.microphone
                || previous.phrase_pause_ms != self.config.phrase_pause_ms)
        {
            self.pre_roll.clear();
            self.audio.send(AudioCommand::Open {
                device_id: self.config.microphone.clone(),
                mode: AudioMode::Capture,
                boundary_ms: self.config.phrase_pause_ms,
            });
        }
        self.dirty = true;
    }

    pub fn refresh_devices(&mut self) {
        self.mic_devices = crate::audio::input_device_options();
        self.dirty = true;
    }

    pub fn start_meter_test(&mut self, enabled: bool) {
        if enabled {
            if self.continuous.phase() != ContinuousPhase::Off
                || self.one_off.phase() != OneOffPhase::Idle
            {
                self.show_message("Stop dictation before testing the microphone", true);
                return;
            }
            self.meter_active = true;
            self.mic_level_db = Some(-60.0);
            self.audio.send(AudioCommand::Open {
                device_id: self.config.microphone.clone(),
                mode: AudioMode::Meter,
                boundary_ms: 0,
            });
        } else {
            self.meter_active = false;
            self.mic_level_db = None;
            self.audio.send(AudioCommand::Close);
        }
        self.dirty = true;
    }

    pub fn toggle_mic_visibility(&mut self) {
        if self.config.mic_visible {
            if !self.tray_available && self.continuous.phase() != ContinuousPhase::Off {
                self.show_message(
                    "The microphone cannot be hidden without a tray icon while continuous listening is on",
                    true,
                );
                return;
            }
            self.config.mic_visible = false;
        } else {
            self.config.mic_visible = true;
        }
        self.persist();
        self.touch();
        self.dirty = true;
    }

    pub fn set_mic_visible(&mut self, visible: bool) {
        if self.config.mic_visible == visible {
            return;
        }
        self.toggle_mic_visibility();
    }

    pub fn talk_pressed(&mut self) {
        self.touch();
        if self.continuous.phase() != ContinuousPhase::Off {
            self.show_message("Continuous listening is on - use Pause/Resume", false);
            return;
        }
        if self.one_off.phase() != OneOffPhase::Idle {
            if self.config.talk_behavior == TalkBehavior::Toggle {
                match self.one_off.talk_press_toggle(false) {
                    OneOffOutcome::Cancelled => self.cancel_one_off_silent(),
                    OneOffOutcome::Finalizing => self.finalize_one_off(),
                    _ => {}
                }
            }
            return;
        }
        self.talk_pressed_at = Some(Instant::now());
        self.start_one_off(OneOffTriggerKind::Shortcut);
    }

    pub fn talk_released(&mut self) {
        if self.continuous.phase() != ContinuousPhase::Off {
            return;
        }
        if self.config.talk_behavior != TalkBehavior::PushToTalk {
            return;
        }
        let held_ms = self
            .talk_pressed_at
            .take()
            .map(|started| started.elapsed().as_millis() as u64)
            .unwrap_or(0);
        match self.one_off.talk_release(held_ms, TalkBehavior::PushToTalk) {
            OneOffOutcome::Cancelled => self.cancel_one_off_silent(),
            OneOffOutcome::TooShort => {
                self.cancel_one_off_silent();
                self.show_message("Too short", false);
            }
            OneOffOutcome::Finalizing => self.finalize_one_off(),
            _ => {}
        }
    }

    pub fn talk_once(&mut self) {
        self.touch();
        if self.continuous.phase() != ContinuousPhase::Off {
            self.show_message("Continuous listening is on - use Pause/Resume", false);
            return;
        }
        match self.one_off.phase() {
            OneOffPhase::Idle => self.start_one_off(OneOffTriggerKind::Toggle),
            OneOffPhase::Loading => {
                if self.one_off.talk_press_toggle(false) == OneOffOutcome::Cancelled {
                    self.cancel_one_off_silent();
                }
            }
            OneOffPhase::Listening => {
                if self.one_off.talk_press_toggle(false) == OneOffOutcome::Finalizing {
                    self.finalize_one_off();
                }
            }
            OneOffPhase::Finalizing | OneOffPhase::Inserting => {}
        }
    }

    pub fn mic_click(&mut self) {
        self.touch();
        match self.continuous.phase() {
            ContinuousPhase::Off => self.start_one_off(OneOffTriggerKind::MicClick),
            ContinuousPhase::Error => {
                if self.continuous.enabled() {
                    self.retry_continuous();
                } else {
                    let message = self
                        .continuous
                        .error()
                        .unwrap_or("Continuous listening stopped")
                        .to_string();
                    self.show_message(message, true);
                }
            }
            ContinuousPhase::Paused => {
                self.resume_from_pause();
            }
            _ => {
                match self.continuous.mic_left_click() {
                    Ok(ContinuousCommand::Off) => self.stop_continuous(true),
                    Ok(ContinuousCommand::Paused) => {
                        self.cancel_cont_phrase();
                    }
                    Ok(_) => {}
                    Err(error) => self.show_message(error.to_string(), false),
                }
                self.dirty = true;
            }
        }
    }

    pub fn start_one_off(&mut self, trigger: OneOffTriggerKind) {
        if self.continuous.phase() != ContinuousPhase::Off {
            return;
        }
        if self.one_off.phase() != OneOffPhase::Idle {
            match trigger {
                OneOffTriggerKind::MicClick => self.mic_click_one_off(),
                OneOffTriggerKind::Shortcut | OneOffTriggerKind::Toggle => {
                    match self.one_off.talk_press_toggle(false) {
                        OneOffOutcome::Cancelled => self.cancel_one_off_silent(),
                        OneOffOutcome::Finalizing => self.finalize_one_off(),
                        _ => {}
                    }
                }
            }
            return;
        }
        let Some(model) = self.active_model() else {
            let message = if self.installed_ids().is_empty() {
                "No model for this language"
            } else {
                "Model not installed"
            };
            self.show_message(message, true);
            self.reset_one_off_state();
            return;
        };
        let target = capture_target(Duration::from_millis(UI_TIMEOUT_MS));
        if target.state.blocks_dictation() {
            self.reset_one_off_state();
            if target.state == TargetState::Password {
                self.show_message("Password field - not listening", true);
            } else {
                self.show_message("No text field focused", true);
            }
            return;
        }
        let needs_loading = self
            .loaded_pack
            .as_ref()
            .is_none_or(|(pack_id, _)| pack_id != &model.pack_id);
        let outcome = match trigger {
            OneOffTriggerKind::MicClick => self.one_off.mic_click(needs_loading),
            OneOffTriggerKind::Shortcut | OneOffTriggerKind::Toggle => {
                self.one_off.start(needs_loading)
            }
        };
        if outcome != OneOffOutcome::Started {
            return;
        }
        let now = Instant::now();
        self.one_off_target = Some(target);
        self.one_off_started = now;
        self.one_off_speech_seen = false;
        self.one_off_samples = 0;
        self.one_off_pending_finalize = false;
        self.one_off_session_active = true;
        self.one_off_partial.clear();
        self.held_transcript = None;
        self.held_at = None;
        self.error_until = None;
        self.message = None;
        self.last_activity = now;
        self.asr.send(AsrCommand::BeginSession {
            target: model,
            engine: self.engine_config(),
            pre_roll: Vec::new(),
        });
        let boundary_ms = if self.config.auto_stop {
            self.config.silence_ms
        } else {
            0
        };
        self.audio.send(AudioCommand::Open {
            device_id: self.config.microphone.clone(),
            mode: AudioMode::Capture,
            boundary_ms,
        });
        self.dirty = true;
    }

    fn mic_click_one_off(&mut self) {
        match self.one_off.mic_click(false) {
            OneOffOutcome::Cancelled => self.cancel_one_off_silent(),
            OneOffOutcome::Finalizing => self.finalize_one_off(),
            _ => {}
        }
    }

    fn resume_from_pause(&mut self) {
        let reasons = self.continuous.auto_reasons();
        if reasons.focus_changed && !self.continuous.user_paused() {
            self.continuous.clear_focus_pause_on_user_action();
        }
        if self.continuous.user_paused() || !self.continuous.auto_reasons().any() {
            self.resume_continuous_user();
            return;
        }
        match self.continuous.resume_user() {
            Ok(ContinuousPhase::Arming) => {
                self.error_until = None;
                self.message = None;
                self.arm_continuous();
            }
            Ok(_) => {}
            Err(error) => self.show_message(error.to_string(), false),
        }
        self.dirty = true;
    }

    fn reset_one_off_state(&mut self) {
        self.one_off_target = None;
        self.one_off_session_active = false;
        self.one_off_pending_finalize = false;
        self.one_off_partial.clear();
        self.one_off_samples = 0;
        self.one_off_speech_seen = false;
    }

    fn cancel_one_off_silent(&mut self) {
        let phase = self.one_off.phase();
        if phase != OneOffPhase::Idle {
            self.one_off.cancel();
        }
        if matches!(
            phase,
            OneOffPhase::Loading | OneOffPhase::Listening | OneOffPhase::Finalizing
        ) || self.one_off_session_active
        {
            self.asr.send(AsrCommand::CancelSession);
        }
        if self.continuous.phase() == ContinuousPhase::Off && !self.meter_active {
            self.audio.send(AudioCommand::Close);
        }
        self.reset_one_off_state();
        self.message = None;
        self.dirty = true;
    }

    fn finalize_one_off(&mut self) {
        match self.one_off.phase() {
            OneOffPhase::Loading => {
                self.one_off_pending_finalize = true;
                return;
            }
            OneOffPhase::Listening => {
                if self.one_off.auto_stop() != OneOffOutcome::Finalizing {
                    return;
                }
            }
            OneOffPhase::Finalizing => {}
            OneOffPhase::Idle | OneOffPhase::Inserting => return,
        }
        if self.one_off_session_active {
            self.asr.send(AsrCommand::Finish);
        } else {
            self.one_off_pending_finalize = true;
        }
        self.audio.send(AudioCommand::Close);
        self.dirty = true;
    }

    pub fn enable_continuous(&mut self) -> bool {
        self.touch();
        let model_present = self.model_present();
        let indicator_available = self.config.mic_visible || self.tray_available;
        match self
            .continuous
            .enable(model_present, indicator_available, true)
        {
            Ok(()) => {
                self.cont_last = None;
                self.cont_last_target_key = None;
                self.error_until = None;
                self.message = None;
                self.arm_continuous();
                self.dirty = true;
                true
            }
            Err(error) => {
                self.show_message(error.to_string(), true);
                self.dirty = true;
                false
            }
        }
    }

    fn arm_continuous(&mut self) -> bool {
        let Some(model) = self.active_model() else {
            let message = if self.installed_ids().is_empty() {
                "No model for this language"
            } else {
                "Model not installed"
            };
            self.continuous.load_failed(message, false);
            self.close_cont_audio();
            self.show_message(message, true);
            self.dirty = true;
            return false;
        };
        self.asr.send(AsrCommand::Load {
            target: model,
            engine: self.engine_config(),
        });
        self.dirty = true;
        true
    }

    pub fn stop_continuous(&mut self, announce: bool) {
        let was_on = self.continuous.phase() != ContinuousPhase::Off;
        if was_on || self.continuous.enabled() {
            self.continuous.stop();
        }
        self.cancel_cont_phrase();
        self.audio.send(AudioCommand::Close);
        if announce && was_on {
            self.show_message("Continuous listening is off", false);
        }
        self.dirty = true;
    }

    pub fn pause_resume(&mut self) {
        self.touch();
        match self.continuous.phase() {
            ContinuousPhase::Off => {
                self.show_message("Continuous listening is off", false);
            }
            ContinuousPhase::Paused => {
                self.resume_from_pause();
            }
            ContinuousPhase::Error => {
                if self.continuous.enabled() {
                    self.retry_continuous();
                } else {
                    let message = self
                        .continuous
                        .error()
                        .unwrap_or("Continuous listening stopped")
                        .to_string();
                    self.show_message(message, true);
                }
            }
            _ => {
                self.continuous.pause_user();
                self.cancel_cont_phrase();
                self.show_message("Paused", false);
                self.dirty = true;
            }
        }
    }

    fn retry_continuous(&mut self) {
        match self.continuous.retry_after_error() {
            Ok(()) => {
                self.error_until = None;
                self.message = None;
                self.arm_continuous();
            }
            Err(error) => self.show_message(error.to_string(), true),
        }
        self.dirty = true;
    }

    fn resume_continuous_user(&mut self) {
        match self.continuous.resume_user() {
            Ok(ContinuousPhase::Arming) => {
                self.error_until = None;
                self.message = None;
                self.arm_continuous();
            }
            Ok(_) => {}
            Err(error) => self.show_message(error.to_string(), false),
        }
        self.dirty = true;
    }

    fn close_cont_audio(&mut self) {
        self.audio.send(AudioCommand::Close);
        self.meter_active = false;
        self.mic_level_db = None;
    }

    fn cancel_cont_phrase(&mut self) {
        if self.cont_session_active || self.cont_awaiting_final || self.cont_target.is_some() {
            self.asr.send(AsrCommand::CancelSession);
        }
        self.cont_session_active = false;
        self.cont_awaiting_final = false;
        self.cont_target = None;
        self.cont_target_key = None;
        self.cont_samples = 0;
        self.cont_partial.clear();
        self.cont_last_trailing_ms = 0;
        self.cont_ignoring = false;
        self.pre_roll.clear();
        self.next_ring.clear();
        self.next_onset = false;
        self.next_target = None;
        self.busy_ignoring = false;
        self.close_cont_audio();
        self.audio.send(AudioCommand::ResetGate);
        self.dirty = true;
    }

    pub fn switch_language(&mut self, code: &str) {
        if code == self.config.active_language {
            return;
        }
        let installed = self.installed_languages();
        if !installed.iter().any(|language| language == code) {
            return;
        }
        self.config.active_language = code.to_string();
        self.persist();
        self.touch();
        self.cancel_one_off_silent();
        self.continuous.begin_language_switch();
        self.cancel_cont_phrase();
        self.loaded_pack = None;
        self.asr.send(AsrCommand::Unload);
        if self.continuous.enabled() && self.continuous.phase() == ContinuousPhase::Arming {
            self.arm_continuous();
        }
        let label = catalog::language_label(code);
        self.show_message(format!("Language: {label}"), false);
        self.dirty = true;
    }

    pub fn next_language(&mut self) {
        let installed = self.installed_languages();
        let refs: Vec<&str> = installed.iter().map(String::as_str).collect();
        if let Some(next) = catalog::next_language(&self.config.active_language, &refs) {
            self.switch_language(&next);
        }
    }

    pub fn copy_last_transcript(&mut self) {
        let Some(text) = self.last_transcript() else {
            return;
        };
        match write_unicode_text(&text) {
            Ok(_) => self.show_message("Last transcript copied", false),
            Err(_) => self.show_message("Could not copy the last transcript", true),
        }
    }

    pub fn insert_last_transcript(&mut self) {
        let Some(text) = self.last_transcript() else {
            return;
        };
        if self.in_flight.is_some() {
            self.show_message("Wait for the current insertion to finish", false);
            return;
        }
        let target = capture_target(Duration::from_millis(UI_TIMEOUT_MS));
        if target.state.blocks_dictation() {
            if target.state == TargetState::Password {
                self.show_message("Password field - not listening", true);
            } else {
                self.show_message("No text field focused", true);
            }
            return;
        }
        self.next_insert(text.clone(), Some(target), InjectKind::Manual { text });
        self.dirty = true;
    }

    fn combine_phrases(&self, phrases: &[String]) -> String {
        let mut combined = String::new();
        for phrase in phrases {
            if combined.is_empty() {
                combined = phrase.clone();
            } else if self.config.space_between_phrases {
                let separator = phrase_separator(&combined, phrase, true);
                combined.push_str(separator);
                combined.push_str(phrase);
            } else {
                combined.push_str(phrase);
            }
        }
        combined
    }

    pub fn send_download(&self, command: DownloadCommand) {
        self.downloads.send(command);
    }

    pub fn import_model(&self, path: std::path::PathBuf) {
        self.downloads.send(DownloadCommand::Import(path));
    }

    pub fn tick(&mut self, now: Instant) {
        self.drain_audio(now);
        self.drain_asr(now);
        self.drain_injector(now);
        self.drain_downloads(now);
        self.drain_system(now);
        self.drain_ipc(now);
        self.check_timers(now);
    }

    fn drain_audio(&mut self, now: Instant) {
        while let Ok(event) = self.audio.rx.try_recv() {
            match event {
                AudioEvent::Opened {
                    device_label,
                    fallback,
                } => {
                    self.mic_device_label = device_label.clone();
                    if fallback && self.config.microphone != "default" {
                        self.audio_device_fallback = Some(device_label.clone());
                        self.show_message(
                            format!("Selected microphone unavailable - using {device_label}"),
                            false,
                        );
                    } else {
                        self.audio_device_fallback = None;
                    }
                    self.last_activity = now;
                }
                AudioEvent::OpenFailed { message } => {
                    crate::logging::error(format!("Microphone could not be opened: {message}"));
                    self.meter_active = false;
                    self.mic_level_db = None;
                    if self.continuous.phase() != ContinuousPhase::Off {
                        self.continuous.load_failed("Microphone disconnected", true);
                        self.cancel_cont_phrase();
                        self.close_cont_audio();
                        self.show_message("Microphone disconnected", true);
                    } else {
                        self.cancel_one_off_silent();
                        self.show_message("Microphone disconnected", true);
                    }
                }
                AudioEvent::StreamError(message) => {
                    crate::logging::error(format!("Microphone stream error: {message}"));
                    self.meter_active = false;
                    self.mic_level_db = None;
                    if self.continuous.phase() != ContinuousPhase::Off {
                        self.continuous.load_failed("Microphone disconnected", true);
                        self.cancel_cont_phrase();
                        self.close_cont_audio();
                        self.show_message("Microphone disconnected", true);
                    } else {
                        self.cancel_one_off_silent();
                        self.show_message("Microphone disconnected", true);
                    }
                }
                AudioEvent::Frame(frame) => {
                    if self.meter_active {
                        self.mic_level_db = Some(frame.rms_db);
                        self.dirty = true;
                    } else if self.continuous.phase() != ContinuousPhase::Off {
                        self.handle_continuous_frame(&frame, now);
                    } else {
                        self.handle_one_off_frame(&frame, now);
                    }
                }
                AudioEvent::Meter(level) => {
                    if self.meter_active {
                        self.mic_level_db = Some(level);
                        self.dirty = true;
                    }
                }
                AudioEvent::Closed => {}
            }
        }
    }

    fn handle_one_off_frame(&mut self, frame: &crate::audio::AudioFrame, now: Instant) {
        let phase = self.one_off.phase();
        if !matches!(phase, OneOffPhase::Loading | OneOffPhase::Listening) {
            return;
        }
        if frame.signal == voice2type_core::gate::GateSignal::Onset {
            self.one_off_speech_seen = true;
        }
        if self.one_off_samples < MAX_UTTERANCE_SAMPLES {
            self.asr.send(AsrCommand::Push(frame.pcm.to_vec()));
            self.one_off_samples += FRAME_SAMPLES;
        }
        if phase == OneOffPhase::Listening
            && frame.signal == voice2type_core::gate::GateSignal::Boundary
            && self.config.auto_stop
        {
            self.finalize_one_off();
            return;
        }
        if self.one_off_samples >= MAX_UTTERANCE_SAMPLES {
            self.finalize_one_off();
            return;
        }
        if !self.one_off_speech_seen
            && now.duration_since(self.one_off_started)
                >= Duration::from_millis(PRE_SPEECH_TIMEOUT_MS)
        {
            self.cancel_one_off_silent();
        }
    }

    fn handle_continuous_frame(&mut self, frame: &crate::audio::AudioFrame, now: Instant) {
        let phase = self.continuous.phase();
        match phase {
            ContinuousPhase::Active => {
                if self.cont_ignoring {
                    if frame.signal == voice2type_core::gate::GateSignal::Boundary {
                        self.cont_ignoring = false;
                        self.audio.send(AudioCommand::ResetGate);
                        self.pre_roll.clear();
                    }
                    return;
                }
                self.pre_roll.extend_from_slice(&frame.pcm);
                if self.pre_roll.len() > PRE_ROLL_SAMPLES {
                    let excess = self.pre_roll.len() - PRE_ROLL_SAMPLES;
                    self.pre_roll.drain(..excess);
                }
                if frame.signal == voice2type_core::gate::GateSignal::Onset {
                    self.start_continuous_phrase(frame, now);
                }
            }
            ContinuousPhase::PhraseCapturing => {
                if self.cont_samples < MAX_UTTERANCE_SAMPLES {
                    self.asr.send(AsrCommand::Push(frame.pcm.to_vec()));
                    self.cont_samples += FRAME_SAMPLES;
                }
                self.cont_last_trailing_ms = frame.trailing_ms;
                if frame.signal == voice2type_core::gate::GateSignal::Boundary
                    || self.cont_samples >= MAX_UTTERANCE_SAMPLES
                {
                    self.finalize_continuous_phrase();
                }
            }
            ContinuousPhase::PhraseFinalizing | ContinuousPhase::Inserting => {
                self.next_ring.extend_from_slice(&frame.pcm);
                if self.next_ring.len() > NEXT_PHRASE_RING_SAMPLES {
                    let excess = self.next_ring.len() - NEXT_PHRASE_RING_SAMPLES;
                    self.next_ring.drain(..excess);
                }
                if frame.signal == voice2type_core::gate::GateSignal::Onset
                    && !self.next_onset
                    && !self.busy_ignoring
                {
                    let target = capture_target(Duration::from_millis(UI_TIMEOUT_MS));
                    if target.state == TargetState::Password {
                        self.continuous.auto_pause(AutoPauseReason::Password);
                        self.password_detected = true;
                        self.cancel_cont_phrase();
                        self.show_message("Paused - password field", false);
                    } else if target.state.blocks_dictation() {
                        self.busy_ignoring = true;
                        self.next_onset = false;
                        self.next_target = None;
                    } else {
                        self.next_onset = true;
                        self.next_target = Some(target);
                    }
                }
            }
            _ => {}
        }
    }

    fn start_continuous_phrase(&mut self, frame: &crate::audio::AudioFrame, now: Instant) {
        let Some(model) = self.active_model() else {
            self.continuous
                .fail_permanently("No model for this language");
            self.cancel_cont_phrase();
            self.show_message("No model for this language", true);
            return;
        };
        let target = capture_target(Duration::from_millis(UI_TIMEOUT_MS));
        if target.state == TargetState::Password {
            self.continuous.auto_pause(AutoPauseReason::Password);
            self.password_detected = true;
            self.pre_roll.clear();
            self.audio.send(AudioCommand::Close);
            self.show_message("Paused - password field", false);
            self.dirty = true;
            return;
        }
        if target.state.blocks_dictation() {
            self.cont_ignoring = true;
            self.pre_roll.clear();
            self.show_message("No text field focused", false);
            return;
        }
        let key = Self::target_key(&target);
        if !self.continuous.phrase_onset(Some(key.clone())) {
            return;
        }
        let pre_roll: Vec<f32> = self.pre_roll.drain(..).collect();
        let _ = frame;
        self.cont_target = Some(target);
        self.cont_target_key = Some(key);
        self.cont_samples = 0;
        self.cont_session_active = true;
        self.cont_awaiting_final = false;
        self.cont_partial.clear();
        self.cont_last_trailing_ms = 0;
        self.message = None;
        self.next_ring.clear();
        self.next_onset = false;
        self.next_target = None;
        self.busy_ignoring = false;
        self.last_activity = now;
        self.asr.send(AsrCommand::BeginSession {
            target: model,
            engine: self.engine_config(),
            pre_roll,
        });
        self.dirty = true;
    }

    fn finalize_continuous_phrase(&mut self) {
        if self.continuous.phase() != ContinuousPhase::PhraseCapturing {
            return;
        }
        if !self.continuous.phrase_boundary() {
            return;
        }
        if self.cont_session_active {
            self.asr.send(AsrCommand::Finish);
        }
        self.cont_session_active = false;
        self.cont_awaiting_final = true;
        self.cont_last_trailing_ms = 0;
        self.pre_roll.clear();
        self.audio.send(AudioCommand::ResetGate);
        self.dirty = true;
    }

    fn handle_continuous_partial(&mut self, text: String, eou: Option<f32>) {
        self.cont_partial = text;
        if self.continuous.phase() == ContinuousPhase::PhraseCapturing
            && eou.is_some_and(|p| p >= 0.5)
            && self.cont_last_trailing_ms >= EO_U_EARLY_SILENCE_MS
        {
            self.finalize_continuous_phrase();
        }
        self.dirty = true;
    }

    fn handle_continuous_final(&mut self, text: String) {
        self.cont_awaiting_final = false;
        if !self.continuous.enabled()
            || self.continuous.phase() != ContinuousPhase::PhraseFinalizing
        {
            self.cont_target = None;
            self.cont_target_key = None;
            self.cont_partial.clear();
            return;
        }
        let valid = match &self.cont_target {
            Some(target) => recheck_target(target, Duration::from_millis(UI_TIMEOUT_MS)).valid,
            None => true,
        };
        let target_key = self.cont_target_key.clone();
        let target_snapshot = self.cont_target.take();
        self.cont_target_key = None;
        let command = self.continuous.phrase_finalized(&text, valid);
        match command {
            ContinuousCommand::Insert { text, .. } => {
                let mut to_type = text.clone();
                if valid
                    && self.config.space_between_phrases
                    && let (Some(previous), Some(previous_key)) = (
                        self.cont_last.as_deref(),
                        self.cont_last_target_key.as_deref(),
                    )
                    && Some(previous_key) == target_key.as_deref()
                {
                    let separator = phrase_separator(previous, &to_type, true);
                    if !separator.is_empty() {
                        to_type = format!("{separator}{to_type}");
                    }
                }
                self.cont_partial = text.clone();
                self.next_insert(
                    to_type,
                    target_snapshot,
                    InjectKind::Continuous {
                        phrase: text,
                        target_key,
                    },
                );
            }
            ContinuousCommand::EmptyPhrase => {
                self.cont_partial.clear();
                self.after_continuous_cycle();
            }
            ContinuousCommand::Paused => {
                self.cont_partial.clear();
                self.cancel_cont_phrase();
                let message = if self.continuous.phase() == ContinuousPhase::Error {
                    self.continuous.error().unwrap_or("Paused").to_string()
                } else if self.continuous.auto_reasons().focus_changed
                    && !self.continuous.user_paused()
                {
                    "Focus changed - paused".to_string()
                } else {
                    self.continuous
                        .pause_label()
                        .unwrap_or_else(|| "Paused".to_string())
                };
                self.show_message(message, false);
            }
            ContinuousCommand::Active => {
                self.cont_partial.clear();
                self.after_continuous_cycle();
            }
            ContinuousCommand::Off => {
                self.cont_partial.clear();
            }
        }
        self.dirty = true;
    }

    fn after_continuous_cycle(&mut self) {
        self.audio.send(AudioCommand::ResetGate);
        if self.continuous.phase() == ContinuousPhase::Active && self.continuous.enabled() {
            self.maybe_start_queued_phrase();
            self.drain_pending_continuous_phrases();
        } else if self.continuous.phase() == ContinuousPhase::Paused {
            self.close_cont_audio();
        }
        self.dirty = true;
    }

    fn maybe_start_queued_phrase(&mut self) {
        if self.continuous.phase() != ContinuousPhase::Active || !self.continuous.enabled() {
            self.next_ring.clear();
            self.next_onset = false;
            self.next_target = None;
            self.busy_ignoring = false;
            return;
        }
        if !self.next_onset {
            self.next_ring.clear();
            return;
        }
        let Some(target) = self.next_target.take() else {
            self.next_onset = false;
            self.next_ring.clear();
            return;
        };
        let Some(model) = self.active_model() else {
            self.continuous
                .fail_permanently("No model for this language");
            self.next_ring.clear();
            self.next_onset = false;
            self.close_cont_audio();
            self.show_message("No model for this language", true);
            return;
        };
        let pre_roll = std::mem::take(&mut self.next_ring);
        self.next_onset = false;
        self.busy_ignoring = false;
        let key = Self::target_key(&target);
        if !self.continuous.phrase_onset(Some(key.clone())) {
            return;
        }
        self.cont_target = Some(target);
        self.cont_target_key = Some(key);
        self.cont_samples = 0;
        self.cont_session_active = true;
        self.cont_awaiting_final = false;
        self.cont_partial.clear();
        self.cont_last_trailing_ms = 0;
        self.asr.send(AsrCommand::BeginSession {
            target: model,
            engine: self.engine_config(),
            pre_roll,
        });
    }

    fn drain_pending_continuous_phrases(&mut self) {
        if self.in_flight.is_some()
            || self.one_off.phase() != OneOffPhase::Idle
            || self.meter_active
        {
            return;
        }
        if !matches!(
            self.continuous.phase(),
            ContinuousPhase::Active | ContinuousPhase::PhraseCapturing
        ) {
            return;
        }
        let pending = self.continuous.take_pending_phrases();
        if pending.is_empty() {
            return;
        }
        let target = capture_target(Duration::from_millis(UI_TIMEOUT_MS));
        if target.state.blocks_dictation() {
            let mut overflow = false;
            for phrase in pending {
                if self.continuous.enqueue_pending_phrase(phrase).is_err() {
                    overflow = true;
                    break;
                }
            }
            if overflow {
                self.continuous
                    .fail_permanently("Too many phrases are waiting");
                self.cancel_cont_phrase();
                self.show_message("Too many phrases are waiting", true);
            } else if target.state == TargetState::Password {
                self.show_message("Password field - not listening", false);
            } else {
                self.show_message("No text field focused", false);
            }
            return;
        }
        let combined = self.combine_phrases(&pending);
        if combined.is_empty() {
            return;
        }
        self.held_transcript = Some(combined.clone());
        self.held_at = Some(Instant::now());
        self.next_insert(
            combined.clone(),
            Some(target),
            InjectKind::Manual { text: combined },
        );
        self.dirty = true;
    }

    fn drain_asr(&mut self, now: Instant) {
        while let Ok(event) = self.asr.rx.try_recv() {
            match event {
                AsrEvent::Loaded {
                    pack_id,
                    language,
                    chunk_ms: _,
                } => {
                    self.loaded_pack = Some((pack_id, language));
                    self.last_activity = now;
                    self.dirty = true;
                    if self.continuous.enabled()
                        && self.continuous.phase() == ContinuousPhase::Arming
                    {
                        let phase = self.continuous.load_ready();
                        if phase == ContinuousPhase::Active {
                            self.message = None;
                            self.pre_roll.clear();
                            self.audio.send(AudioCommand::Open {
                                device_id: self.config.microphone.clone(),
                                mode: AudioMode::Capture,
                                boundary_ms: self.config.phrase_pause_ms,
                            });
                            self.drain_pending_continuous_phrases();
                        }
                    }
                }
                AsrEvent::LoadFailed {
                    pack_id: _,
                    language: _,
                    message,
                } => {
                    crate::logging::error(format!("Model could not be loaded: {message}"));
                    self.loaded_pack = None;
                    if self.continuous.phase() != ContinuousPhase::Off || self.continuous.enabled()
                    {
                        self.continuous
                            .load_failed("Could not load the speech model", false);
                        self.cancel_cont_phrase();
                        self.show_message("Could not load the speech model", true);
                    }
                    if matches!(
                        self.one_off.phase(),
                        OneOffPhase::Loading | OneOffPhase::Listening
                    ) {
                        self.one_off.loading_failed(message);
                        self.cancel_one_off_silent();
                        self.show_message("Could not load the speech model", true);
                    }
                    self.dirty = true;
                }
                AsrEvent::SessionReady {
                    language: _,
                    preview,
                } => {
                    self.last_activity = now;
                    if self.continuous.phase() == ContinuousPhase::PhraseCapturing
                        || self.continuous.phase() == ContinuousPhase::PhraseFinalizing
                    {
                        if !preview.is_empty() {
                            self.cont_partial = preview;
                        }
                    } else if self.one_off.phase() == OneOffPhase::Loading {
                        self.one_off.model_ready();
                        self.one_off_session_active = true;
                        if !preview.is_empty() {
                            self.one_off_partial = preview;
                        }
                        if self.one_off_pending_finalize {
                            self.one_off_pending_finalize = false;
                            self.finalize_one_off();
                        }
                    } else if matches!(
                        self.one_off.phase(),
                        OneOffPhase::Listening | OneOffPhase::Finalizing
                    ) {
                        self.one_off_session_active = true;
                        if !preview.is_empty() {
                            self.one_off_partial = preview;
                        }
                    }
                    self.dirty = true;
                }
                AsrEvent::Partial { text, eou } => {
                    self.last_activity = now;
                    if self.continuous.phase() != ContinuousPhase::Off {
                        self.handle_continuous_partial(text, eou);
                    } else if matches!(
                        self.one_off.phase(),
                        OneOffPhase::Loading | OneOffPhase::Listening | OneOffPhase::Finalizing
                    ) {
                        self.one_off_partial = text;
                        self.dirty = true;
                    }
                }
                AsrEvent::Final {
                    text,
                    audio_seconds: _,
                } => {
                    self.last_activity = now;
                    if self.continuous.phase() != ContinuousPhase::Off {
                        self.handle_continuous_final(text);
                    } else if self.one_off.phase() == OneOffPhase::Finalizing {
                        self.one_off_session_active = false;
                        let valid = match &self.one_off_target {
                            Some(target) => {
                                recheck_target(target, Duration::from_millis(UI_TIMEOUT_MS)).valid
                            }
                            None => false,
                        };
                        let target_snapshot = self.one_off_target.clone();
                        let outcome = self.one_off.finalized(&text, valid);
                        match outcome {
                            OneOffOutcome::Finalizing => {
                                self.one_off_partial = text.clone();
                                self.next_insert(
                                    text.clone(),
                                    target_snapshot,
                                    InjectKind::OneOff { text },
                                );
                            }
                            OneOffOutcome::KeptPending => {
                                self.held_transcript = Some(text);
                                self.held_at = Some(now);
                                self.reset_one_off_state();
                                self.show_message("Kept as pending", false);
                            }
                            OneOffOutcome::Empty | OneOffOutcome::Ignored => {
                                self.reset_one_off_state();
                                self.message = None;
                            }
                            _ => {
                                self.reset_one_off_state();
                            }
                        }
                        self.audio.send(AudioCommand::Close);
                    }
                    self.dirty = true;
                }
                AsrEvent::SessionFailed { message } => {
                    crate::logging::error(format!("Recognition session failed: {message}"));
                    if self.continuous.phase() != ContinuousPhase::Off {
                        self.continuous.load_failed("Recognition failed", true);
                        self.cancel_cont_phrase();
                        self.show_message("Recognition failed", true);
                    } else {
                        self.cancel_one_off_silent();
                        self.show_message("Recognition failed", true);
                    }
                    self.dirty = true;
                }
                AsrEvent::Unloaded => {
                    self.loaded_pack = None;
                    self.last_activity = now;
                    self.dirty = true;
                }
            }
        }
    }

    fn drain_injector(&mut self, now: Instant) {
        while let Ok(outcome) = self.injector.rx.try_recv() {
            self.handle_inject_outcome(outcome, now);
        }
    }

    fn blocked_message(reason: Option<&str>, fallback: &str) -> String {
        match reason {
            Some(value) if value.to_lowercase().contains("administrator") => {
                "Run Voice2Type as administrator or copy manually".to_string()
            }
            Some(value) if value.to_lowercase().contains("shortcut modifiers") => {
                "Shortcut modifiers are still held".to_string()
            }
            _ => fallback.to_string(),
        }
    }

    fn handle_inject_outcome(&mut self, outcome: InjectOutcome, now: Instant) {
        let Some(flight) = self.in_flight.as_ref() else {
            return;
        };
        if flight.id != outcome.id {
            return;
        }
        let Some(flight) = self.in_flight.take() else {
            return;
        };
        let reason = outcome.blocked_reason.clone();
        match flight.kind {
            InjectKind::OneOff { text } => {
                let result = self.one_off.insertion_complete(&text, outcome.inserted);
                self.reset_one_off_state();
                self.held_transcript = Some(text.clone());
                self.held_at = Some(now);
                if result == OneOffOutcome::Inserted {
                    self.message = None;
                    self.error_until = None;
                } else {
                    let message = if reason
                        .as_deref()
                        .is_some_and(|value| value.to_lowercase().contains("administrator"))
                    {
                        "Target is running as administrator - copy or run Voice2Type as administrator"
                            .to_string()
                    } else if let Some(reason) = reason {
                        Self::blocked_message(Some(&reason), "Kept as pending")
                    } else {
                        "Kept as pending".to_string()
                    };
                    self.show_message(message, true);
                }
            }
            InjectKind::Continuous { phrase, target_key } => {
                if outcome.inserted {
                    self.cont_last = Some(phrase.clone());
                    self.cont_last_target_key = target_key;
                    self.held_transcript = Some(phrase);
                    self.held_at = Some(now);
                    self.cont_partial.clear();
                    let phase = self.continuous.insertion_complete(true);
                    if phase == ContinuousPhase::Active {
                        self.after_continuous_cycle();
                    } else if phase == ContinuousPhase::Paused {
                        self.close_cont_audio();
                    }
                } else {
                    self.cont_partial.clear();
                    let _ = self.continuous.enqueue_pending_phrase(phrase.clone());
                    self.held_transcript = Some(phrase);
                    self.held_at = Some(now);
                    let phase = self.continuous.insertion_complete(false);
                    let message = if reason
                        .as_deref()
                        .is_some_and(|value| value.to_lowercase().contains("administrator"))
                    {
                        "Target is running as administrator - paused".to_string()
                    } else if let Some(reason) = reason {
                        Self::blocked_message(Some(&reason), "Insertion failed")
                    } else {
                        "Insertion failed".to_string()
                    };
                    self.show_message(message, true);
                    if phase == ContinuousPhase::Error {
                        self.close_cont_audio();
                        self.next_ring.clear();
                        self.next_onset = false;
                        self.next_target = None;
                    }
                }
            }
            InjectKind::Manual { text } => {
                if outcome.inserted {
                    self.message = None;
                    self.held_transcript = Some(text);
                    self.held_at = Some(now);
                } else if let Some(reason) = reason {
                    let message = Self::blocked_message(Some(&reason), "Kept as pending");
                    self.show_message(message, false);
                } else {
                    self.show_message("Insertion failed", true);
                }
            }
        }
        self.last_activity = now;
        self.dirty = true;
    }

    fn drain_downloads(&mut self, _now: Instant) {
        while let Ok(event) = self.downloads.rx.try_recv() {
            match event {
                DownloadEvent::Update { rows, registry } => {
                    self.rows = rows;
                    self.registry = registry;
                    let present = self.model_present();
                    if self.continuous.enabled()
                        && self.continuous.phase() != ContinuousPhase::Error
                        && !present
                    {
                        self.continuous
                            .fail_permanently("No model for this language");
                        self.cancel_cont_phrase();
                        self.show_message("No model for this language", true);
                    }
                    if self.continuous.phase() == ContinuousPhase::Error
                        && !self.continuous.enabled()
                        && self.continuous.error() == Some("No model for this language")
                        && present
                    {
                        self.continuous.stop();
                    }
                    self.dirty = true;
                }
                DownloadEvent::Notice { message, error } => {
                    if error {
                        crate::logging::error(format!("Model operation failed: {message}"));
                    } else {
                        crate::logging::info(message.clone());
                    }
                    self.show_message(message, error);
                }
            }
        }
    }

    fn drain_system(&mut self, now: Instant) {
        let Some(rx) = self.system_rx.clone() else {
            return;
        };
        while let Ok(event) = rx.try_recv() {
            match event {
                SystemEvent::Locked => {
                    self.continuous.auto_pause(AutoPauseReason::Lock);
                    self.cancel_cont_phrase();
                    self.cancel_one_off_silent();
                    self.dirty = true;
                }
                SystemEvent::Suspended => {
                    self.continuous.auto_pause(AutoPauseReason::Sleep);
                    self.cancel_cont_phrase();
                    self.cancel_one_off_silent();
                    self.dirty = true;
                }
                SystemEvent::Unlocked => {
                    self.resume_after_auto(AutoPauseReason::Lock);
                }
                SystemEvent::Resumed => {
                    self.resume_after_auto(AutoPauseReason::Sleep);
                    self.refresh_devices();
                }
                SystemEvent::DeviceChanged => {
                    self.refresh_devices();
                    if self.continuous.phase() == ContinuousPhase::Error
                        && self.continuous.enabled()
                        && self.continuous.error() == Some("Microphone disconnected")
                    {
                        self.retry_continuous();
                    }
                }
                SystemEvent::SessionEnding => {
                    self.ui_command = Some(UiCommand::Quit);
                    self.dirty = true;
                }
            }
        }
        let _ = now;
    }

    fn resume_after_auto(&mut self, reason: AutoPauseReason) {
        let phase = self.continuous.auto_clear(reason);
        if phase == ContinuousPhase::Arming && self.continuous.enabled() {
            self.arm_continuous();
        }
        self.dirty = true;
    }

    fn drain_ipc(&mut self, now: Instant) {
        let Some(rx) = self.ipc_rx.clone() else {
            return;
        };
        while let Ok(command) = rx.try_recv() {
            match command {
                IpcCommand::OpenSettings => {
                    self.ui_command = Some(UiCommand::OpenSettings);
                }
                IpcCommand::Talk => self.talk_once(),
                IpcCommand::TogglePauseContinuous => self.pause_resume(),
                IpcCommand::ToggleMicVisibility => self.toggle_mic_visibility(),
                IpcCommand::NextLanguage => self.next_language(),
                IpcCommand::Quit => {
                    self.ui_command = Some(UiCommand::Quit);
                }
                IpcCommand::Ping => {}
            }
            self.last_activity = now;
            self.dirty = true;
        }
    }

    fn check_timers(&mut self, now: Instant) {
        if let Some(message) = &self.message
            && message.expires_at <= now
        {
            self.message = None;
            self.dirty = true;
        }
        if let Some(until) = self.error_until
            && until <= now
        {
            self.error_until = None;
            self.dirty = true;
        }
        if let Some(at) = self.held_at
            && now.duration_since(at) >= Duration::from_secs(PENDING_EXPIRY_SECONDS)
        {
            self.held_at = None;
            self.held_transcript = None;
            self.one_off.clear_pending();
            self.dirty = true;
        }
        if self.startup_resume_pending
            && now.duration_since(self.started_at) >= Duration::from_secs(2)
        {
            self.startup_resume_pending = false;
            if self.config.resume_continuous
                && self.config.onboarding_complete
                && self.continuous.phase() == ContinuousPhase::Off
            {
                self.enable_continuous();
            }
            self.dirty = true;
        }
        if matches!(
            self.continuous.phase(),
            ContinuousPhase::Active | ContinuousPhase::PhraseCapturing
        ) && now.duration_since(self.last_password_poll)
            >= Duration::from_millis(PASSWORD_POLL_MS)
        {
            self.last_password_poll = now;
            match focused_password(Duration::from_millis(40)) {
                Some(true)
                    if !self.password_detected || !self.continuous.auto_reasons().password =>
                {
                    self.password_detected = true;
                    self.continuous.auto_pause(AutoPauseReason::Password);
                    self.cancel_cont_phrase();
                    self.show_message("Paused - password field", false);
                }
                Some(true) => {}
                Some(false) if self.continuous.auto_reasons().password => {
                    self.password_detected = false;
                    self.resume_after_auto(AutoPauseReason::Password);
                }
                Some(false) => {}
                None => {}
            }
        }
        if self.continuous.phase() == ContinuousPhase::Paused
            && self.continuous.auto_reasons().password
            && !self.continuous.user_paused()
            && now.duration_since(self.last_password_poll)
                >= Duration::from_millis(PASSWORD_POLL_MS)
        {
            self.last_password_poll = now;
            if focused_password(Duration::from_millis(40)) != Some(true) {
                self.password_detected = false;
                self.resume_after_auto(AutoPauseReason::Password);
            }
        }
        let idle_minutes = self.config.idle_unload_minutes;
        let continuous_busy = matches!(
            self.continuous.phase(),
            ContinuousPhase::Arming
                | ContinuousPhase::Active
                | ContinuousPhase::PhraseCapturing
                | ContinuousPhase::PhraseFinalizing
                | ContinuousPhase::Inserting
        );
        if self.loaded_pack.is_some()
            && !continuous_busy
            && self.one_off.phase() == OneOffPhase::Idle
            && self.in_flight.is_none()
            && idle_minutes != u32::MAX
        {
            let limit = Duration::from_secs(u64::from(idle_minutes) * 60);
            if now.duration_since(self.last_activity) >= limit {
                self.asr.send(AsrCommand::Unload);
                self.loaded_pack = None;
                self.last_activity = now;
                self.dirty = true;
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.cancel_one_off_silent();
        self.continuous.stop();
        self.cancel_cont_phrase();
        self.audio.send(AudioCommand::Shutdown);
        self.asr.send(AsrCommand::Shutdown);
        self.injector.send(InjectCommand::Shutdown);
        self.downloads.send(DownloadCommand::Shutdown);
        self.meter_active = false;
    }

    pub fn device_fallback_note(&self) -> Option<String> {
        self.audio_device_fallback.clone()
    }

    pub fn mic_device_label(&self) -> &str {
        &self.mic_device_label
    }

    pub fn keyboard_event(
        &mut self,
        state: HotkeyState,
        action: voice2type_core::shortcut::ShortcutAction,
    ) {
        use voice2type_core::shortcut::ShortcutAction;
        match action {
            ShortcutAction::Talk => match state {
                HotkeyState::Pressed => self.talk_pressed(),
                HotkeyState::Released => self.talk_released(),
            },
            ShortcutAction::PauseResume => {
                if state == HotkeyState::Pressed {
                    self.pause_resume();
                }
            }
            ShortcutAction::ToggleMic => {
                if state == HotkeyState::Pressed {
                    self.toggle_mic_visibility();
                }
            }
            ShortcutAction::SwitchLanguage => {
                if state == HotkeyState::Pressed {
                    self.next_language();
                }
            }
            ShortcutAction::OpenSettings => {
                if state == HotkeyState::Pressed {
                    self.ui_command = Some(UiCommand::OpenSettings);
                    self.dirty = true;
                }
            }
        }
    }
}

pub enum OneOffTriggerKind {
    Shortcut,
    Toggle,
    MicClick,
}

use voice2type_core::config::Config;
use voice2type_core::i18n::{t, tf};
use voice2type_core::shortcut::{Platform, ShortcutBinding, ShortcutError};

use crate::overlay::LanguageOption;

pub const SILENCE_OPTIONS_MS: [u32; 7] = [600, 800, 1000, 1200, 1500, 2000, 3000];
pub const PHRASE_PAUSE_OPTIONS_MS: [u32; 7] = [600, 700, 800, 900, 1000, 1200, 1500];
pub const IDLE_UNLOAD_OPTIONS_MIN: [u32; 8] = [0, 1, 5, 10, 15, 30, 60, 120];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicDeviceOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadRowStatus {
    NotInstalled,
    Queued,
    Downloading {
        downloaded: u64,
        total: u64,
        speed_bps: u64,
        eta_secs: Option<u64>,
    },
    Paused {
        downloaded: u64,
        total: u64,
    },
    Verifying,
    Installing,
    Installed {
        verified: bool,
    },
    Error {
        message: String,
    },
}

impl DownloadRowStatus {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::Downloading { .. }
                | Self::Verifying
                | Self::Installing
                | Self::Paused { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LanguageRowSnapshot {
    pub pack_id: String,
    pub file_name: String,
    pub compressed_size: u64,
    pub coverage_label: String,
    pub coverage_note: String,
    pub languages: Vec<String>,
    pub status: DownloadRowStatus,
    pub is_local: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutRowSnapshot {
    pub action: ShortcutBinding,
    pub action_kind: voice2type_core::shortcut::ShortcutAction,
    pub rendered: String,
    pub active: bool,
    pub suggested: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutConflict {
    pub action: voice2type_core::shortcut::ShortcutAction,
    pub chord: String,
    pub message: String,
    pub retryable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SystemStatusSnapshot {
    pub microphone: String,
    pub accessibility: String,
    pub model: String,
    pub password_pause: String,
    pub theme_dark: bool,
    pub theme_label: String,
    pub autostart_available: bool,
    pub autostart_note: Option<String>,
    pub continuous_label: String,
    pub continuous_on: bool,
    pub tray_available: bool,
    pub overlay_available: bool,
    pub mic_devices: Vec<MicDeviceOption>,
    pub mic_level_db: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSnapshot {
    pub config: Config,
    pub platform: Platform,
    pub installed_languages: Vec<LanguageOption>,
    pub active_language_installed: bool,
    pub active_language_provider: Option<String>,
    pub shortcuts: Vec<ShortcutRowSnapshot>,
    pub conflict: Option<ShortcutConflict>,
    pub rows: Vec<LanguageRowSnapshot>,
    pub system: SystemStatusSnapshot,
    pub partials_exist: bool,
    pub message: Option<String>,
    pub space_between_phrases: bool,
    pub default_shortcuts: bool,
}

impl Default for SettingsSnapshot {
    fn default() -> Self {
        Self {
            config: Config::default(),
            platform: Platform::Windows,
            installed_languages: Vec::new(),
            active_language_installed: false,
            active_language_provider: None,
            shortcuts: Vec::new(),
            conflict: None,
            rows: Vec::new(),
            system: SystemStatusSnapshot {
                microphone: t("Unavailable").to_string(),
                accessibility: t("Unknown").to_string(),
                model: t("No language installed").to_string(),
                password_pause: t("Available").to_string(),
                theme_dark: false,
                theme_label: t("Light").to_string(),
                autostart_available: true,
                autostart_note: None,
                continuous_label: t("Off").to_string(),
                continuous_on: false,
                tray_available: true,
                overlay_available: true,
                mic_devices: Vec::new(),
                mic_level_db: None,
            },
            partials_exist: false,
            message: None,
            space_between_phrases: true,
            default_shortcuts: true,
        }
    }
}

impl SettingsSnapshot {
    pub fn rendered_shortcut(&self, action: voice2type_core::shortcut::ShortcutAction) -> String {
        self.shortcuts
            .iter()
            .find(|row| row.action_kind == action)
            .map(|row| row.rendered.clone())
            .unwrap_or_else(|| t("Disabled - Record").to_string())
    }
}

pub fn binding_from_config_field(
    config: &Config,
    field: &str,
    platform: Platform,
) -> ShortcutBinding {
    let raw = match field {
        "talk_shortcut" => &config.talk_shortcut,
        "pause_shortcut" => &config.pause_shortcut,
        "toggle_mic_shortcut" => &config.toggle_mic_shortcut,
        "switch_language_shortcut" => &config.switch_language_shortcut,
        "open_settings_shortcut" => &config.open_settings_shortcut,
        _ => "",
    };
    match voice2type_core::shortcut::parse_config_binding(raw, platform) {
        Some(shortcut) => ShortcutBinding::enabled(shortcut),
        None => ShortcutBinding::disabled(),
    }
}

pub fn conflict_from_error(
    action: voice2type_core::shortcut::ShortcutAction,
    chord: String,
    error: &ShortcutError,
    platform: Platform,
) -> ShortcutConflict {
    let message = match error {
        ShortcutError::Conflict(value) => {
            let display = Shortcut::parse(value)
                .map(|parsed| parsed.display(platform))
                .unwrap_or_else(|| value.clone());
            tf(
                "{chord} is already used by another app or reserved by the system",
                &[("chord", &display)],
            )
        }
        other => other.message(),
    };
    let retryable = matches!(error, ShortcutError::Conflict(_));
    ShortcutConflict {
        action,
        chord,
        message,
        retryable,
    }
}

use voice2type_core::shortcut::Shortcut;

#[derive(Clone, Debug, PartialEq)]
pub struct OnboardingSnapshot {
    pub config: Config,
    pub platform: Platform,
    pub rows: Vec<LanguageRowSnapshot>,
    pub installed_ids: Vec<String>,
    pub installed_languages: Vec<String>,
    pub mic_devices: Vec<MicDeviceOption>,
    pub mic_level_db: Option<f32>,
    pub testing_microphone: bool,
    pub autostart_available: bool,
    pub autostart_note: Option<String>,
    pub talk_registered: bool,
    pub talk_conflict: Option<String>,
}

impl Default for OnboardingSnapshot {
    fn default() -> Self {
        Self {
            config: Config::default(),
            platform: Platform::Windows,
            rows: Vec::new(),
            installed_ids: Vec::new(),
            installed_languages: Vec::new(),
            mic_devices: Vec::new(),
            mic_level_db: None,
            testing_microphone: false,
            autostart_available: true,
            autostart_note: None,
            talk_registered: true,
            talk_conflict: None,
        }
    }
}

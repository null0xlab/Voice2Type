use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::shortcut::Platform;

pub const CONFIG_SCHEMA: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalkBehavior {
    PushToTalk,
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsertionMode {
    Auto,
    Direct,
    Clipboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MicSize {
    Small,
    Medium,
    Large,
}

impl MicSize {
    pub const fn logical_px(self) -> f32 {
        match self {
            Self::Small => 32.0,
            Self::Medium => 40.0,
            Self::Large => 52.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => crate::i18n::t("Small"),
            Self::Medium => crate::i18n::t("Medium"),
            Self::Large => crate::i18n::t("Large"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn config_value(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteChord {
    Auto,
    CtrlV,
    CtrlShiftV,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MicPosition {
    pub display: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema: u32,
    pub onboarding_complete: bool,
    pub active_language: String,
    pub interface_language: String,
    pub talk_shortcut: String,
    pub talk_behavior: TalkBehavior,
    pub pause_shortcut: String,
    pub toggle_mic_shortcut: String,
    pub switch_language_shortcut: String,
    pub open_settings_shortcut: String,
    pub insertion_mode: InsertionMode,
    pub microphone: String,
    pub auto_stop: bool,
    pub silence_ms: u32,
    pub phrase_pause_ms: u32,
    pub space_between_phrases: bool,
    pub idle_unload_minutes: u32,
    pub autostart: bool,
    pub resume_continuous: bool,
    pub mic_visible: bool,
    pub mic_size: MicSize,
    pub mic_opacity: f32,
    pub live_text: bool,
    pub paste_chord: PasteChord,
    pub mic_position: Option<MicPosition>,
    #[serde(default)]
    pub theme: ThemeMode,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema: CONFIG_SCHEMA,
            onboarding_complete: false,
            active_language: "en".to_string(),
            interface_language: "en".to_string(),
            talk_shortcut: "Ctrl+Alt+Space".to_string(),
            talk_behavior: TalkBehavior::PushToTalk,
            pause_shortcut: "Ctrl+Alt+P".to_string(),
            toggle_mic_shortcut: String::new(),
            switch_language_shortcut: "Ctrl+Alt+L".to_string(),
            open_settings_shortcut: String::new(),
            insertion_mode: InsertionMode::Auto,
            microphone: "default".to_string(),
            auto_stop: true,
            silence_ms: 1200,
            phrase_pause_ms: 900,
            space_between_phrases: true,
            idle_unload_minutes: 10,
            autostart: true,
            resume_continuous: false,
            mic_visible: true,
            mic_size: MicSize::Medium,
            mic_opacity: 1.0,
            live_text: true,
            paste_chord: PasteChord::Auto,
            mic_position: None,
            theme: ThemeMode::System,
        }
    }
}

impl Config {
    pub fn for_platform(_platform: Platform) -> Self {
        let tag = crate::i18n::detect_os_tag();
        Self {
            active_language: crate::i18n::speech_language_for_locale(&tag),
            interface_language: crate::i18n::normalize_language_tag(&tag).to_string(),
            ..Self::default()
        }
    }

    pub fn normalize(&mut self) {
        self.schema = CONFIG_SCHEMA;
        if self.active_language.trim().is_empty() {
            self.active_language = "en".to_string();
        }
        if crate::i18n::language_by_code(&self.interface_language).is_none() {
            self.interface_language = "en".to_string();
        }
        if self.microphone.trim().is_empty() {
            self.microphone = "default".to_string();
        }
        self.silence_ms = self.silence_ms.clamp(600, 3000);
        self.phrase_pause_ms = self.phrase_pause_ms.clamp(600, 1500);
        self.idle_unload_minutes = self.idle_unload_minutes.min(240);
        if !self.mic_opacity.is_finite() {
            self.mic_opacity = 1.0;
        }
        self.mic_opacity = self.mic_opacity.clamp(0.3, 1.0);
        if !self.autostart {
            self.resume_continuous = false;
        }
    }

    pub fn to_toml(&self) -> Result<String, ConfigError> {
        toml::to_string_pretty(self).map_err(|error| ConfigError::Serialize(error.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Io(String),
    Parse(String),
    Serialize(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message) => write!(f, "configuration I/O error: {message}"),
            Self::Parse(message) => write!(f, "configuration parse error: {message}"),
            Self::Serialize(message) => write!(f, "configuration serialization error: {message}"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Debug)]
pub struct LoadOutcome {
    pub config: Config,
    pub warning: Option<String>,
    pub preserved_invalid_at: Option<PathBuf>,
}

fn invalid_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".invalid");
    PathBuf::from(name)
}

struct Migration {
    repaired_schema: bool,
}

fn add_locale_defaults(table: &mut toml::Table) {
    if !table.contains_key("interface_language") {
        let detected = crate::i18n::detect_os_language().to_string();
        table.insert(
            "interface_language".to_string(),
            toml::Value::String(detected),
        );
    }
    let switch_empty = table
        .get("switch_language_shortcut")
        .and_then(toml::Value::as_str)
        .is_none_or(|value| value.trim().is_empty());
    if switch_empty {
        table.insert(
            "switch_language_shortcut".to_string(),
            toml::Value::String("Ctrl+Alt+L".to_string()),
        );
    }
}

fn migrate(table: &mut toml::Table) -> Result<Migration, ConfigError> {
    table.retain(|key, _| !key.starts_with("overlay"));
    let repaired_schema = !table.contains_key("schema");
    if repaired_schema {
        table.insert("schema".to_string(), toml::Value::Integer(1));
    }
    let schema = table
        .get("schema")
        .and_then(toml::Value::as_integer)
        .ok_or_else(|| ConfigError::Parse("schema must be an integer".to_string()))?;
    match schema {
        1 | 2 => {
            add_locale_defaults(table);
            table.insert("schema".to_string(), toml::Value::Integer(3));
            Ok(Migration { repaired_schema })
        }
        3 => Ok(Migration { repaired_schema }),
        other => Err(ConfigError::Parse(format!(
            "unsupported configuration schema {other}"
        ))),
    }
}

pub fn load_from(path: &Path, platform: Platform) -> LoadOutcome {
    let fallback = || {
        let mut config = Config::for_platform(platform);
        config.normalize();
        config
    };
    if !path.exists() {
        return LoadOutcome {
            config: fallback(),
            warning: None,
            preserved_invalid_at: None,
        };
    }
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) => {
            return LoadOutcome {
                config: fallback(),
                warning: Some(format!("Could not read configuration: {error}")),
                preserved_invalid_at: None,
            };
        }
    };
    let parsed = raw
        .parse::<toml::Table>()
        .map_err(|error| ConfigError::Parse(error.to_string()))
        .and_then(|mut table| {
            let migration = migrate(&mut table)?;
            let config = table
                .try_into::<Config>()
                .map_err(|error| ConfigError::Parse(error.to_string()))?;
            Ok((config, migration))
        });
    match parsed {
        Ok((mut config, migration)) => {
            config.normalize();
            LoadOutcome {
                config,
                warning: if migration.repaired_schema {
                    Some(
                        "Configuration was missing a schema and defaults were repaired."
                            .to_string(),
                    )
                } else {
                    None
                },
                preserved_invalid_at: None,
            }
        }
        Err(error) => {
            let preserved = invalid_path(path);
            let preserved_at = fs::rename(path, &preserved).ok().map(|_| preserved);
            LoadOutcome {
                config: fallback(),
                warning: Some(format!(
                    "Configuration was invalid and has been preserved: {error}"
                )),
                preserved_invalid_at: preserved_at,
            }
        }
    }
}

pub fn save_to(path: &Path, config: &Config) -> Result<(), ConfigError> {
    let parent = path
        .parent()
        .ok_or_else(|| ConfigError::Io("configuration path has no parent".to_string()))?;
    fs::create_dir_all(parent).map_err(|error| ConfigError::Io(error.to_string()))?;
    let mut normalized = config.clone();
    normalized.normalize();
    let data = normalized.to_toml()?;
    let tmp = path.with_extension("toml.tmp");
    let backup = path.with_extension("toml.bak");
    {
        let mut file =
            fs::File::create(&tmp).map_err(|error| ConfigError::Io(error.to_string()))?;
        file.write_all(data.as_bytes())
            .map_err(|error| ConfigError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| ConfigError::Io(error.to_string()))?;
    }
    if path.exists() {
        let _ = fs::remove_file(&backup);
        fs::rename(path, &backup).map_err(|error| ConfigError::Io(error.to_string()))?;
        match fs::rename(&tmp, path) {
            Ok(()) => {
                let _ = fs::remove_file(&backup);
            }
            Err(error) => {
                let _ = fs::rename(&backup, path);
                let _ = fs::remove_file(&tmp);
                return Err(ConfigError::Io(error.to_string()));
            }
        }
    } else {
        fs::rename(&tmp, path).map_err(|error| ConfigError::Io(error.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "voice2type-core-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_plan() {
        let config = Config::default();
        assert_eq!(config.schema, 3);
        assert!(!config.onboarding_complete);
        assert_eq!(config.interface_language, "en");
        assert_eq!(config.talk_shortcut, "Ctrl+Alt+Space");
        assert_eq!(config.talk_behavior, TalkBehavior::PushToTalk);
        assert_eq!(config.pause_shortcut, "Ctrl+Alt+P");
        assert_eq!(config.toggle_mic_shortcut, "");
        assert_eq!(config.switch_language_shortcut, "Ctrl+Alt+L");
        assert_eq!(config.open_settings_shortcut, "");
        assert!(config.autostart);
        assert!(!config.resume_continuous);
        assert_eq!(config.silence_ms, 1200);
        assert_eq!(config.phrase_pause_ms, 900);
        assert_eq!(config.idle_unload_minutes, 10);
        assert_eq!(config.mic_size, MicSize::Medium);
        assert_eq!(config.mic_opacity, 1.0);
        assert!(config.mic_visible);
        assert!(config.live_text);
        assert_eq!(config.mic_position, None);
    }

    #[test]
    fn roundtrip_preserves_every_field() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("config.toml");
        let config = Config {
            onboarding_complete: true,
            active_language: "bn".to_string(),
            talk_behavior: TalkBehavior::Toggle,
            mic_size: MicSize::Large,
            mic_opacity: 0.65,
            mic_position: Some(MicPosition {
                display: "DISPLAY1".to_string(),
                x: 100.5,
                y: 220.25,
            }),
            ..Config::default()
        };
        save_to(&path, &config).unwrap();
        let outcome = load_from(&path, Platform::Windows);
        assert!(outcome.warning.is_none(), "{:?}", outcome.warning);
        assert_eq!(outcome.config, config);
        assert!(!path.with_extension("toml.tmp").exists());
        assert!(!path.with_extension("toml.bak").exists());
    }

    #[test]
    fn schema_one_drops_overlay_and_keeps_autostart_after_onboarding() {
        let dir = temp_dir("migrate");
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "schema = 1\nonboarding_complete = false\nautostart = true\noverlay_enabled = true\noverlay_opacity = 0.4\nactive_language = \"bn\"\n",
        )
        .unwrap();
        let outcome = load_from(&path, Platform::Windows);
        assert!(outcome.warning.is_none());
        assert_eq!(outcome.config.schema, 3);
        assert!(outcome.config.autostart);
        assert!(!outcome.config.resume_continuous);
        assert_eq!(outcome.config.switch_language_shortcut, "Ctrl+Alt+L");
        assert!(crate::i18n::language_by_code(&outcome.config.interface_language).is_some());
        assert_eq!(outcome.config.active_language, "bn");
        let serialized = fs::read_to_string(&path).unwrap();
        assert!(serialized.contains("schema = 1"));
        fs::write(
            &path,
            "schema = 1\nonboarding_complete = true\noverlay_enabled = true\n",
        )
        .unwrap();
        let completed = load_from(&path, Platform::Windows);
        assert!(completed.config.autostart);
        assert_eq!(completed.config.schema, 3);
        assert_eq!(completed.config.talk_shortcut, "Ctrl+Alt+Space");
    }

    #[test]
    fn invalid_config_is_preserved_and_safe_defaults_are_used() {
        let dir = temp_dir("invalid");
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "schema = 2\nsilence_ms = \"not a number\"\nautostart = false\n",
        )
        .unwrap();
        let outcome = load_from(&path, Platform::Windows);
        assert!(outcome.config.autostart);
        assert!(!outcome.config.onboarding_complete);
        assert!(outcome.warning.is_some());
        assert!(!path.exists());
        let preserved = dir.join("config.toml.invalid");
        assert_eq!(
            outcome.preserved_invalid_at.as_deref(),
            Some(preserved.as_path())
        );
        assert!(
            fs::read_to_string(&preserved)
                .unwrap()
                .contains("not a number")
        );
    }

    #[test]
    fn unsupported_schema_is_invalid() {
        let dir = temp_dir("schema");
        let path = dir.join("config.toml");
        fs::write(&path, "schema = 99\n").unwrap();
        let outcome = load_from(&path, Platform::Windows);
        assert!(outcome.warning.is_some());
        assert!(dir.join("config.toml.invalid").exists());
    }

    #[test]
    fn normalize_clamps_ranges() {
        let mut config = Config {
            silence_ms: 50,
            phrase_pause_ms: 9000,
            idle_unload_minutes: 999,
            mic_opacity: 0.01,
            ..Config::default()
        };
        config.normalize();
        assert_eq!(config.silence_ms, 600);
        assert_eq!(config.phrase_pause_ms, 1500);
        assert_eq!(config.idle_unload_minutes, 240);
        assert_eq!(config.mic_opacity, 0.3);
        config.mic_opacity = f32::NAN;
        config.normalize();
        assert_eq!(config.mic_opacity, 1.0);
        config.autostart = false;
        config.resume_continuous = true;
        config.normalize();
        assert!(!config.resume_continuous);
    }

    #[test]
    fn missing_schema_is_repaired_and_warns() {
        let dir = temp_dir("noschema");
        let path = dir.join("config.toml");
        fs::write(&path, "active_language = \"bn\"\n").unwrap();
        let outcome = load_from(&path, Platform::Windows);
        assert_eq!(outcome.config.active_language, "bn");
        assert_eq!(outcome.config.schema, 3);
        assert!(outcome.warning.is_some());
        assert!(outcome.preserved_invalid_at.is_none());
    }

    #[test]
    fn malformed_toml_is_preserved() {
        let dir = temp_dir("malformed");
        let path = dir.join("config.toml");
        fs::write(&path, "schema = 2\nthis is not toml\n").unwrap();
        let outcome = load_from(&path, Platform::Windows);
        assert!(outcome.warning.is_some());
        assert!(dir.join("config.toml.invalid").exists());
        assert!(!path.exists());
    }

    #[test]
    fn missing_file_returns_platform_defaults_without_writing() {
        let dir = temp_dir("missing");
        let path = dir.join("config.toml");
        let outcome = load_from(&path, Platform::Windows);
        assert!(!outcome.config.onboarding_complete);
        assert!(!path.exists());
    }
}

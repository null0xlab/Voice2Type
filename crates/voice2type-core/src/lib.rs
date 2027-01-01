pub mod catalog;
pub mod config;
pub mod gate;
pub mod i18n;
pub mod insertion;
pub mod ipc;
pub mod position;
pub mod shortcut;
pub mod state;
pub mod text;

pub const APP_NAME: &str = "Voice2Type";
pub const BUNDLE_ID: &str = "dev.voice2type.app";
pub const MAX_UTTERANCE_SECONDS: u32 = 120;
pub const SAMPLE_RATE: u32 = 16_000;

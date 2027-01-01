use std::fmt;

use crate::config::InsertionMode;
use crate::config::TalkBehavior;

pub const MIN_PUSH_TO_TALK_MS: u64 = 150;
pub const PENDING_EXPIRY_SECONDS: u64 = 300;
pub const PENDING_PHRASE_CAPACITY: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OneOffPhase {
    Idle,
    Loading,
    Listening,
    Finalizing,
    Inserting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OneOffOutcome {
    Started,
    Cancelled,
    TooShort,
    Finalizing,
    Empty,
    Inserted,
    KeptPending,
    Ignored,
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OneOffTrigger {
    Shortcut,
    MicClick,
}

#[derive(Clone, Debug)]
pub struct OneOffMachine {
    phase: OneOffPhase,
    pending: Option<String>,
    last: Option<String>,
    suppress_insertion: bool,
}

impl Default for OneOffMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl OneOffMachine {
    pub fn new() -> Self {
        Self {
            phase: OneOffPhase::Idle,
            pending: None,
            last: None,
            suppress_insertion: false,
        }
    }

    pub fn phase(&self) -> OneOffPhase {
        self.phase
    }

    pub fn pending(&self) -> Option<&str> {
        self.pending.as_deref()
    }

    pub fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    pub fn remember_last(&mut self, text: impl Into<String>) {
        self.last = Some(text.into());
    }

    pub fn clear_pending(&mut self) {
        self.pending = None;
    }

    pub fn start(&mut self, needs_loading: bool) -> OneOffOutcome {
        if self.phase != OneOffPhase::Idle {
            return OneOffOutcome::Ignored;
        }
        self.pending = None;
        self.suppress_insertion = false;
        self.phase = if needs_loading {
            OneOffPhase::Loading
        } else {
            OneOffPhase::Listening
        };
        OneOffOutcome::Started
    }

    pub fn model_ready(&mut self) -> OneOffOutcome {
        if self.phase != OneOffPhase::Loading {
            return OneOffOutcome::Ignored;
        }
        self.phase = OneOffPhase::Listening;
        OneOffOutcome::Started
    }

    pub fn loading_failed(&mut self, message: impl Into<String>) -> OneOffOutcome {
        if self.phase != OneOffPhase::Loading {
            return OneOffOutcome::Ignored;
        }
        self.phase = OneOffPhase::Idle;
        OneOffOutcome::Error(message.into())
    }

    pub fn talk_press_toggle(&mut self, needs_loading: bool) -> OneOffOutcome {
        match self.phase {
            OneOffPhase::Idle => self.start(needs_loading),
            OneOffPhase::Loading => {
                self.phase = OneOffPhase::Idle;
                OneOffOutcome::Cancelled
            }
            OneOffPhase::Listening => {
                self.phase = OneOffPhase::Finalizing;
                OneOffOutcome::Finalizing
            }
            OneOffPhase::Finalizing | OneOffPhase::Inserting => OneOffOutcome::Ignored,
        }
    }

    pub fn talk_release(&mut self, held_ms: u64, behavior: TalkBehavior) -> OneOffOutcome {
        if behavior != TalkBehavior::PushToTalk {
            return OneOffOutcome::Ignored;
        }
        match self.phase {
            OneOffPhase::Loading => {
                self.phase = OneOffPhase::Idle;
                OneOffOutcome::Cancelled
            }
            OneOffPhase::Listening => {
                if held_ms < MIN_PUSH_TO_TALK_MS {
                    self.phase = OneOffPhase::Idle;
                    OneOffOutcome::TooShort
                } else {
                    self.phase = OneOffPhase::Finalizing;
                    OneOffOutcome::Finalizing
                }
            }
            _ => OneOffOutcome::Ignored,
        }
    }

    pub fn mic_click(&mut self, needs_loading: bool) -> OneOffOutcome {
        match self.phase {
            OneOffPhase::Idle => self.start(needs_loading),
            OneOffPhase::Loading => {
                self.phase = OneOffPhase::Idle;
                OneOffOutcome::Cancelled
            }
            OneOffPhase::Listening => {
                self.phase = OneOffPhase::Finalizing;
                OneOffOutcome::Finalizing
            }
            OneOffPhase::Finalizing | OneOffPhase::Inserting => OneOffOutcome::Ignored,
        }
    }

    pub fn auto_stop(&mut self) -> OneOffOutcome {
        if self.phase == OneOffPhase::Listening {
            self.phase = OneOffPhase::Finalizing;
            OneOffOutcome::Finalizing
        } else {
            OneOffOutcome::Ignored
        }
    }

    pub fn hard_stop(&mut self) -> OneOffOutcome {
        self.auto_stop()
    }

    pub fn cancel(&mut self) -> OneOffOutcome {
        match self.phase {
            OneOffPhase::Idle | OneOffPhase::Inserting => OneOffOutcome::Ignored,
            _ => {
                self.phase = OneOffPhase::Idle;
                self.suppress_insertion = false;
                OneOffOutcome::Cancelled
            }
        }
    }

    pub fn target_changed(&mut self) -> bool {
        if matches!(self.phase, OneOffPhase::Finalizing | OneOffPhase::Inserting) {
            self.suppress_insertion = true;
            true
        } else {
            false
        }
    }

    pub fn finalized(&mut self, text: &str, target_still_valid: bool) -> OneOffOutcome {
        if self.phase != OneOffPhase::Finalizing {
            return OneOffOutcome::Ignored;
        }
        if text.trim().is_empty() {
            self.phase = OneOffPhase::Idle;
            self.suppress_insertion = false;
            return OneOffOutcome::Empty;
        }
        if target_still_valid && !self.suppress_insertion {
            self.phase = OneOffPhase::Inserting;
            OneOffOutcome::Finalizing
        } else {
            self.pending = Some(text.to_string());
            self.phase = OneOffPhase::Idle;
            self.suppress_insertion = false;
            OneOffOutcome::KeptPending
        }
    }

    pub fn insertion_complete(&mut self, text: &str, success: bool) -> OneOffOutcome {
        if self.phase != OneOffPhase::Inserting {
            return OneOffOutcome::Ignored;
        }
        self.phase = OneOffPhase::Idle;
        self.suppress_insertion = false;
        if success {
            self.last = Some(text.to_string());
            OneOffOutcome::Inserted
        } else {
            self.pending = Some(text.to_string());
            OneOffOutcome::KeptPending
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoPauseReasons {
    pub lock: bool,
    pub sleep: bool,
    pub password: bool,
    pub focus_changed: bool,
}

impl AutoPauseReasons {
    pub fn any(self) -> bool {
        self.lock || self.sleep || self.password || self.focus_changed
    }

    pub fn names(self) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.lock {
            names.push("screen locked");
        }
        if self.sleep {
            names.push("system asleep");
        }
        if self.password {
            names.push("password field");
        }
        if self.focus_changed {
            names.push("focus changed");
        }
        names
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AutoPauseReason {
    Lock,
    Sleep,
    Password,
    FocusChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContinuousPhase {
    Off,
    Arming,
    Active,
    PhraseCapturing,
    PhraseFinalizing,
    Inserting,
    Paused,
    Error,
}

impl ContinuousPhase {
    pub const fn is_on(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub const fn is_indicator_live(self) -> bool {
        matches!(
            self,
            Self::Arming
                | Self::Active
                | Self::PhraseCapturing
                | Self::PhraseFinalizing
                | Self::Inserting
                | Self::Paused
                | Self::Error
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContinuousCommand {
    Insert {
        text: String,
        target: Option<String>,
        requires_focus_protection: bool,
    },
    EmptyPhrase,
    Paused,
    Off,
    Active,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContinuousError {
    NotOn,
    AlreadyOn,
    NoIndicator,
    NoInsertionPermission,
    ModelMissing,
    AutoPaused(String),
    QueueFull,
    ErrorState(String),
}

impl fmt::Display for ContinuousError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOn => f.write_str("Continuous listening is off"),
            Self::AlreadyOn => f.write_str("Continuous listening is already on"),
            Self::NoIndicator => {
                f.write_str("A tray icon or the floating microphone must stay visible")
            }
            Self::NoInsertionPermission => {
                f.write_str("Text insertion permission is required for continuous listening")
            }
            Self::ModelMissing => f.write_str("No model is installed for the active language"),
            Self::AutoPaused(reason) => write!(f, "Paused - {reason}"),
            Self::QueueFull => f.write_str("Too many phrases are waiting to be inserted"),
            Self::ErrorState(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ContinuousError {}

#[derive(Clone, Debug)]
pub struct ContinuousMachine {
    enabled: bool,
    phase: ContinuousPhase,
    user_paused: bool,
    auto_reasons: AutoPauseReasons,
    phrase_target: Option<String>,
    phrase_requires_focus_protection: bool,
    pending_phrases: Vec<String>,
    error: Option<String>,
    insertion_mode: InsertionMode,
}

impl Default for ContinuousMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl ContinuousMachine {
    pub fn new() -> Self {
        Self {
            enabled: false,
            phase: ContinuousPhase::Off,
            user_paused: false,
            auto_reasons: AutoPauseReasons::default(),
            phrase_target: None,
            phrase_requires_focus_protection: false,
            pending_phrases: Vec::new(),
            error: None,
            insertion_mode: InsertionMode::Auto,
        }
    }

    pub fn phase(&self) -> ContinuousPhase {
        self.phase
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn user_paused(&self) -> bool {
        self.user_paused
    }

    pub fn auto_reasons(&self) -> AutoPauseReasons {
        self.auto_reasons
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn pending_phrases(&self) -> &[String] {
        &self.pending_phrases
    }

    pub fn take_pending_phrases(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_phrases)
    }

    pub fn pause_label(&self) -> Option<String> {
        if self.phase != ContinuousPhase::Paused {
            return None;
        }
        if self.user_paused {
            return Some("Paused".to_string());
        }
        let names = self.auto_reasons.names();
        if names.is_empty() {
            Some("Paused".to_string())
        } else {
            Some(format!("Paused - {}", names.join(", ")))
        }
    }

    pub fn enable(
        &mut self,
        model_present: bool,
        indicator_available: bool,
        insertion_permission: bool,
    ) -> Result<(), ContinuousError> {
        if self.enabled && self.phase != ContinuousPhase::Error {
            return Err(ContinuousError::AlreadyOn);
        }
        if !indicator_available {
            self.phase = ContinuousPhase::Off;
            self.error = Some(ContinuousError::NoIndicator.to_string());
            return Err(ContinuousError::NoIndicator);
        }
        if !insertion_permission {
            self.phase = ContinuousPhase::Off;
            self.error = Some(ContinuousError::NoInsertionPermission.to_string());
            return Err(ContinuousError::NoInsertionPermission);
        }
        if !model_present {
            self.enabled = false;
            self.phase = ContinuousPhase::Error;
            self.error = Some(ContinuousError::ModelMissing.to_string());
            return Err(ContinuousError::ModelMissing);
        }
        self.enabled = true;
        self.user_paused = false;
        self.auto_reasons = AutoPauseReasons::default();
        self.pending_phrases.clear();
        self.error = None;
        self.phase = ContinuousPhase::Arming;
        Ok(())
    }

    pub fn load_failed(&mut self, message: impl Into<String>, temporary: bool) {
        if !self.enabled && !temporary {
            if self.phase == ContinuousPhase::Error {
                self.error = Some(message.into());
            } else {
                self.phase = ContinuousPhase::Off;
            }
            return;
        }
        self.enabled = temporary;
        self.phase = ContinuousPhase::Error;
        self.error = Some(message.into());
        self.phrase_target = None;
    }

    pub fn retry_after_error(&mut self) -> Result<(), ContinuousError> {
        if self.phase != ContinuousPhase::Error {
            return Err(ContinuousError::NotOn);
        }
        if !self.enabled {
            return Err(ContinuousError::ErrorState(
                self.error
                    .clone()
                    .unwrap_or_else(|| "Continuous listening is not enabled".to_string()),
            ));
        }
        self.error = None;
        self.phase = ContinuousPhase::Arming;
        Ok(())
    }

    pub fn load_ready(&mut self) -> ContinuousPhase {
        if !self.enabled {
            return self.phase;
        }
        if matches!(
            self.phase,
            ContinuousPhase::Arming | ContinuousPhase::Error | ContinuousPhase::Off
        ) {
            self.error = None;
            self.phase = if self.user_paused || self.auto_reasons.any() {
                ContinuousPhase::Paused
            } else {
                ContinuousPhase::Active
            };
        }
        self.phase
    }

    pub fn stop(&mut self) -> ContinuousCommand {
        self.enabled = false;
        self.phase = ContinuousPhase::Off;
        self.user_paused = false;
        self.auto_reasons = AutoPauseReasons::default();
        self.phrase_target = None;
        self.phrase_requires_focus_protection = false;
        self.pending_phrases.clear();
        self.error = None;
        ContinuousCommand::Off
    }

    pub fn pause_user(&mut self) -> ContinuousCommand {
        if self.phase == ContinuousPhase::Paused && (self.user_paused || self.auto_reasons.any()) {
            return ContinuousCommand::Paused;
        }
        if !self.enabled || matches!(self.phase, ContinuousPhase::Off | ContinuousPhase::Error) {
            return ContinuousCommand::Paused;
        }
        self.user_paused = true;
        self.phrase_target = None;
        self.phrase_requires_focus_protection = false;
        self.phase = ContinuousPhase::Paused;
        ContinuousCommand::Paused
    }

    pub fn resume_user(&mut self) -> Result<ContinuousPhase, ContinuousError> {
        if self.phase == ContinuousPhase::Error {
            return self.retry_after_error().map(|_| self.phase);
        }
        if !self.enabled || self.phase == ContinuousPhase::Off {
            return Err(ContinuousError::NotOn);
        }
        if self.phase != ContinuousPhase::Paused {
            return Ok(self.phase);
        }
        if let Some(first) = self.auto_reasons.names().first() {
            return Err(ContinuousError::AutoPaused((*first).to_string()));
        }
        self.user_paused = false;
        self.phase = ContinuousPhase::Arming;
        Ok(self.phase)
    }

    pub fn auto_pause(&mut self, reason: AutoPauseReason) {
        if !self.enabled || self.phase == ContinuousPhase::Off {
            return;
        }
        match reason {
            AutoPauseReason::Lock => self.auto_reasons.lock = true,
            AutoPauseReason::Sleep => self.auto_reasons.sleep = true,
            AutoPauseReason::Password => self.auto_reasons.password = true,
            AutoPauseReason::FocusChanged => self.auto_reasons.focus_changed = true,
        }
        self.phrase_target = None;
        self.phrase_requires_focus_protection = false;
        if self.phase != ContinuousPhase::Error {
            self.phase = ContinuousPhase::Paused;
        }
    }

    pub fn auto_clear(&mut self, reason: AutoPauseReason) -> ContinuousPhase {
        match reason {
            AutoPauseReason::Lock => self.auto_reasons.lock = false,
            AutoPauseReason::Sleep => self.auto_reasons.sleep = false,
            AutoPauseReason::Password => self.auto_reasons.password = false,
            AutoPauseReason::FocusChanged => self.auto_reasons.focus_changed = false,
        }
        if self.enabled
            && self.phase == ContinuousPhase::Paused
            && !self.user_paused
            && !self.auto_reasons.any()
        {
            self.phase = ContinuousPhase::Arming;
        }
        self.phase
    }

    pub fn clear_focus_pause_on_user_action(&mut self) {
        if self.phase == ContinuousPhase::Paused
            && !self.user_paused
            && self.auto_reasons.focus_changed
        {
            self.auto_reasons.focus_changed = false;
        }
    }

    pub fn mic_left_click(&mut self) -> Result<ContinuousCommand, ContinuousError> {
        match self.phase {
            ContinuousPhase::Off | ContinuousPhase::Error => Ok(ContinuousCommand::Off),
            ContinuousPhase::Paused if self.user_paused => {
                self.resume_user()?;
                Ok(ContinuousCommand::Active)
            }
            ContinuousPhase::Paused => Err(ContinuousError::AutoPaused(
                self.auto_reasons
                    .names()
                    .first()
                    .copied()
                    .unwrap_or("paused")
                    .to_string(),
            )),
            _ => Ok(self.stop()),
        }
    }

    pub fn phrase_onset(&mut self, target: Option<String>) -> bool {
        if self.phase != ContinuousPhase::Active {
            return false;
        }
        self.phrase_requires_focus_protection = target.is_some();
        self.phrase_target = target;
        self.phase = ContinuousPhase::PhraseCapturing;
        true
    }

    pub fn phrase_boundary(&mut self) -> bool {
        if self.phase == ContinuousPhase::PhraseCapturing {
            self.phase = ContinuousPhase::PhraseFinalizing;
            true
        } else {
            false
        }
    }

    pub fn phrase_finalized(&mut self, text: &str, target_still_valid: bool) -> ContinuousCommand {
        if self.phase != ContinuousPhase::PhraseFinalizing {
            return ContinuousCommand::Active;
        }
        if text.trim().is_empty() {
            self.phrase_target = None;
            self.phrase_requires_focus_protection = false;
            self.phase = if self.user_paused || self.auto_reasons.any() {
                ContinuousPhase::Paused
            } else {
                ContinuousPhase::Active
            };
            return ContinuousCommand::EmptyPhrase;
        }
        let protected = self.phrase_requires_focus_protection;
        if protected && !target_still_valid {
            if self.pending_phrases.len() >= PENDING_PHRASE_CAPACITY {
                self.error = Some(ContinuousError::QueueFull.to_string());
                self.phase = ContinuousPhase::Error;
                return ContinuousCommand::Paused;
            }
            self.pending_phrases.push(text.to_string());
            self.auto_reasons.focus_changed = true;
            self.phrase_target = None;
            self.phrase_requires_focus_protection = false;
            self.phase = ContinuousPhase::Paused;
            return ContinuousCommand::Paused;
        }
        let target = self.phrase_target.take();
        self.phrase_requires_focus_protection = false;
        self.phase = ContinuousPhase::Inserting;
        ContinuousCommand::Insert {
            text: text.to_string(),
            target,
            requires_focus_protection: protected,
        }
    }

    pub fn phrase_empty_from_engine(&mut self) -> ContinuousCommand {
        self.phrase_target = None;
        self.phrase_requires_focus_protection = false;
        if self.phase == ContinuousPhase::PhraseFinalizing {
            self.phase = if self.user_paused || self.auto_reasons.any() {
                ContinuousPhase::Paused
            } else {
                ContinuousPhase::Active
            };
        }
        ContinuousCommand::EmptyPhrase
    }

    pub fn insertion_complete(&mut self, success: bool) -> ContinuousPhase {
        if self.phase != ContinuousPhase::Inserting {
            return self.phase;
        }
        if !success {
            self.error = Some("Insertion failed".to_string());
            self.phase = ContinuousPhase::Error;
            return self.phase;
        }
        if self.user_paused || self.auto_reasons.any() {
            self.phase = ContinuousPhase::Paused;
        } else {
            self.phase = ContinuousPhase::Active;
        }
        self.phase
    }

    pub fn enqueue_pending_phrase(
        &mut self,
        text: impl Into<String>,
    ) -> Result<(), ContinuousError> {
        if self.pending_phrases.len() >= PENDING_PHRASE_CAPACITY {
            self.error = Some(ContinuousError::QueueFull.to_string());
            self.phase = ContinuousPhase::Error;
            return Err(ContinuousError::QueueFull);
        }
        self.pending_phrases.push(text.into());
        Ok(())
    }

    pub fn begin_language_switch(&mut self) -> ContinuousPhase {
        if !self.enabled || self.phase == ContinuousPhase::Off {
            return self.phase;
        }
        self.phrase_target = None;
        self.phrase_requires_focus_protection = false;
        self.phase = ContinuousPhase::Arming;
        self.phase
    }

    pub fn fail_permanently(&mut self, message: impl Into<String>) -> ContinuousPhase {
        self.enabled = false;
        self.phase = ContinuousPhase::Error;
        self.error = Some(message.into());
        self.phrase_target = None;
        self.phase
    }

    pub fn set_insertion_mode(&mut self, mode: InsertionMode) {
        self.insertion_mode = mode;
    }

    pub fn insertion_mode(&self) -> InsertionMode {
        self.insertion_mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_off_push_to_talk_happy_path() {
        let mut machine = OneOffMachine::new();
        assert_eq!(machine.start(true), OneOffOutcome::Started);
        assert_eq!(machine.phase(), OneOffPhase::Loading);
        assert_eq!(
            machine.talk_release(500, TalkBehavior::PushToTalk),
            OneOffOutcome::Cancelled
        );
        assert_eq!(machine.phase(), OneOffPhase::Idle);
        assert_eq!(machine.start(true), OneOffOutcome::Started);
        assert_eq!(machine.model_ready(), OneOffOutcome::Started);
        assert_eq!(machine.phase(), OneOffPhase::Listening);
        assert_eq!(
            machine.talk_release(500, TalkBehavior::PushToTalk),
            OneOffOutcome::Finalizing
        );
        assert_eq!(machine.finalized("hello", true), OneOffOutcome::Finalizing);
        assert_eq!(machine.phase(), OneOffPhase::Inserting);
        assert_eq!(
            machine.insertion_complete("hello", true),
            OneOffOutcome::Inserted
        );
        assert_eq!(machine.phase(), OneOffPhase::Idle);
        assert_eq!(machine.last(), Some("hello"));
        assert!(machine.pending().is_none());
    }

    #[test]
    fn one_off_short_tap_and_loading_release_cancel_without_inserting() {
        let mut machine = OneOffMachine::new();
        machine.start(false);
        assert_eq!(
            machine.talk_release(149, TalkBehavior::PushToTalk),
            OneOffOutcome::TooShort
        );
        assert_eq!(machine.phase(), OneOffPhase::Idle);
        machine.start(true);
        assert_eq!(machine.model_ready(), OneOffOutcome::Started);
        assert_eq!(
            machine.talk_release(150, TalkBehavior::PushToTalk),
            OneOffOutcome::Finalizing
        );
        machine.cancel();
        machine.start(true);
        assert_eq!(
            machine.talk_release(1000, TalkBehavior::PushToTalk),
            OneOffOutcome::Cancelled
        );
        assert!(machine.phase() == OneOffPhase::Idle);
    }

    #[test]
    fn one_off_toggle_and_mic_click_rules() {
        let mut machine = OneOffMachine::new();
        assert_eq!(machine.talk_press_toggle(false), OneOffOutcome::Started);
        assert_eq!(machine.talk_press_toggle(false), OneOffOutcome::Finalizing);
        assert_eq!(machine.talk_press_toggle(false), OneOffOutcome::Ignored);
        machine.cancel();
        machine.start(false);
        assert_eq!(machine.mic_click(false), OneOffOutcome::Finalizing);
        assert_eq!(machine.mic_click(false), OneOffOutcome::Ignored);
        machine.cancel();
        machine.start(true);
        assert_eq!(machine.mic_click(true), OneOffOutcome::Cancelled);
    }

    #[test]
    fn one_off_auto_stop_and_hard_stop_only_during_listening() {
        let mut machine = OneOffMachine::new();
        assert_eq!(machine.auto_stop(), OneOffOutcome::Ignored);
        machine.start(false);
        assert_eq!(machine.auto_stop(), OneOffOutcome::Finalizing);
        assert_eq!(machine.hard_stop(), OneOffOutcome::Ignored);
    }

    #[test]
    fn one_off_focus_change_keeps_pending_and_never_inserts() {
        let mut machine = OneOffMachine::new();
        machine.start(false);
        machine.auto_stop();
        assert!(machine.target_changed());
        assert_eq!(machine.finalized("text", true), OneOffOutcome::KeptPending);
        assert_eq!(machine.pending(), Some("text"));
        assert_eq!(machine.phase(), OneOffPhase::Idle);
        assert!(machine.last().is_none());
        machine.start(false);
        assert!(machine.pending().is_none());
        machine.auto_stop();
        assert_eq!(machine.finalized("kept", false), OneOffOutcome::KeptPending);
    }

    #[test]
    fn one_off_empty_text_inserts_nothing() {
        let mut machine = OneOffMachine::new();
        machine.start(false);
        machine.auto_stop();
        assert_eq!(machine.finalized("   ", true), OneOffOutcome::Empty);
        assert_eq!(machine.phase(), OneOffPhase::Idle);
        assert!(machine.pending().is_none());
        assert!(machine.last().is_none());
    }

    #[test]
    fn one_off_failed_insertion_keeps_pending() {
        let mut machine = OneOffMachine::new();
        machine.start(false);
        machine.auto_stop();
        machine.finalized("hello", true);
        assert_eq!(
            machine.insertion_complete("hello", false),
            OneOffOutcome::KeptPending
        );
        assert_eq!(machine.pending(), Some("hello"));
        assert!(machine.last().is_none());
    }

    #[test]
    fn one_off_cancel_drops_audio() {
        let mut machine = OneOffMachine::new();
        machine.start(false);
        assert_eq!(machine.cancel(), OneOffOutcome::Cancelled);
        assert_eq!(machine.cancel(), OneOffOutcome::Ignored);
        assert!(machine.last().is_none());
        assert!(machine.pending().is_none());
    }

    #[test]
    fn continuous_starts_off_and_requires_indicator_model_and_permission() {
        let mut machine = ContinuousMachine::new();
        assert_eq!(machine.phase(), ContinuousPhase::Off);
        assert!(!machine.enabled());
        assert_eq!(
            machine.enable(true, false, true),
            Err(ContinuousError::NoIndicator)
        );
        assert_eq!(machine.phase(), ContinuousPhase::Off);
        assert_eq!(
            machine.enable(true, true, false),
            Err(ContinuousError::NoInsertionPermission)
        );
        assert_eq!(
            machine.enable(false, true, true),
            Err(ContinuousError::ModelMissing)
        );
        assert!(!machine.enabled());
        assert_eq!(machine.phase(), ContinuousPhase::Error);
        assert_eq!(machine.enable(true, true, true), Ok(()));
        assert_eq!(machine.phase(), ContinuousPhase::Arming);
        assert_eq!(machine.load_ready(), ContinuousPhase::Active);
    }

    #[test]
    fn continuous_phrase_flow_inserts_once_and_returns_active() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        assert!(machine.phrase_onset(Some("target".to_string())));
        assert_eq!(machine.phase(), ContinuousPhase::PhraseCapturing);
        assert!(machine.phrase_boundary());
        let command = machine.phrase_finalized("hello", true);
        assert_eq!(
            command,
            ContinuousCommand::Insert {
                text: "hello".to_string(),
                target: Some("target".to_string()),
                requires_focus_protection: true,
            }
        );
        assert_eq!(machine.phase(), ContinuousPhase::Inserting);
        assert_eq!(machine.insertion_complete(true), ContinuousPhase::Active);
        assert_eq!(machine.phase(), ContinuousPhase::Active);
    }

    #[test]
    fn continuous_empty_phrase_returns_active_without_insertion() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.phrase_onset(Some("t".to_string()));
        machine.phrase_boundary();
        assert_eq!(
            machine.phrase_finalized("   ", true),
            ContinuousCommand::EmptyPhrase
        );
        assert_eq!(machine.phase(), ContinuousPhase::Active);
        assert!(machine.pending_phrases().is_empty());
    }

    #[test]
    fn continuous_focus_change_keeps_phrase_pending_and_pauses() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.phrase_onset(Some("original".to_string()));
        machine.phrase_boundary();
        assert_eq!(
            machine.phrase_finalized("hello", false),
            ContinuousCommand::Paused
        );
        assert_eq!(machine.phase(), ContinuousPhase::Paused);
        assert!(machine.auto_reasons().focus_changed);
        assert_eq!(machine.pending_phrases(), &["hello".to_string()]);
        assert_eq!(
            machine.pause_label().as_deref(),
            Some("Paused - focus changed")
        );
        assert!(matches!(
            machine.resume_user(),
            Err(ContinuousError::AutoPaused(_))
        ));
        machine.clear_focus_pause_on_user_action();
        assert_eq!(machine.resume_user(), Ok(ContinuousPhase::Arming));
    }

    #[test]
    fn continuous_user_pause_survives_unlock_and_sleep_cycle() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        assert_eq!(machine.pause_user(), ContinuousCommand::Paused);
        assert!(machine.user_paused());
        machine.auto_pause(AutoPauseReason::Lock);
        machine.auto_clear(AutoPauseReason::Lock);
        assert_eq!(machine.phase(), ContinuousPhase::Paused);
        assert!(machine.user_paused());
        machine.auto_pause(AutoPauseReason::Sleep);
        machine.auto_clear(AutoPauseReason::Sleep);
        assert_eq!(machine.phase(), ContinuousPhase::Paused);
        assert_eq!(machine.pause_label().as_deref(), Some("Paused"));
        assert_eq!(machine.resume_user(), Ok(ContinuousPhase::Arming));
        assert!(!machine.user_paused());
        assert_eq!(machine.load_ready(), ContinuousPhase::Active);
    }

    #[test]
    fn continuous_auto_pause_resumes_only_after_all_reasons_clear() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.auto_pause(AutoPauseReason::Lock);
        machine.auto_pause(AutoPauseReason::Sleep);
        assert_eq!(machine.phase(), ContinuousPhase::Paused);
        assert_eq!(
            machine.auto_clear(AutoPauseReason::Lock),
            ContinuousPhase::Paused
        );
        assert_eq!(
            machine.resume_user(),
            Err(ContinuousError::AutoPaused("system asleep".to_string()))
        );
        assert_eq!(
            machine.auto_clear(AutoPauseReason::Sleep),
            ContinuousPhase::Arming
        );
        assert_eq!(machine.load_ready(), ContinuousPhase::Active);
    }

    #[test]
    fn continuous_pause_and_stop_cancel_current_phrase() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.phrase_onset(Some("t".to_string()));
        machine.pause_user();
        assert_eq!(machine.phase(), ContinuousPhase::Paused);
        assert!(!machine.phrase_boundary());
        machine.resume_user().unwrap();
        machine.load_ready();
        machine.phrase_onset(Some("t".to_string()));
        assert_eq!(machine.mic_left_click(), Ok(ContinuousCommand::Off));
        assert!(!machine.enabled());
        assert_eq!(machine.phase(), ContinuousPhase::Off);
        assert!(!machine.phrase_boundary());
    }

    #[test]
    fn continuous_mic_click_resumes_user_pause_and_refuses_auto_pause() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.pause_user();
        assert_eq!(machine.mic_left_click(), Ok(ContinuousCommand::Active));
        assert_eq!(machine.phase(), ContinuousPhase::Arming);
        machine.load_ready();
        machine.auto_pause(AutoPauseReason::Password);
        assert!(matches!(
            machine.mic_left_click(),
            Err(ContinuousError::AutoPaused(_))
        ));
    }

    #[test]
    fn continuous_queue_is_bounded_at_two_phrases() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.enqueue_pending_phrase("one").unwrap();
        machine.enqueue_pending_phrase("two").unwrap();
        assert_eq!(machine.pending_phrases().len(), 2);
        assert_eq!(
            machine.enqueue_pending_phrase("three"),
            Err(ContinuousError::QueueFull)
        );
        assert_eq!(machine.phase(), ContinuousPhase::Error);
        let drained = machine.take_pending_phrases();
        assert_eq!(drained, vec!["one".to_string(), "two".to_string()]);
        assert!(machine.pending_phrases().is_empty());
    }

    #[test]
    fn continuous_language_switch_discards_phrase_and_returns_to_state() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.phrase_onset(Some("t".to_string()));
        assert_eq!(machine.begin_language_switch(), ContinuousPhase::Arming);
        assert_eq!(machine.load_ready(), ContinuousPhase::Active);
        machine.pause_user();
        machine.begin_language_switch();
        assert_eq!(machine.load_ready(), ContinuousPhase::Paused);
    }

    #[test]
    fn continuous_permanent_failure_reverts_toggle_and_error_is_visible() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        machine.fail_permanently("Model failed to load");
        assert!(!machine.enabled());
        assert_eq!(machine.phase(), ContinuousPhase::Error);
        assert_eq!(machine.error(), Some("Model failed to load"));
        assert!(matches!(
            machine.resume_user(),
            Err(ContinuousError::ErrorState(_))
        ));
    }

    #[test]
    fn continuous_temporary_load_failure_can_retry() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_failed("Busy", true);
        assert!(machine.enabled());
        assert_eq!(machine.phase(), ContinuousPhase::Error);
        assert_eq!(machine.retry_after_error(), Ok(()));
        assert_eq!(machine.load_ready(), ContinuousPhase::Active);
    }

    #[test]
    fn continuous_phrase_without_target_ignores_focus_change() {
        let mut machine = ContinuousMachine::new();
        machine.enable(true, true, true).unwrap();
        machine.load_ready();
        assert!(machine.phrase_onset(None));
        assert_eq!(machine.phase(), ContinuousPhase::PhraseCapturing);
        assert!(machine.phrase_boundary());
        assert_eq!(
            machine.phrase_finalized("hello", false),
            ContinuousCommand::Insert {
                text: "hello".to_string(),
                target: None,
                requires_focus_protection: false,
            }
        );
        assert_eq!(machine.insertion_complete(true), ContinuousPhase::Active);
    }
}

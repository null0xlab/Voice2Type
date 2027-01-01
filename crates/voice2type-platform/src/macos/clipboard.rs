use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use clipboard_rs::{Clipboard, ClipboardContext};

use crate::error::PlatformError;

pub const DEFAULT_SNAPSHOT_LIMIT: usize = 64 * 1024 * 1024;

static SEQUENCE: AtomicU32 = AtomicU32::new(1);
static LAST_WRITE: Mutex<Option<(u32, String)>> = Mutex::new(None);

fn context() -> Result<ClipboardContext, PlatformError> {
    ClipboardContext::new().map_err(|error| PlatformError::message(format!("clipboard: {error}")))
}

fn current_text(context: &ClipboardContext) -> Option<String> {
    context.get_text().ok()
}

#[derive(Clone, Debug)]
pub struct ClipboardSnapshot {
    text: Option<String>,
    sequence: u32,
}

impl ClipboardSnapshot {
    pub fn capture(limit_bytes: usize) -> Result<Self, PlatformError> {
        let context = context()?;
        let text = current_text(&context);
        if let Some(value) = text.as_ref()
            && value.len() > limit_bytes
        {
            return Err(PlatformError::message(format!(
                "clipboard snapshot exceeds the {limit_bytes} byte limit"
            )));
        }
        Ok(Self {
            text,
            sequence: SEQUENCE.load(Ordering::SeqCst),
        })
    }

    pub fn sequence(&self) -> u32 {
        self.sequence
    }

    pub fn total_bytes(&self) -> usize {
        self.text.as_ref().map(String::len).unwrap_or(0)
    }

    pub fn is_complete(&self) -> bool {
        true
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_none()
    }

    pub fn formats(&self) -> Vec<u32> {
        if self.text.is_some() {
            vec![13]
        } else {
            Vec::new()
        }
    }

    pub fn restore_if_unchanged(
        &self,
        expected_sequence: u32,
    ) -> Result<RestoreOutcome, PlatformError> {
        let context = context()?;
        let unchanged = {
            let guard = LAST_WRITE
                .lock()
                .map_err(|_| PlatformError::message("clipboard state is unavailable"))?;
            match guard.as_ref() {
                Some((sequence, written)) => {
                    *sequence == expected_sequence
                        && *sequence == SEQUENCE.load(Ordering::SeqCst)
                        && current_text(&context).as_deref() == Some(written.as_str())
                }
                None => false,
            }
        };
        if !unchanged {
            return Ok(RestoreOutcome {
                restored: false,
                skipped_because_changed: true,
                failed_formats: 0,
            });
        }
        self.restore_unconditionally()
    }

    pub fn restore_unconditionally(&self) -> Result<RestoreOutcome, PlatformError> {
        let context = context()?;
        let failed_formats = match self.text.as_ref() {
            Some(text) => match context.set_text(text.clone()) {
                Ok(()) => 0,
                Err(_) => 1,
            },
            None => match context.clear() {
                Ok(()) => 0,
                Err(_) => 1,
            },
        };
        Ok(RestoreOutcome {
            restored: true,
            skipped_because_changed: false,
            failed_formats,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub restored: bool,
    pub skipped_because_changed: bool,
    pub failed_formats: usize,
}

pub fn sequence_number() -> u32 {
    SEQUENCE.load(Ordering::SeqCst)
}

pub fn write_unicode_text(text: &str) -> Result<u32, PlatformError> {
    let context = context()?;
    context
        .set_text(text.to_string())
        .map_err(|error| PlatformError::message(format!("clipboard write failed: {error}")))?;
    let sequence = SEQUENCE.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    if let Ok(mut guard) = LAST_WRITE.lock() {
        *guard = Some((sequence, text.to_string()));
    }
    Ok(sequence)
}

pub fn read_unicode_text() -> Result<Option<String>, PlatformError> {
    let context = context()?;
    Ok(current_text(&context))
}

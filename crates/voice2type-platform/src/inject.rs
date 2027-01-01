use std::thread;
use std::time::Duration;

use voice2type_core::config::{InsertionMode, PasteChord};
use voice2type_core::insertion::{InsertionMethod, PasteShortcut, choose_method, paste_shortcut};
use voice2type_core::shortcut::Platform;

use crate::clipboard::{
    ClipboardSnapshot, DEFAULT_SNAPSHOT_LIMIT, RestoreOutcome, write_unicode_text,
};
use crate::input::{
    send_paste_cmd_v, send_paste_ctrl_shift_v, send_paste_ctrl_v, send_unicode_text,
    wait_modifiers_released,
};
use crate::target::{RecheckResult, TargetSnapshot, recheck_target, target_requires_elevation};

pub const CLIPBOARD_SETTLE_MS: u64 = 400;
pub const MODIFIER_WAIT_MS: u64 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertReport {
    pub inserted: bool,
    pub method: InsertionMethod,
    pub target_valid: bool,
    pub blocked_reason: Option<String>,
    pub clipboard_restored: Option<RestoreOutcome>,
    pub detail: String,
}

impl InsertReport {
    fn blocked(method: InsertionMethod, reason: impl Into<String>) -> Self {
        Self {
            inserted: false,
            method,
            target_valid: false,
            blocked_reason: Some(reason.into()),
            clipboard_restored: None,
            detail: String::new(),
        }
    }

    fn failed(method: InsertionMethod, detail: impl Into<String>) -> Self {
        Self {
            inserted: false,
            method,
            target_valid: true,
            blocked_reason: None,
            clipboard_restored: None,
            detail: detail.into(),
        }
    }
}

pub fn recheck_before_insert(target: &TargetSnapshot) -> RecheckResult {
    if target_requires_elevation(target.pid) {
        return RecheckResult {
            valid: false,
            state: target.state,
            detail: "Target is running as administrator".to_string(),
        };
    }
    recheck_target(target, Duration::from_millis(150))
}

pub fn insert_text(
    text: &str,
    mode: InsertionMode,
    chord: PasteChord,
    target: &TargetSnapshot,
) -> InsertReport {
    let platform = Platform::current();
    let chosen = choose_method(platform, mode, text);
    if !wait_modifiers_released(MODIFIER_WAIT_MS) {
        return InsertReport::blocked(chosen, "shortcut modifiers are still held");
    }
    let check = recheck_before_insert(target);
    if !check.valid {
        return InsertReport::blocked(chosen, check.detail);
    }
    match chosen {
        InsertionMethod::DirectUnicode => match send_unicode_text(text) {
            Ok(()) => InsertReport {
                inserted: true,
                method: InsertionMethod::DirectUnicode,
                target_valid: true,
                blocked_reason: None,
                clipboard_restored: None,
                detail: "sent with KEYEVENTF_UNICODE".to_string(),
            },
            Err(error) => InsertReport::failed(InsertionMethod::DirectUnicode, error.to_string()),
        },
        InsertionMethod::ClipboardPaste => {
            let shortcut = paste_shortcut(platform, chord, false);
            match insert_via_clipboard(text, shortcut, mode, target) {
                ClipboardAttempt::Done(report) => report,
                ClipboardAttempt::Fallback(reason) => match send_unicode_text(text) {
                    Ok(()) => InsertReport {
                        inserted: true,
                        method: InsertionMethod::DirectUnicode,
                        target_valid: true,
                        blocked_reason: None,
                        clipboard_restored: None,
                        detail: format!("clipboard paste skipped ({reason}); used direct Unicode"),
                    },
                    Err(error) => InsertReport::failed(
                        InsertionMethod::ClipboardPaste,
                        format!("{reason}; direct fallback failed: {error}"),
                    ),
                },
            }
        }
    }
}

enum ClipboardAttempt {
    Done(InsertReport),
    Fallback(String),
}

fn insert_via_clipboard(
    text: &str,
    shortcut: PasteShortcut,
    mode: InsertionMode,
    target: &TargetSnapshot,
) -> ClipboardAttempt {
    let snapshot = match ClipboardSnapshot::capture(DEFAULT_SNAPSHOT_LIMIT) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            let reason = format!("clipboard snapshot unavailable: {error}");
            return fallback_or_fail(reason, mode);
        }
    };
    if !snapshot.is_complete() {
        return fallback_or_fail(
            "clipboard holds a format that cannot be snapshotted safely".to_string(),
            mode,
        );
    }
    let sequence = match write_unicode_text(text) {
        Ok(sequence) => sequence,
        Err(error) => {
            return ClipboardAttempt::Done(InsertReport::failed(
                InsertionMethod::ClipboardPaste,
                format!("could not write the clipboard: {error}"),
            ));
        }
    };
    let paste_result = match shortcut {
        PasteShortcut::CtrlV => send_paste_ctrl_v(),
        PasteShortcut::CtrlShiftV => send_paste_ctrl_shift_v(),
        PasteShortcut::CmdV => send_paste_cmd_v(),
    };
    if let Err(error) = paste_result {
        let restored = snapshot
            .restore_if_unchanged(sequence)
            .unwrap_or(RestoreOutcome {
                restored: false,
                skipped_because_changed: true,
                failed_formats: 0,
            });
        let still_valid = recheck_target(target, Duration::from_millis(150));
        if !still_valid.valid {
            return ClipboardAttempt::Done(InsertReport {
                inserted: false,
                method: InsertionMethod::ClipboardPaste,
                target_valid: false,
                blocked_reason: Some(still_valid.detail),
                clipboard_restored: Some(restored),
                detail: format!("paste chord failed: {error}"),
            });
        }
        return fallback_or_fail(format!("paste chord failed: {error}"), mode);
    }
    thread::sleep(Duration::from_millis(CLIPBOARD_SETTLE_MS));
    let restored = match snapshot.restore_if_unchanged(sequence) {
        Ok(outcome) => outcome,
        Err(error) => {
            return ClipboardAttempt::Done(InsertReport {
                inserted: true,
                method: InsertionMethod::ClipboardPaste,
                target_valid: true,
                blocked_reason: None,
                clipboard_restored: Some(RestoreOutcome {
                    restored: false,
                    skipped_because_changed: false,
                    failed_formats: usize::MAX,
                }),
                detail: format!("clipboard paste sent, but restore failed: {error}"),
            });
        }
    };
    ClipboardAttempt::Done(InsertReport {
        inserted: true,
        method: InsertionMethod::ClipboardPaste,
        target_valid: true,
        blocked_reason: None,
        clipboard_restored: Some(restored),
        detail: if restored.skipped_because_changed {
            "clipboard was changed by another application and left untouched".to_string()
        } else {
            "clipboard content restored".to_string()
        },
    })
}

fn fallback_or_fail(reason: String, mode: InsertionMode) -> ClipboardAttempt {
    if mode == InsertionMode::Clipboard {
        ClipboardAttempt::Done(InsertReport::failed(
            InsertionMethod::ClipboardPaste,
            reason,
        ))
    } else {
        ClipboardAttempt::Fallback(reason)
    }
}

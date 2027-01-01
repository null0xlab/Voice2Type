use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use voice2type_core::config::{InsertionMode, PasteChord};
use voice2type_platform::{TargetSnapshot, capture_target, insert_text};

#[derive(Clone, Debug)]
pub enum InjectCommand {
    Insert {
        id: u64,
        text: String,
        mode: InsertionMode,
        chord: PasteChord,
        target: Option<Box<TargetSnapshot>>,
    },
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InjectOutcome {
    pub id: u64,
    pub inserted: bool,
    pub target_valid: bool,
    pub blocked_reason: Option<String>,
    pub detail: String,
}

pub struct Injector {
    pub tx: Sender<InjectCommand>,
    pub rx: Receiver<InjectOutcome>,
    join: Option<JoinHandle<()>>,
}

impl Injector {
    pub fn send(&self, command: InjectCommand) {
        let _ = self.tx.send(command);
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        let _ = self.tx.send(InjectCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn spawn_injector() -> Result<Injector, String> {
    let (cmd_tx, cmd_rx) = channel::<InjectCommand>();
    let (result_tx, result_rx) = channel::<InjectOutcome>();
    let join = thread::Builder::new()
        .name("voice2type-injector".to_string())
        .spawn(move || injector_loop(cmd_rx, result_tx))
        .map_err(|error| format!("could not start the text insertion thread: {error}"))?;
    Ok(Injector {
        tx: cmd_tx,
        rx: result_rx,
        join: Some(join),
    })
}

fn injector_loop(rx: Receiver<InjectCommand>, tx: Sender<InjectOutcome>) {
    while let Ok(command) = rx.recv() {
        match command {
            InjectCommand::Shutdown => break,
            InjectCommand::Insert {
                id,
                text,
                mode,
                chord,
                target,
            } => {
                let snapshot = target
                    .map(|snapshot| *snapshot)
                    .unwrap_or_else(|| capture_target(Duration::from_millis(150)));
                let outcome = if snapshot.hwnd == 0 {
                    InjectOutcome {
                        id,
                        inserted: false,
                        target_valid: false,
                        blocked_reason: Some("no foreground window".to_string()),
                        detail: String::new(),
                    }
                } else {
                    let report = insert_text(&text, mode, chord, &snapshot);
                    InjectOutcome {
                        id,
                        inserted: report.inserted,
                        target_valid: report.target_valid,
                        blocked_reason: report.blocked_reason,
                        detail: report.detail,
                    }
                };
                if tx.send(outcome).is_err() {
                    break;
                }
            }
        }
    }
}

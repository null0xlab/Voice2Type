use std::path::PathBuf;
use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender, unbounded};
use voice2type_asr::{AsrSession, EngineConfig, LoadedModel};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelTarget {
    pub pack_id: String,
    pub language: String,
    pub asr_path: PathBuf,
    pub vad_path: PathBuf,
}

#[derive(Clone, Debug)]
pub enum AsrCommand {
    Load {
        target: ModelTarget,
        engine: EngineConfig,
    },
    BeginSession {
        target: ModelTarget,
        engine: EngineConfig,
        pre_roll: Vec<f32>,
    },
    Push(Vec<f32>),
    Finish,
    CancelSession,
    Unload,
    Shutdown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AsrEvent {
    Loaded {
        pack_id: String,
        language: String,
        chunk_ms: u32,
    },
    LoadFailed {
        pack_id: String,
        language: String,
        message: String,
    },
    SessionReady {
        language: String,
        preview: String,
    },
    Partial {
        text: String,
        eou: Option<f32>,
    },
    Final {
        text: String,
        audio_seconds: f32,
    },
    SessionFailed {
        message: String,
    },
    Unloaded,
}

pub struct AsrHandle {
    pub tx: Sender<AsrCommand>,
    pub rx: Receiver<AsrEvent>,
    join: Option<JoinHandle<()>>,
}

impl AsrHandle {
    pub fn send(&self, command: AsrCommand) {
        let _ = self.tx.send(command);
    }
}

impl Drop for AsrHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(AsrCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn spawn_asr_worker() -> Result<AsrHandle, String> {
    let (cmd_tx, cmd_rx) = unbounded();
    let (ev_tx, ev_rx) = unbounded();
    let join = thread::Builder::new()
        .name("voice2type-asr".to_string())
        .spawn(move || worker_loop(cmd_rx, ev_tx))
        .map_err(|error| format!("could not start the speech recognition thread: {error}"))?;
    Ok(AsrHandle {
        tx: cmd_tx,
        rx: ev_rx,
        join: Some(join),
    })
}

struct Loaded {
    pack_id: String,
    model: LoadedModel,
}

enum SessionExit {
    Done,
    Shutdown,
}

fn worker_loop(cmd_rx: Receiver<AsrCommand>, ev_tx: Sender<AsrEvent>) {
    let mut loaded: Option<Loaded> = None;
    while let Ok(command) = cmd_rx.recv() {
        match command {
            AsrCommand::Shutdown => break,
            AsrCommand::Unload => {
                loaded = None;
                let _ = ev_tx.send(AsrEvent::Unloaded);
            }
            AsrCommand::CancelSession | AsrCommand::Push(_) | AsrCommand::Finish => {}
            AsrCommand::Load { target, engine } => {
                if let Some(loaded) = ensure_loaded(&mut loaded, &target, engine, &ev_tx) {
                    let _ = ev_tx.send(AsrEvent::Loaded {
                        pack_id: loaded.pack_id.clone(),
                        language: target.language,
                        chunk_ms: loaded.model.chunk_ms(),
                    });
                }
            }
            AsrCommand::BeginSession {
                target,
                engine,
                pre_roll,
            } => {
                let Some(loaded) = ensure_loaded(&mut loaded, &target, engine, &ev_tx) else {
                    continue;
                };
                let _ = ev_tx.send(AsrEvent::Loaded {
                    pack_id: loaded.pack_id.clone(),
                    language: target.language.clone(),
                    chunk_ms: loaded.model.chunk_ms(),
                });
                let outcome = run_session(loaded, &target, engine, pre_roll, &cmd_rx, &ev_tx);
                if matches!(outcome, SessionExit::Shutdown) {
                    break;
                }
            }
        }
    }
}

fn ensure_loaded<'a>(
    loaded: &'a mut Option<Loaded>,
    target: &ModelTarget,
    engine: EngineConfig,
    ev_tx: &Sender<AsrEvent>,
) -> Option<&'a mut Loaded> {
    let needs_load = loaded
        .as_ref()
        .is_none_or(|current| current.pack_id != target.pack_id);
    if needs_load {
        *loaded = None;
        match LoadedModel::load(&target.asr_path, &target.vad_path, engine) {
            Ok(model) => {
                if let Err(error) = model.require_language(&target.language) {
                    let _ = ev_tx.send(AsrEvent::LoadFailed {
                        pack_id: target.pack_id.clone(),
                        language: target.language.clone(),
                        message: error.to_string(),
                    });
                    return None;
                }
                *loaded = Some(Loaded {
                    pack_id: target.pack_id.clone(),
                    model,
                });
            }
            Err(error) => {
                let _ = ev_tx.send(AsrEvent::LoadFailed {
                    pack_id: target.pack_id.clone(),
                    language: target.language.clone(),
                    message: error.to_string(),
                });
                return None;
            }
        }
    }
    let current = loaded.as_mut()?;
    if let Err(error) = current.model.require_language(&target.language) {
        let _ = ev_tx.send(AsrEvent::LoadFailed {
            pack_id: target.pack_id.clone(),
            language: target.language.clone(),
            message: error.to_string(),
        });
        return None;
    }
    Some(current)
}

struct PumpResult {
    preview: String,
    eou: Option<f32>,
    changed: bool,
}

fn pump(session: &mut AsrSession<'_>, pending: &mut Vec<f32>, chunk_samples: usize) -> PumpResult {
    let chunk_samples = chunk_samples.max(1);
    let mut preview = session.preview_text();
    let mut eou = None;
    let mut changed = false;
    while pending.len() >= chunk_samples {
        let block: Vec<f32> = pending.drain(..chunk_samples).collect();
        let update = session.push(&block);
        preview = update.preview;
        changed |= update.changed;
        if let Some(event) = update.eou {
            eou = Some(event.p);
        }
    }
    PumpResult {
        preview,
        eou,
        changed,
    }
}

fn run_session(
    loaded: &Loaded,
    target: &ModelTarget,
    engine: EngineConfig,
    pre_roll: Vec<f32>,
    cmd_rx: &Receiver<AsrCommand>,
    ev_tx: &Sender<AsrEvent>,
) -> SessionExit {
    let mut session = match loaded.model.start_session(&target.language, engine) {
        Ok(session) => session,
        Err(error) => {
            let _ = ev_tx.send(AsrEvent::SessionFailed {
                message: error.to_string(),
            });
            return SessionExit::Done;
        }
    };
    let chunk_samples = loaded.model.chunk_samples();
    let mut pending = pre_roll;
    let initial = pump(&mut session, &mut pending, chunk_samples);
    let _ = ev_tx.send(AsrEvent::SessionReady {
        language: session.language().to_string(),
        preview: initial.preview,
    });
    if initial.changed {
        let _ = ev_tx.send(AsrEvent::Partial {
            text: session.preview_text(),
            eou: initial.eou,
        });
    }
    loop {
        match cmd_rx.recv() {
            Ok(AsrCommand::Push(pcm)) => {
                pending.extend_from_slice(&pcm);
                let result = pump(&mut session, &mut pending, chunk_samples);
                if result.changed || result.eou.is_some() {
                    let _ = ev_tx.send(AsrEvent::Partial {
                        text: result.preview,
                        eou: result.eou,
                    });
                }
            }
            Ok(AsrCommand::Finish) => {
                if !pending.is_empty() {
                    let rest = std::mem::take(&mut pending);
                    let update = session.push(&rest);
                    if update.changed {
                        let _ = ev_tx.send(AsrEvent::Partial {
                            text: update.preview,
                            eou: update.eou.map(|event| event.p),
                        });
                    }
                }
                let transcript = session.finish();
                let _ = ev_tx.send(AsrEvent::Final {
                    text: transcript.text,
                    audio_seconds: transcript.audio_seconds,
                });
                return SessionExit::Done;
            }
            Ok(AsrCommand::CancelSession) => return SessionExit::Done,
            Ok(AsrCommand::Shutdown) => return SessionExit::Shutdown,
            Ok(AsrCommand::Load { .. })
            | Ok(AsrCommand::BeginSession { .. })
            | Ok(AsrCommand::Unload)
            | Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_events_keep_their_shape() {
        let command = AsrCommand::Push(vec![0.0; 320]);
        match command {
            AsrCommand::Push(pcm) => assert_eq!(pcm.len(), 320),
            _ => panic!("unexpected command"),
        }
        let event = AsrEvent::Final {
            text: "hello".to_string(),
            audio_seconds: 1.0,
        };
        assert_eq!(
            event,
            AsrEvent::Final {
                text: "hello".to_string(),
                audio_seconds: 1.0
            }
        );
    }
}

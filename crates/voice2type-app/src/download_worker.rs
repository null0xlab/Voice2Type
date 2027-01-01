use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver as JobReceiver, Sender as JobSender, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, TryRecvError as CommandTryRecvError, unbounded};
use voice2type_asr::download::{
    DownloadStage, local_model_languages, register_local_unverified, remove_partial_download,
};
use voice2type_asr::{
    DownloadError, DownloadOutcome, DownloadProgress, ModelStore, Registry, download_pack,
    download_shared_vad, install_local_compressed, install_local_uncompressed,
};
use voice2type_core::catalog::{self, Pack};
use voice2type_core::i18n::{t, tf};
use voice2type_ui::DownloadRowStatus;

const PROGRESS_EMIT_MS: u64 = 100;
const COMMAND_POLL_MS: u64 = 25;
pub const MAX_CONCURRENT_PACKS: usize = 3;

#[derive(Debug)]
pub enum DownloadCommand {
    Install(Vec<String>),
    Cancel(String),
    Resume(String),
    Remove(String),
    Import(PathBuf),
    ClearPartials,
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum DownloadEvent {
    Update {
        rows: BTreeMap<String, DownloadRowStatus>,
        registry: Registry,
    },
    Notice {
        message: String,
        error: bool,
    },
}

pub struct DownloadHandle {
    pub tx: Sender<DownloadCommand>,
    pub rx: Receiver<DownloadEvent>,
    join: Option<JoinHandle<()>>,
}

impl DownloadHandle {
    pub fn send(&self, command: DownloadCommand) {
        let _ = self.tx.send(command);
    }
}

impl Drop for DownloadHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(DownloadCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn spawn_download_worker(store: ModelStore) -> Result<DownloadHandle, String> {
    let (cmd_tx, cmd_rx) = unbounded();
    let (ev_tx, ev_rx) = unbounded();
    let join = thread::Builder::new()
        .name("voice2type-download".to_string())
        .spawn(move || Worker::new(store, cmd_rx, ev_tx).run())
        .map_err(|error| format!("could not start the model download thread: {error}"))?;
    Ok(DownloadHandle {
        tx: cmd_tx,
        rx: ev_rx,
        join: Some(join),
    })
}

#[derive(Clone, Debug)]
enum VadState {
    NotStarted,
    Running,
    Done(Result<(), String>),
}

#[derive(Clone)]
struct VadGate {
    inner: Arc<(Mutex<VadState>, Condvar)>,
}

impl VadGate {
    fn new() -> Self {
        Self {
            inner: Arc::new((Mutex::new(VadState::NotStarted), Condvar::new())),
        }
    }
}

enum JobMessage {
    Progress {
        id: String,
        progress: DownloadProgress,
        is_vad: bool,
    },
    Finished {
        id: String,
        result: Result<DownloadOutcome, DownloadError>,
    },
}

struct ActiveJob {
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

struct Worker {
    store: ModelStore,
    cmd_rx: Receiver<DownloadCommand>,
    ev_tx: Sender<DownloadEvent>,
    queue: VecDeque<String>,
    active: HashMap<String, ActiveJob>,
    job_tx: JobSender<JobMessage>,
    job_rx: JobReceiver<JobMessage>,
    vad_gate: VadGate,
    rows: BTreeMap<String, DownloadRowStatus>,
    registry: Registry,
    shutdown: bool,
    pending_remove: Option<String>,
    last_emit: Instant,
}

impl Worker {
    fn new(
        store: ModelStore,
        cmd_rx: Receiver<DownloadCommand>,
        ev_tx: Sender<DownloadEvent>,
    ) -> Self {
        let registry = store.load_registry().unwrap_or_default();
        let rows = initial_rows(&store, &registry);
        let (job_tx, job_rx) = channel();
        Self {
            store,
            cmd_rx,
            ev_tx,
            queue: VecDeque::new(),
            active: HashMap::new(),
            job_tx,
            job_rx,
            vad_gate: VadGate::new(),
            rows,
            registry,
            shutdown: false,
            pending_remove: None,
            last_emit: Instant::now() - Duration::from_millis(PROGRESS_EMIT_MS),
        }
    }

    fn emit(&mut self) {
        self.last_emit = Instant::now();
        let _ = self.ev_tx.send(DownloadEvent::Update {
            rows: self.rows.clone(),
            registry: self.registry.clone(),
        });
    }

    fn emit_if_due(&mut self, force: bool) {
        if force || self.last_emit.elapsed() >= Duration::from_millis(PROGRESS_EMIT_MS) {
            self.emit();
        }
    }

    fn notice(&self, message: impl Into<String>, error: bool) {
        let _ = self.ev_tx.send(DownloadEvent::Notice {
            message: message.into(),
            error,
        });
    }

    fn reload_registry(&mut self) {
        self.registry = self.store.load_registry().unwrap_or_default();
    }

    fn run(mut self) {
        self.emit();
        loop {
            self.drain_jobs();
            self.drain_commands();
            if self.shutdown {
                break;
            }
            self.dispatch();
            match self
                .cmd_rx
                .recv_timeout(Duration::from_millis(COMMAND_POLL_MS))
            {
                Ok(command) => self.apply_command(command),
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
        }
        let active: Vec<ActiveJob> = self.active.drain().map(|(_, job)| job).collect();
        for job in &active {
            job.cancel.store(true, Ordering::SeqCst);
        }
        for job in active {
            if let Some(join) = job.join {
                let _ = join.join();
            }
        }
    }

    fn drain_commands(&mut self) {
        loop {
            match self.cmd_rx.try_recv() {
                Ok(command) => self.apply_command(command),
                Err(CommandTryRecvError::Empty) | Err(CommandTryRecvError::Disconnected) => return,
            }
        }
    }

    fn drain_jobs(&mut self) {
        loop {
            match self.job_rx.try_recv() {
                Ok(message) => self.handle_job_message(message),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => return,
            }
        }
    }

    fn handle_job_message(&mut self, message: JobMessage) {
        match message {
            JobMessage::Progress {
                id,
                progress,
                is_vad,
            } => {
                let pack_total = catalog::pack_by_id(&id)
                    .map(|pack| pack.compressed_size)
                    .unwrap_or(progress.total)
                    .max(1);
                let total = if is_vad {
                    progress.total.max(1)
                } else {
                    pack_total
                };
                let status = match progress.stage {
                    DownloadStage::Downloading => DownloadRowStatus::Downloading {
                        downloaded: progress.downloaded.min(total),
                        total,
                        speed_bps: progress.speed_bps,
                        eta_secs: progress.eta_secs,
                    },
                    DownloadStage::Verifying => DownloadRowStatus::Verifying,
                    DownloadStage::Installing => DownloadRowStatus::Installing,
                };
                if self.rows.contains_key(&id) {
                    self.rows.insert(id, status);
                }
                self.emit_if_due(false);
            }
            JobMessage::Finished { id, result } => {
                if let Some(job) = self.active.remove(&id)
                    && let Some(join) = job.join
                {
                    let _ = join.join();
                }
                self.reload_registry();
                let pack_total = catalog::pack_by_id(&id)
                    .map(|pack| pack.compressed_size)
                    .unwrap_or(0);
                match result {
                    Ok(DownloadOutcome::Installed { .. }) => {
                        if self.pending_remove.as_deref() == Some(id.as_str()) {
                            self.pending_remove = None;
                            let _ = self.store.remove_pack(&id);
                            if let Some(pack) = catalog::pack_by_id(&id) {
                                remove_partial_download(&self.store, pack.file_name);
                            }
                            self.reload_registry();
                            self.rows.insert(id, DownloadRowStatus::NotInstalled);
                        } else {
                            self.rows
                                .insert(id, DownloadRowStatus::Installed { verified: true });
                        }
                    }
                    Ok(DownloadOutcome::Cancelled) | Err(DownloadError::Cancelled) => {
                        if self.pending_remove.as_deref() == Some(id.as_str()) {
                            self.pending_remove = None;
                            let _ = self.store.remove_pack(&id);
                            if let Some(pack) = catalog::pack_by_id(&id) {
                                remove_partial_download(&self.store, pack.file_name);
                            }
                            self.reload_registry();
                            self.rows.insert(id, DownloadRowStatus::NotInstalled);
                        } else {
                            let downloaded = catalog::pack_by_id(&id)
                                .and_then(|pack| {
                                    fs::metadata(self.store.part_path(pack.file_name)).ok()
                                })
                                .map(|meta| meta.len().min(pack_total))
                                .unwrap_or(0);
                            self.rows.insert(
                                id,
                                DownloadRowStatus::Paused {
                                    downloaded,
                                    total: pack_total,
                                },
                            );
                        }
                    }
                    Err(error) => {
                        self.pending_remove = None;
                        self.rows.insert(
                            id,
                            DownloadRowStatus::Error {
                                message: error.to_string(),
                            },
                        );
                    }
                }
                self.emit();
            }
        }
    }

    fn dispatch(&mut self) {
        while self.active.len() < MAX_CONCURRENT_PACKS {
            let Some(id) = self.queue.pop_front() else {
                break;
            };
            let Some(pack) = catalog::pack_by_id(&id) else {
                self.rows.insert(
                    id,
                    DownloadRowStatus::Error {
                        message: t("this pack is not in the model catalog").to_string(),
                    },
                );
                self.emit();
                continue;
            };
            if self.registry.is_installed(&id) && self.store.pack_file_present(&id) {
                self.rows
                    .insert(id, DownloadRowStatus::Installed { verified: true });
                self.emit();
                continue;
            }
            if self.active.contains_key(&id) {
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let store = self.store.clone();
            let tx = self.job_tx.clone();
            let gate = self.vad_gate.clone();
            let job_cancel = cancel.clone();
            let spawned = thread::Builder::new()
                .name(format!("voice2type-pack-{id}"))
                .spawn(move || run_pack_job(store, pack, job_cancel, tx, gate));
            match spawned {
                Ok(join) => {
                    self.active.insert(
                        id.clone(),
                        ActiveJob {
                            cancel,
                            join: Some(join),
                        },
                    );
                    self.rows.insert(id, DownloadRowStatus::Queued);
                }
                Err(error) => {
                    self.rows.insert(
                        id,
                        DownloadRowStatus::Error {
                            message: format!("could not start the download thread: {error}"),
                        },
                    );
                }
            }
            self.emit_if_due(false);
        }
    }

    fn apply_command(&mut self, command: DownloadCommand) {
        match command {
            DownloadCommand::Shutdown => {
                self.shutdown = true;
                for job in self.active.values() {
                    job.cancel.store(true, Ordering::SeqCst);
                }
            }
            DownloadCommand::Install(ids) => {
                let mut changed = false;
                for id in ids {
                    let Some(_pack) = catalog::pack_by_id(&id) else {
                        continue;
                    };
                    if self.registry.is_installed(&id) && self.store.pack_file_present(&id) {
                        self.rows
                            .insert(id, DownloadRowStatus::Installed { verified: true });
                        changed = true;
                        continue;
                    }
                    if self.active.contains_key(&id)
                        || self.queue.iter().any(|queued| queued == &id)
                    {
                        continue;
                    }
                    self.queue.push_back(id.clone());
                    self.rows.insert(id, DownloadRowStatus::Queued);
                    changed = true;
                }
                if changed {
                    self.emit();
                }
            }
            DownloadCommand::Cancel(id) => {
                let mut changed = false;
                if let Some(job) = self.active.get(&id) {
                    job.cancel.store(true, Ordering::SeqCst);
                } else if let Some(position) = self.queue.iter().position(|queued| queued == &id) {
                    self.queue.remove(position);
                    if let Some(pack) = catalog::pack_by_id(&id) {
                        let downloaded = fs::metadata(self.store.part_path(pack.file_name))
                            .map(|meta| meta.len().min(pack.compressed_size))
                            .unwrap_or(0);
                        self.rows.insert(
                            id,
                            DownloadRowStatus::Paused {
                                downloaded,
                                total: pack.compressed_size,
                            },
                        );
                        changed = true;
                    }
                }
                if changed {
                    self.emit();
                }
            }
            DownloadCommand::Resume(id) => {
                let Some(pack) = catalog::pack_by_id(&id) else {
                    return;
                };
                let resumable = matches!(
                    self.rows.get(&id),
                    Some(DownloadRowStatus::Paused { .. } | DownloadRowStatus::Error { .. })
                );
                if !resumable {
                    return;
                }
                if self.registry.is_installed(&id) && self.store.pack_file_present(&id) {
                    self.rows
                        .insert(id, DownloadRowStatus::Installed { verified: true });
                    self.emit();
                    return;
                }
                if !self.active.contains_key(&id) && !self.queue.iter().any(|queued| queued == &id)
                {
                    self.queue.push_back(id.clone());
                }
                self.rows.insert(id.clone(), DownloadRowStatus::Queued);
                let _ = pack;
                self.emit();
            }
            DownloadCommand::Remove(id) => {
                let mut changed = false;
                if let Some(job) = self.active.get(&id) {
                    job.cancel.store(true, Ordering::SeqCst);
                    self.pending_remove = Some(id);
                    return;
                }
                if let Some(position) = self.queue.iter().position(|queued| queued == &id) {
                    self.queue.remove(position);
                    changed = true;
                }
                if let Some(pack) = catalog::pack_by_id(&id) {
                    remove_partial_download(&self.store, pack.file_name);
                }
                if self.registry.is_installed(&id) || self.store.pack_dir(&id).exists() {
                    if let Err(error) = self.store.remove_pack(&id) {
                        self.rows.insert(
                            id.clone(),
                            DownloadRowStatus::Error {
                                message: error.to_string(),
                            },
                        );
                        self.emit();
                        return;
                    }
                    self.reload_registry();
                    changed = true;
                }
                if let Some(status) = self.rows.get_mut(&id) {
                    *status = DownloadRowStatus::NotInstalled;
                    changed = true;
                }
                if changed {
                    self.emit();
                }
            }
            DownloadCommand::ClearPartials => {
                let ids: Vec<String> = self
                    .rows
                    .iter()
                    .filter(|(id, status)| {
                        matches!(status, DownloadRowStatus::Paused { .. })
                            && !self.active.contains_key(*id)
                            && !self.queue.iter().any(|queued| queued == *id)
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in ids {
                    if let Some(pack) = catalog::pack_by_id(&id) {
                        remove_partial_download(&self.store, pack.file_name);
                    }
                    self.rows.insert(id, DownloadRowStatus::NotInstalled);
                }
                self.emit();
            }
            DownloadCommand::Import(path) => {
                self.run_import(&path);
                self.emit();
            }
        }
    }

    fn run_import(&mut self, path: &Path) {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            self.notice(
                t("Import failed: the selected file has no usable name"),
                true,
            );
            return;
        };
        if !path.is_file() {
            self.notice(t("Import failed: the selected file does not exist"), true);
            return;
        }
        let compressed = file_name.ends_with(".tzf.gz");
        if !compressed && !file_name.ends_with(".tzf") {
            self.notice(
                t("Import failed: choose a .tzf.gz or .tzf model file"),
                true,
            );
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let store = self.store.clone();
        let registry = store.load_registry().unwrap_or_default();
        if !store.shared_verified(&registry) {
            let mut progress_cb = |_progress: DownloadProgress| {};
            if let Err(error) = download_shared_vad(&store, cancelled.clone(), &mut progress_cb) {
                self.notice(
                    tf(
                        "Import failed: could not install the shared speech detector: {error}",
                        &[("error", &error.to_string())],
                    ),
                    true,
                );
                return;
            }
            self.reload_registry();
        }
        if let Some(pack) = catalog::pack_by_file_name(file_name) {
            let result = if compressed {
                install_local_compressed(&store, pack, path)
            } else {
                install_local_uncompressed(&store, pack, path)
            };
            match result {
                Ok(_) => {
                    self.reload_registry();
                    self.rows.insert(
                        pack.id.to_string(),
                        DownloadRowStatus::Installed { verified: true },
                    );
                    self.notice(
                        tf("Installed {id} from a local file", &[("id", pack.id)]),
                        false,
                    );
                }
                Err(error) => {
                    self.notice(
                        tf("Import failed: {error}", &[("error", &error.to_string())]),
                        true,
                    );
                }
            }
            return;
        }
        if compressed {
            self.notice(
                t("Import failed: unknown .tzf.gz packs cannot be verified; extract it and import the .tzf file"),
                true,
            );
            return;
        }
        let stem = Path::new(file_name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("model");
        let id = format!("local-{}", sanitize_id(stem));
        let target_dir = store.pack_dir(&id);
        let target_path = store.asr_path(&id);
        if let Err(error) = fs::create_dir_all(&target_dir) {
            self.notice(
                tf("Import failed: {error}", &[("error", &error.to_string())]),
                true,
            );
            return;
        }
        if let Err(error) = fs::copy(path, &target_path) {
            let _ = fs::remove_dir_all(&target_dir);
            self.notice(
                tf("Import failed: {error}", &[("error", &error.to_string())]),
                true,
            );
            return;
        }
        let languages = match local_model_languages(&target_path, &store.vad_path()) {
            Ok(languages) => languages,
            Err(error) => {
                let _ = fs::remove_dir_all(&target_dir);
                self.notice(
                    tf(
                        "Import failed: the model could not be loaded: {error}",
                        &[("error", &error.to_string())],
                    ),
                    true,
                );
                return;
            }
        };
        let sha256 = match voice2type_asr::sha256_file_hex(&target_path) {
            Ok(hash) => hash,
            Err(error) => {
                let _ = fs::remove_dir_all(&target_dir);
                self.notice(
                    tf("Import failed: {error}", &[("error", &error.to_string())]),
                    true,
                );
                return;
            }
        };
        let bytes = fs::metadata(&target_path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        if let Err(error) = register_local_unverified(&store, &id, languages.clone(), sha256, bytes)
        {
            let _ = fs::remove_dir_all(&target_dir);
            self.notice(
                tf("Import failed: {error}", &[("error", &error.to_string())]),
                true,
            );
            return;
        }
        self.reload_registry();
        self.notice(
            tf(
                "Imported local model {id} for {languages} (unverified)",
                &[("id", &id), ("languages", &languages.join(", "))],
            ),
            false,
        );
    }
}

fn run_pack_job(
    store: ModelStore,
    pack: &'static Pack,
    cancel: Arc<AtomicBool>,
    tx: JobSender<JobMessage>,
    gate: VadGate,
) {
    let id = pack.id.to_string();
    if let Err(error) = ensure_vad(&store, &cancel, &tx, &id, &gate) {
        let _ = tx.send(JobMessage::Finished {
            id,
            result: Err(error),
        });
        return;
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(JobMessage::Finished {
            id,
            result: Err(DownloadError::Cancelled),
        });
        return;
    }
    let mut progress_cb = |progress: DownloadProgress| {
        let _ = tx.send(JobMessage::Progress {
            id: id.clone(),
            progress,
            is_vad: false,
        });
    };
    let result = download_pack(&store, pack, cancel.clone(), &mut progress_cb);
    let _ = tx.send(JobMessage::Finished { id, result });
}

fn ensure_vad(
    store: &ModelStore,
    cancel: &Arc<AtomicBool>,
    tx: &JobSender<JobMessage>,
    id: &str,
    gate: &VadGate,
) -> Result<(), DownloadError> {
    loop {
        let mut state = gate
            .inner
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match state.clone() {
            VadState::Done(Ok(())) => return Ok(()),
            VadState::Done(Err(message)) => return Err(DownloadError::Store(message)),
            VadState::Running => {
                if cancel.load(Ordering::SeqCst) {
                    return Err(DownloadError::Cancelled);
                }
                let (guard, _) = gate
                    .inner
                    .1
                    .wait_timeout(state, Duration::from_millis(80))
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                drop(guard);
            }
            VadState::NotStarted => {
                if cancel.load(Ordering::SeqCst) {
                    return Err(DownloadError::Cancelled);
                }
                let registry = store.load_registry().unwrap_or_default();
                if store.shared_verified(&registry) {
                    *state = VadState::Done(Ok(()));
                    gate.inner.1.notify_all();
                    return Ok(());
                }
                *state = VadState::Running;
                drop(state);
                let mut progress_cb = |progress: DownloadProgress| {
                    let _ = tx.send(JobMessage::Progress {
                        id: id.to_string(),
                        progress,
                        is_vad: true,
                    });
                };
                let result = download_shared_vad(store, cancel.clone(), &mut progress_cb);
                let mut state = gate
                    .inner
                    .0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                match result {
                    Ok(_) => {
                        *state = VadState::Done(Ok(()));
                        gate.inner.1.notify_all();
                        return Ok(());
                    }
                    Err(DownloadError::Cancelled) => {
                        *state = VadState::NotStarted;
                        gate.inner.1.notify_all();
                        return Err(DownloadError::Cancelled);
                    }
                    Err(error) => {
                        let message = tf(
                            "shared speech detector download failed: {error}",
                            &[("error", &error.to_string())],
                        );
                        *state = VadState::NotStarted;
                        gate.inner.1.notify_all();
                        return Err(DownloadError::Store(message));
                    }
                }
            }
        }
    }
}

fn sanitize_id(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "model".to_string()
    } else {
        trimmed
    }
}

fn initial_rows(store: &ModelStore, registry: &Registry) -> BTreeMap<String, DownloadRowStatus> {
    let mut rows = BTreeMap::new();
    for pack in catalog::PACKS.iter() {
        let status = if registry.is_installed(pack.id) && store.pack_file_present(pack.id) {
            let verified = registry
                .pack(pack.id)
                .map(|installed| installed.verified)
                .unwrap_or(false);
            DownloadRowStatus::Installed { verified }
        } else if let Ok(meta) = fs::metadata(store.part_path(pack.file_name)) {
            DownloadRowStatus::Paused {
                downloaded: meta.len().min(pack.compressed_size),
                total: pack.compressed_size,
            }
        } else {
            DownloadRowStatus::NotInstalled
        };
        rows.insert(pack.id.to_string(), status);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_file_stems_become_safe_ids() {
        assert_eq!(sanitize_id("My Model (v2)"), "my-model--v2");
        assert_eq!(sanitize_id("---"), "model");
        assert_eq!(sanitize_id("bn_small"), "bn_small");
    }

    #[test]
    fn initial_rows_cover_every_catalog_pack() {
        let dir = std::env::temp_dir().join(format!(
            "voice2type-dl-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let store = ModelStore::new(&dir);
        let rows = initial_rows(&store, &Registry::default());
        assert_eq!(rows.len(), catalog::PACKS.len());
        assert!(
            rows.values()
                .all(|status| *status == DownloadRowStatus::NotInstalled)
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

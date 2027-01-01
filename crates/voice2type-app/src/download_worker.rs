use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use voice2type_asr::download::{DownloadStage, local_model_languages, register_local_unverified};
use voice2type_asr::{
    DownloadOutcome, DownloadProgress, ModelStore, Registry, download_pack, download_shared_vad,
    install_local_compressed, install_local_uncompressed,
};
use voice2type_core::catalog::{self, Pack};
use voice2type_core::i18n::{t, tf};
use voice2type_ui::DownloadRowStatus;

const PROGRESS_EMIT_MS: u64 = 100;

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

struct Worker {
    store: ModelStore,
    cmd_rx: Receiver<DownloadCommand>,
    ev_tx: Sender<DownloadEvent>,
    queue: VecDeque<String>,
    rows: BTreeMap<String, DownloadRowStatus>,
    registry: Registry,
    shutdown: bool,
    pending_remove: Option<String>,
    cancelled: Arc<AtomicBool>,
}

impl Worker {
    fn new(
        store: ModelStore,
        cmd_rx: Receiver<DownloadCommand>,
        ev_tx: Sender<DownloadEvent>,
    ) -> Self {
        let registry = store.load_registry().unwrap_or_default();
        let rows = initial_rows(&store, &registry);
        Self {
            store,
            cmd_rx,
            ev_tx,
            queue: VecDeque::new(),
            rows,
            registry,
            shutdown: false,
            pending_remove: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    fn emit(&self) {
        let _ = self.ev_tx.send(DownloadEvent::Update {
            rows: self.rows.clone(),
            registry: self.registry.clone(),
        });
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
        let cancelled = Arc::new(AtomicBool::new(false));
        self.emit();
        loop {
            self.drain_pending(None, &cancelled);
            if self.shutdown {
                break;
            }
            if let Some(id) = self.queue.pop_front() {
                if let Some(pack) = catalog::pack_by_id(&id) {
                    self.run_install(pack);
                } else {
                    self.rows.insert(
                        id,
                        DownloadRowStatus::Error {
                            message: t("this pack is not in the model catalog").to_string(),
                        },
                    );
                }
                self.emit();
                continue;
            }
            match self.cmd_rx.recv() {
                Ok(command) => {
                    let changed = self.apply_command(command, None, &cancelled);
                    if self.shutdown {
                        break;
                    }
                    if changed {
                        self.emit();
                    }
                }
                Err(_) => break,
            }
        }
        let _ = self.cancelled.swap(false, Ordering::SeqCst);
    }

    fn drain_pending(&mut self, active: Option<&str>, cancelled: &Arc<AtomicBool>) {
        loop {
            match self.cmd_rx.try_recv() {
                Ok(command) => {
                    self.apply_command(command, active, cancelled);
                    if self.shutdown {
                        return;
                    }
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => return,
            }
        }
    }

    fn apply_command(
        &mut self,
        command: DownloadCommand,
        active: Option<&str>,
        cancelled: &Arc<AtomicBool>,
    ) -> bool {
        match command {
            DownloadCommand::Shutdown => {
                self.shutdown = true;
                cancelled.store(true, Ordering::SeqCst);
                true
            }
            DownloadCommand::Install(ids) => {
                let mut changed = false;
                for id in ids {
                    let Some(pack) = catalog::pack_by_id(&id) else {
                        continue;
                    };
                    if self.registry.is_installed(&id) && self.store.pack_file_present(&id) {
                        self.rows
                            .insert(id, DownloadRowStatus::Installed { verified: true });
                        changed = true;
                        continue;
                    }
                    if active == Some(id.as_str()) || self.queue.iter().any(|queued| queued == &id)
                    {
                        continue;
                    }
                    self.queue.push_back(id.clone());
                    self.rows.insert(id, DownloadRowStatus::Queued);
                    changed = true;
                    let _ = pack;
                }
                changed
            }
            DownloadCommand::Cancel(id) => {
                let mut changed = false;
                if active == Some(id.as_str()) {
                    cancelled.store(true, Ordering::SeqCst);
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
                changed
            }
            DownloadCommand::Resume(id) => {
                let Some(pack) = catalog::pack_by_id(&id) else {
                    return false;
                };
                let resumable = matches!(
                    self.rows.get(&id),
                    Some(DownloadRowStatus::Paused { .. } | DownloadRowStatus::Error { .. })
                );
                if !resumable {
                    return false;
                }
                if self.registry.is_installed(&id) && self.store.pack_file_present(&id) {
                    self.rows
                        .insert(id, DownloadRowStatus::Installed { verified: true });
                    return true;
                }
                if active != Some(id.as_str()) && !self.queue.iter().any(|queued| queued == &id) {
                    self.queue.push_back(id.clone());
                }
                self.rows.insert(id.clone(), DownloadRowStatus::Queued);
                let _ = pack;
                true
            }
            DownloadCommand::Remove(id) => {
                if active == Some(id.as_str()) {
                    cancelled.store(true, Ordering::SeqCst);
                    self.pending_remove = Some(id);
                    return false;
                }
                let mut changed = false;
                if let Some(position) = self.queue.iter().position(|queued| queued == &id) {
                    self.queue.remove(position);
                    changed = true;
                }
                if let Some(pack) = catalog::pack_by_id(&id) {
                    let _ = self.store.remove_partial(pack.file_name);
                }
                if self.registry.is_installed(&id) || self.store.pack_dir(&id).exists() {
                    if let Err(error) = self.store.remove_pack(&id) {
                        self.rows.insert(
                            id.clone(),
                            DownloadRowStatus::Error {
                                message: error.to_string(),
                            },
                        );
                        return true;
                    }
                    self.reload_registry();
                    changed = true;
                }
                if let Some(status) = self.rows.get_mut(&id) {
                    *status = DownloadRowStatus::NotInstalled;
                    changed = true;
                }
                changed
            }
            DownloadCommand::ClearPartials => {
                if let Ok(entries) = fs::read_dir(self.store.partial_dir()) {
                    for entry in entries.flatten() {
                        let _ = fs::remove_file(entry.path());
                    }
                }
                let ids: Vec<String> = self
                    .rows
                    .iter()
                    .filter(|(id, status)| {
                        matches!(status, DownloadRowStatus::Paused { .. })
                            && active != Some(id.as_str())
                            && !self.queue.iter().any(|queued| queued == *id)
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in ids {
                    self.rows.insert(id, DownloadRowStatus::NotInstalled);
                }
                true
            }
            DownloadCommand::Import(path) => {
                self.run_import(&path);
                self.emit();
                false
            }
        }
    }

    fn finish_removal_if_needed(&mut self, active: &str) {
        let should_remove = self.pending_remove.as_deref() == Some(active);
        self.pending_remove = None;
        if should_remove {
            let _ = self.store.remove_pack(active);
            if let Some(pack) = catalog::pack_by_id(active) {
                let _ = self.store.remove_partial(pack.file_name);
            }
            self.reload_registry();
            if self.rows.contains_key(active) {
                self.rows
                    .insert(active.to_string(), DownloadRowStatus::NotInstalled);
            }
        }
    }

    fn run_install(&mut self, pack: &'static Pack) {
        let store = self.store.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let vad_total = catalog::VAD.compressed_size;
        let pack_total = pack.compressed_size;
        if !store.shared_verified(&self.registry) {
            self.rows.insert(
                pack.id.to_string(),
                DownloadRowStatus::Downloading {
                    downloaded: 0,
                    total: vad_total,
                },
            );
            self.emit();
            let mut last_emit = Instant::now() - Duration::from_millis(PROGRESS_EMIT_MS);
            let mut progress_cb = |progress: DownloadProgress| {
                self.drain_pending(Some(pack.id), &cancelled);
                self.rows.insert(
                    pack.id.to_string(),
                    DownloadRowStatus::Downloading {
                        downloaded: progress.downloaded.min(progress.total.max(1)),
                        total: progress.total.max(1),
                    },
                );
                if last_emit.elapsed() >= Duration::from_millis(PROGRESS_EMIT_MS) {
                    last_emit = Instant::now();
                    self.emit();
                }
            };
            let vad_result = download_shared_vad(&store, cancelled.clone(), &mut progress_cb);
            self.reload_registry();
            match vad_result {
                Ok(DownloadOutcome::Installed { .. }) => {}
                Ok(DownloadOutcome::Cancelled) => {
                    self.finish_removal_if_needed(pack.id);
                    self.rows.insert(
                        pack.id.to_string(),
                        DownloadRowStatus::Paused {
                            downloaded: 0,
                            total: pack_total,
                        },
                    );
                    return;
                }
                Err(error) => {
                    self.rows.insert(
                        pack.id.to_string(),
                        DownloadRowStatus::Error {
                            message: tf(
                                "shared speech detector download failed: {error}",
                                &[("error", &error.to_string())],
                            ),
                        },
                    );
                    return;
                }
            }
        }
        self.rows.insert(
            pack.id.to_string(),
            DownloadRowStatus::Downloading {
                downloaded: 0,
                total: pack_total,
            },
        );
        self.emit();
        let mut last_emit = Instant::now() - Duration::from_millis(PROGRESS_EMIT_MS);
        let mut progress_cb = |progress: DownloadProgress| {
            self.drain_pending(Some(pack.id), &cancelled);
            let status = match progress.stage {
                DownloadStage::Downloading => DownloadRowStatus::Downloading {
                    downloaded: progress.downloaded.min(pack_total),
                    total: pack_total,
                },
                DownloadStage::Verifying => DownloadRowStatus::Verifying,
                DownloadStage::Installing => DownloadRowStatus::Installing,
            };
            self.rows.insert(pack.id.to_string(), status);
            if last_emit.elapsed() >= Duration::from_millis(PROGRESS_EMIT_MS) {
                last_emit = Instant::now();
                self.emit();
            }
        };
        let result = download_pack(&store, pack, cancelled.clone(), &mut progress_cb);
        self.reload_registry();
        match result {
            Ok(DownloadOutcome::Installed { .. }) => {
                if self.pending_remove.as_deref() == Some(pack.id) {
                    self.pending_remove = None;
                    let _ = self.store.remove_pack(pack.id);
                    self.reload_registry();
                    self.rows
                        .insert(pack.id.to_string(), DownloadRowStatus::NotInstalled);
                } else {
                    self.rows.insert(
                        pack.id.to_string(),
                        DownloadRowStatus::Installed { verified: true },
                    );
                }
            }
            Ok(DownloadOutcome::Cancelled) => {
                if self.pending_remove.as_deref() == Some(pack.id) {
                    self.finish_removal_if_needed(pack.id);
                } else {
                    let downloaded = fs::metadata(store.part_path(pack.file_name))
                        .map(|meta| meta.len().min(pack_total))
                        .unwrap_or(0);
                    self.rows.insert(
                        pack.id.to_string(),
                        DownloadRowStatus::Paused {
                            downloaded,
                            total: pack_total,
                        },
                    );
                }
            }
            Err(error) => {
                self.finish_removal_if_needed(pack.id);
                self.rows.insert(
                    pack.id.to_string(),
                    DownloadRowStatus::Error {
                        message: error.to_string(),
                    },
                );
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
        let vad_total = catalog::VAD.compressed_size;
        if !store.shared_verified(&self.registry) {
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
            let _ = vad_total;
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

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use voice2type_core::catalog::{Pack, VAD};

use crate::engine::{EngineConfig, LoadedModel};
use crate::store::{
    InstalledPack, ModelStore, SharedAsset, StoreError, installed_pack_from_catalog,
    sha256_bytes_hex, sha256_file_hex, short_hash, unix_now,
};

pub const DOWNLOAD_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartMeta {
    pub url: String,
    pub expected_total_bytes: u64,
    pub validator: Option<String>,
    pub bytes_written: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: u64,
    pub stage: DownloadStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadStage {
    Downloading,
    Verifying,
    Installing,
}

pub type ProgressSink<'a> = &'a mut dyn FnMut(DownloadProgress);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadError {
    Cancelled,
    Http(String),
    HttpStatus(u16),
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
    ShortHash {
        stage: &'static str,
        expected: String,
        actual: String,
    },
    Decompress(String),
    LoadCheck(String),
    Store(String),
    Io(String),
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("download cancelled"),
            Self::Http(message) => write!(f, "network error: {message}"),
            Self::HttpStatus(status) => write!(f, "server returned HTTP {status}"),
            Self::SizeMismatch { expected, actual } => {
                write!(
                    f,
                    "download size mismatch: expected {expected} bytes, got {actual}"
                )
            }
            Self::ShortHash {
                stage,
                expected,
                actual,
            } => write!(
                f,
                "{stage} SHA-256 mismatch: expected {}..., got {}...",
                short_hash(expected),
                short_hash(actual)
            ),
            Self::Decompress(message) => write!(f, "could not decompress model: {message}"),
            Self::LoadCheck(message) => write!(f, "model failed its load check: {message}"),
            Self::Store(message) => f.write_str(message),
            Self::Io(message) => write!(f, "download I/O error: {message}"),
        }
    }
}

impl std::error::Error for DownloadError {}

impl From<StoreError> for DownloadError {
    fn from(error: StoreError) -> Self {
        Self::Store(error.to_string())
    }
}

impl From<std::io::Error> for DownloadError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    Installed { sha256: String, bytes: u64 },
    Cancelled,
}

fn build_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

fn header_value(response: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn parse_content_range_total(value: &str) -> Option<u64> {
    let total = value.rsplit('/').next()?.trim();
    total.parse::<u64>().ok()
}

fn load_meta(
    store: &ModelStore,
    file_name: &str,
    url: &str,
    expected_total: u64,
) -> Option<PartMeta> {
    let raw = fs::read_to_string(store.part_meta_path(file_name)).ok()?;
    let meta: PartMeta = serde_json::from_str(&raw).ok()?;
    if meta.url != url || meta.expected_total_bytes != expected_total {
        return None;
    }
    Some(meta)
}

fn save_meta(store: &ModelStore, file_name: &str, meta: &PartMeta) -> Result<(), DownloadError> {
    let bytes =
        serde_json::to_vec_pretty(meta).map_err(|error| DownloadError::Io(error.to_string()))?;
    crate::store::write_atomic(&store.part_meta_path(file_name), &bytes)?;
    Ok(())
}

fn validate_sha256(stage: &'static str, expected: &str, actual: &str) -> Result<(), DownloadError> {
    if expected.eq_ignore_ascii_case(actual) {
        Ok(())
    } else {
        Err(DownloadError::ShortHash {
            stage,
            expected: expected.to_string(),
            actual: actual.to_string(),
        })
    }
}

fn decompress_and_hash(
    compressed_path: &Path,
    destination: &Path,
    expected_uncompressed: Option<&str>,
) -> Result<String, DownloadError> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let compressed = File::open(compressed_path)?;
    let decoder = GzDecoder::new(compressed);
    let mut output = File::create(destination)?;
    let mut hasher = Sha256::new();
    let mut reader = decoder;
    let mut buffer = vec![0u8; DOWNLOAD_CHUNK_BYTES];
    let mut total: u64 = 0;
    loop {
        let read = reader.read(&mut buffer).map_err(|error| {
            let _ = fs::remove_file(destination);
            DownloadError::Decompress(error.to_string())
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
        total += read as u64;
    }
    output.sync_all()?;
    let actual = hex(&hasher.finalize());
    let _ = total;
    if let Some(expected) = expected_uncompressed
        && let Err(error) = validate_sha256("uncompressed", expected, &actual)
    {
        let _ = fs::remove_file(destination);
        return Err(error);
    }
    Ok(actual)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[derive(Debug)]
struct DownloadedFile {
    bytes: u64,
}

fn download_to_partial(
    store: &ModelStore,
    file_name: &str,
    url: &str,
    expected_bytes: u64,
    expected_sha256: &str,
    cancelled: &AtomicBool,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<DownloadedFile, DownloadError> {
    fs::create_dir_all(store.partial_dir())?;
    let part_path = store.part_path(file_name);
    let mut existing = load_meta(store, file_name, url, expected_bytes);
    let mut written = if part_path.exists() {
        let len = fs::metadata(&part_path)?.len();
        match existing.as_mut() {
            Some(meta) => {
                meta.bytes_written = len;
                len
            }
            None => {
                let _ = fs::remove_file(&part_path);
                0
            }
        }
    } else {
        if existing.is_some() {
            let _ = fs::remove_file(store.part_meta_path(file_name));
            existing = None;
        }
        0
    };
    if written > expected_bytes {
        store.remove_partial(file_name)?;
        written = 0;
        existing = None;
    }
    let agent = build_agent();
    let mut request = agent.get(url);
    if written > 0 {
        request = request.header("Range", format!("bytes={written}-"));
        if let Some(validator) = existing.as_ref().and_then(|meta| meta.validator.clone()) {
            request = request.header("If-Range", validator);
        }
    }
    let mut response = request
        .call()
        .map_err(|error| DownloadError::Http(error.to_string()))?;
    let status = response.status().as_u16();
    if status == 416 {
        store.remove_partial(file_name)?;
        return Err(DownloadError::HttpStatus(416));
    }
    if status != 200 && status != 206 {
        return Err(DownloadError::HttpStatus(status));
    }
    let validator =
        header_value(&response, "etag").or_else(|| header_value(&response, "last-modified"));
    let content_range = header_value(&response, "content-range");
    let mut append = false;
    if status == 206 && written > 0 {
        let stored_validator = existing.as_ref().and_then(|meta| meta.validator.clone());
        let validator_matches = match (&stored_validator, &validator) {
            (Some(stored), Some(current)) => stored == current,
            (None, _) => true,
            (Some(_), None) => false,
        };
        let range_start = content_range
            .as_deref()
            .and_then(|value| value.split_whitespace().nth(1))
            .and_then(|value| value.split('-').next())
            .and_then(|value| value.parse::<u64>().ok());
        if validator_matches && range_start == Some(written) {
            append = true;
        } else {
            written = 0;
        }
    } else {
        written = 0;
    }
    if status == 206 && !append {
        store.remove_partial(file_name)?;
        return Err(DownloadError::Http(
            "server sent an unusable partial response".to_string(),
        ));
    }
    let total_from_range = content_range
        .as_deref()
        .and_then(parse_content_range_total)
        .unwrap_or(expected_bytes);
    if total_from_range != expected_bytes {
        return Err(DownloadError::SizeMismatch {
            expected: expected_bytes,
            actual: total_from_range,
        });
    }
    let mut file = if append {
        let mut file = OpenOptions::new().read(true).write(true).open(&part_path)?;
        file.seek(SeekFrom::End(0))?;
        file
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)?
    };
    let mut meta = PartMeta {
        url: url.to_string(),
        expected_total_bytes: expected_bytes,
        validator: validator.clone(),
        bytes_written: written,
    };
    save_meta(store, file_name, &meta)?;
    progress(DownloadProgress {
        downloaded: written,
        total: expected_bytes,
        stage: DownloadStage::Downloading,
    });
    let mut reader = response.body_mut().as_reader();
    let mut buffer = vec![0u8; DOWNLOAD_CHUNK_BYTES];
    let mut last_reported = written;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            file.flush()?;
            file.sync_all()?;
            meta.bytes_written = written;
            save_meta(store, file_name, &meta)?;
            return Err(DownloadError::Cancelled);
        }
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) => {
                file.flush()?;
                file.sync_all()?;
                meta.bytes_written = written;
                save_meta(store, file_name, &meta)?;
                return Err(DownloadError::Http(error.to_string()));
            }
        };
        if written + read as u64 > expected_bytes {
            drop(file);
            store.remove_partial(file_name)?;
            return Err(DownloadError::SizeMismatch {
                expected: expected_bytes,
                actual: written + read as u64,
            });
        }
        file.write_all(&buffer[..read])?;
        written += read as u64;
        meta.bytes_written = written;
        if written - last_reported >= 256 * 1024 || written == expected_bytes {
            file.flush()?;
            save_meta(store, file_name, &meta)?;
            progress(DownloadProgress {
                downloaded: written,
                total: expected_bytes,
                stage: DownloadStage::Downloading,
            });
            last_reported = written;
        }
    }
    file.flush()?;
    file.sync_all()?;
    meta.bytes_written = written;
    save_meta(store, file_name, &meta)?;
    if written != expected_bytes {
        drop(file);
        store.remove_partial(file_name)?;
        return Err(DownloadError::SizeMismatch {
            expected: expected_bytes,
            actual: written,
        });
    }
    progress(DownloadProgress {
        downloaded: written,
        total: expected_bytes,
        stage: DownloadStage::Verifying,
    });
    let compressed_sha256 = sha256_file_hex(&part_path)?;
    if let Err(error) = validate_sha256("compressed", expected_sha256, &compressed_sha256) {
        drop(file);
        store.remove_partial(file_name)?;
        return Err(error);
    }
    Ok(DownloadedFile { bytes: written })
}

fn decompress_partial_to_tmp(
    store: &ModelStore,
    file_name: &str,
    tmp_path: &Path,
    expected_uncompressed: Option<&str>,
) -> Result<String, DownloadError> {
    let part_path = store.part_path(file_name);
    match decompress_and_hash(&part_path, tmp_path, expected_uncompressed) {
        Ok(hash) => Ok(hash),
        Err(error) => {
            let _ = store.remove_partial(file_name);
            Err(error)
        }
    }
}

fn finalize_rename(tmp_path: &Path, final_path: &Path) -> Result<(), DownloadError> {
    if let Some(parent) = final_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let _ = fs::remove_file(final_path);
    fs::rename(tmp_path, final_path)?;
    Ok(())
}

fn register_pack(
    store: &ModelStore,
    pack: &Pack,
    uncompressed_sha256: String,
    bytes: u64,
) -> Result<(), DownloadError> {
    let mut registry = store.load_registry()?;
    registry.add_pack(installed_pack_from_catalog(
        pack,
        uncompressed_sha256,
        bytes,
    ));
    store.save_registry(&registry)?;
    Ok(())
}

fn verify_asr_load(store: &ModelStore, pack: &Pack) -> Result<(), DownloadError> {
    if !store.vad_path().exists() {
        return Ok(());
    }
    let config = EngineConfig::default();
    let model = LoadedModel::load(&store.asr_path(pack.id), &store.vad_path(), config)
        .map_err(|error| DownloadError::LoadCheck(error.to_string()))?;
    for language in pack.languages {
        if !model.supports_language(language) {
            return Err(DownloadError::LoadCheck(format!(
                "model does not report language {language}"
            )));
        }
    }
    Ok(())
}

pub fn download_pack(
    store: &ModelStore,
    pack: &Pack,
    cancelled: Arc<AtomicBool>,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<DownloadOutcome, DownloadError> {
    let url = pack.url();
    let downloaded = download_to_partial(
        store,
        pack.file_name,
        &url,
        pack.compressed_size,
        pack.compressed_sha256,
        &cancelled,
        progress,
    )?;
    progress(DownloadProgress {
        downloaded: downloaded.bytes,
        total: pack.compressed_size,
        stage: DownloadStage::Installing,
    });
    let tmp_path = store.asr_tmp_path(pack.id);
    let uncompressed =
        decompress_partial_to_tmp(store, pack.file_name, &tmp_path, pack.uncompressed_sha256)?;
    let final_path = store.asr_path(pack.id);
    finalize_rename(&tmp_path, &final_path)?;
    if let Err(error) = verify_asr_load(store, pack) {
        let _ = fs::remove_file(&final_path);
        let _ = fs::remove_dir_all(store.pack_dir(pack.id));
        let _ = store.remove_partial(pack.file_name);
        return Err(error);
    }
    store.remove_partial(pack.file_name)?;
    register_pack(store, pack, uncompressed.clone(), downloaded.bytes)?;
    let installed_bytes = fs::metadata(&final_path)?.len();
    Ok(DownloadOutcome::Installed {
        sha256: uncompressed,
        bytes: installed_bytes,
    })
}

pub fn download_shared_vad(
    store: &ModelStore,
    cancelled: Arc<AtomicBool>,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<DownloadOutcome, DownloadError> {
    let url = VAD.url();
    let downloaded = download_to_partial(
        store,
        VAD.file_name,
        &url,
        VAD.compressed_size,
        VAD.compressed_sha256,
        &cancelled,
        progress,
    )?;
    progress(DownloadProgress {
        downloaded: downloaded.bytes,
        total: VAD.compressed_size,
        stage: DownloadStage::Installing,
    });
    let tmp_path = store.vad_tmp_path();
    let uncompressed =
        decompress_partial_to_tmp(store, VAD.file_name, &tmp_path, VAD.uncompressed_sha256)?;
    let final_path = store.vad_path();
    finalize_rename(&tmp_path, &final_path)?;
    store.remove_partial(VAD.file_name)?;
    let mut registry = store.load_registry()?;
    registry.shared = Some(SharedAsset {
        id: crate::store::SHARED_ID.to_string(),
        sha256: uncompressed.clone(),
        bytes: downloaded.bytes,
        installed_unix: unix_now(),
    });
    store.save_registry(&registry)?;
    Ok(DownloadOutcome::Installed {
        sha256: uncompressed,
        bytes: downloaded.bytes,
    })
}

pub fn install_local_uncompressed(
    store: &ModelStore,
    pack: &Pack,
    source_path: &Path,
) -> Result<InstalledPack, DownloadError> {
    let actual = sha256_file_hex(source_path)?;
    if let Some(expected) = pack.uncompressed_sha256 {
        validate_sha256("uncompressed", expected, &actual)?;
    }
    let tmp_path = store.asr_tmp_path(pack.id);
    if let Some(parent) = tmp_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source_path, &tmp_path)?;
    let final_path = store.asr_path(pack.id);
    finalize_rename(&tmp_path, &final_path)?;
    if let Err(error) = verify_asr_load(store, pack) {
        let _ = fs::remove_file(&final_path);
        return Err(error);
    }
    let bytes = fs::metadata(&final_path)?.len();
    register_pack(store, pack, actual.clone(), bytes)?;
    let registry = store.load_registry()?;
    registry
        .pack(pack.id)
        .cloned()
        .ok_or_else(|| DownloadError::Store("installed pack was not registered".to_string()))
}

pub fn install_local_compressed(
    store: &ModelStore,
    pack: &Pack,
    source_path: &Path,
) -> Result<InstalledPack, DownloadError> {
    let compressed_sha256 = sha256_file_hex(source_path)?;
    validate_sha256("compressed", pack.compressed_sha256, &compressed_sha256)?;
    let byte_len = fs::metadata(source_path)?.len();
    if byte_len != pack.compressed_size {
        return Err(DownloadError::SizeMismatch {
            expected: pack.compressed_size,
            actual: byte_len,
        });
    }
    let tmp_path = store.asr_tmp_path(pack.id);
    let uncompressed = decompress_and_hash(source_path, &tmp_path, pack.uncompressed_sha256)?;
    let final_path = store.asr_path(pack.id);
    finalize_rename(&tmp_path, &final_path)?;
    if let Err(error) = verify_asr_load(store, pack) {
        let _ = fs::remove_file(&final_path);
        return Err(error);
    }
    let installed_bytes = fs::metadata(&final_path)?.len();
    register_pack(store, pack, uncompressed, installed_bytes)?;
    let registry = store.load_registry()?;
    registry
        .pack(pack.id)
        .cloned()
        .ok_or_else(|| DownloadError::Store("installed pack was not registered".to_string()))
}

pub fn local_model_languages(
    asr_path: &Path,
    vad_path: &Path,
) -> Result<Vec<String>, DownloadError> {
    let model = LoadedModel::load(asr_path, vad_path, EngineConfig::default())
        .map_err(|error| DownloadError::LoadCheck(error.to_string()))?;
    Ok(model.langs().to_vec())
}

pub fn register_local_unverified(
    store: &ModelStore,
    id: &str,
    languages: Vec<String>,
    sha256: String,
    bytes: u64,
) -> Result<(), DownloadError> {
    let mut registry = store.load_registry()?;
    registry.add_pack(InstalledPack {
        id: id.to_string(),
        languages,
        verified: false,
        source: "local".to_string(),
        bytes,
        installed_unix: unix_now(),
        compressed_sha256: None,
        uncompressed_sha256: Some(sha256),
    });
    store.save_registry(&registry)?;
    Ok(())
}

pub fn sha256_of_bytes(bytes: &[u8]) -> String {
    sha256_bytes_hex(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::expected_vad_hash;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};
    use voice2type_core::catalog::pack_by_id;

    fn temp_store(label: &str) -> (std::path::PathBuf, ModelStore) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "voice2type-asr-dl-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let store = ModelStore::new(&dir);
        (dir, store)
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn parses_content_range_totals() {
        assert_eq!(parse_content_range_total("bytes 100-199/200"), Some(200));
        assert_eq!(parse_content_range_total("bytes */200"), Some(200));
        assert_eq!(parse_content_range_total("bytes 0-1/*"), None);
        assert_eq!(parse_content_range_total("garbage"), None);
    }

    #[test]
    fn short_hash_reports_prefix() {
        let error = validate_sha256("compressed", &"aa".repeat(32), &"bb".repeat(32)).unwrap_err();
        assert_eq!(
            error,
            DownloadError::ShortHash {
                stage: "compressed",
                expected: "aa".repeat(32),
                actual: "bb".repeat(32),
            }
        );
        assert!(error.to_string().contains("aaaaaaaaaaaa"));
        assert!(error.to_string().contains("bbbbbbbbbbbb"));
    }

    #[test]
    fn decompression_verifies_hash_and_removes_tmp_on_mismatch() {
        let (dir, _store) = temp_store("decompress");
        let source = dir.join("source.gz");
        let destination = dir.join("out.tmp");
        let payload = b"hello model payload";
        fs::write(&source, gzip(payload)).unwrap();
        let expected = sha256_bytes_hex(payload);
        let actual = decompress_and_hash(&source, &destination, Some(&expected)).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(fs::read(&destination).unwrap(), payload);
        let wrong = "00".repeat(32);
        let error = decompress_and_hash(&source, &destination, Some(&wrong)).unwrap_err();
        assert!(matches!(
            error,
            DownloadError::ShortHash {
                stage: "uncompressed",
                ..
            }
        ));
        assert!(!destination.exists());
    }

    #[test]
    fn decompression_detects_corrupt_gzip() {
        let (dir, _store) = temp_store("gzip");
        let source = dir.join("bad.gz");
        let destination = dir.join("out.tmp");
        fs::write(&source, b"not gzip data").unwrap();
        let error = decompress_and_hash(&source, &destination, None).unwrap_err();
        assert!(matches!(error, DownloadError::Decompress(_)));
        assert!(!destination.exists());
    }

    type FakeResponse = (u16, Vec<(&'static str, String)>, Vec<u8>);

    fn spawn_server(responses: Vec<FakeResponse>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for (status, headers, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buffer = [0u8; 4096];
                let _ = stream.read(&mut buffer);
                let reason = match status {
                    200 => "OK",
                    206 => "Partial Content",
                    416 => "Range Not Satisfiable",
                    _ => "Error",
                };
                let mut head = format!(
                    "HTTP/1.1 {status} {reason}\r\nConnection: close\r\nContent-Length: {}\r\n",
                    body.len()
                );
                for (name, value) in headers {
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                head.push_str("\r\n");
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
                stream.flush().unwrap();
            }
        });
        (format!("http://{address}/model.gz"), handle)
    }

    #[test]
    fn download_resumes_with_range_and_if_range() {
        let (dir, store) = temp_store("resume");
        let mut state: u64 = 0x1234_5678;
        let payload: Vec<u8> = (0..120_000)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) as u8
            })
            .collect();
        let compressed = gzip(&payload);
        let hash = sha256_bytes_hex(&compressed);
        let cut = (compressed.len() / 3).max(1000);
        let part = store.part_path("test.tzf.gz");
        fs::create_dir_all(store.partial_dir()).unwrap();
        fs::write(&part, &compressed[..cut]).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let url = format!("http://{address}/model.gz");
        let meta = PartMeta {
            url: url.clone(),
            expected_total_bytes: compressed.len() as u64,
            validator: Some("\"v1\"".to_string()),
            bytes_written: cut as u64,
        };
        save_meta(&store, "test.tzf.gz", &meta).unwrap();
        let rest = compressed[cut..].to_vec();
        let total_len = compressed.len();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
            let expected_range = format!("range: bytes={cut}-");
            assert!(request.contains(&expected_range), "request was {request}");
            assert!(
                request.contains("if-range: \"v1\""),
                "request was {request}"
            );
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nETag: \"v1\"\r\nContent-Length: {}\r\nContent-Range: bytes {cut}-{}/{total_len}\r\n\r\n",
                rest.len(),
                total_len - 1
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&rest).unwrap();
            stream.flush().unwrap();
        });
        let cancelled = AtomicBool::new(false);
        let mut seen = Vec::new();
        let result = download_to_partial(
            &store,
            "test.tzf.gz",
            &url,
            compressed.len() as u64,
            &hash,
            &cancelled,
            &mut |progress| seen.push(progress),
        );
        server.join().unwrap();
        let downloaded = result.unwrap();
        assert_eq!(downloaded.bytes, compressed.len() as u64);
        assert_eq!(fs::read(&part).unwrap(), compressed);
        assert!(
            seen.iter()
                .any(|progress| progress.downloaded == compressed.len() as u64)
        );
        let _ = dir;
    }

    #[test]
    fn download_reports_bad_compressed_hash_and_deletes_partial() {
        let (dir, store) = temp_store("badhash");
        let payload = gzip(&vec![1u8; 1000]);
        let (url, server) = spawn_server(vec![(
            200,
            vec![("ETag", "\"v1\"".to_string())],
            payload.clone(),
        )]);
        let cancelled = AtomicBool::new(false);
        let mut noop = |_progress: DownloadProgress| {};
        let error = download_to_partial(
            &store,
            "bad.tzf.gz",
            &url,
            payload.len() as u64,
            &"00".repeat(32),
            &cancelled,
            &mut noop,
        )
        .unwrap_err();
        server.join().unwrap();
        assert!(matches!(
            error,
            DownloadError::ShortHash {
                stage: "compressed",
                ..
            }
        ));
        assert!(!store.part_path("bad.tzf.gz").exists());
        assert!(!store.part_meta_path("bad.tzf.gz").exists());
        let _ = dir;
    }

    #[test]
    fn download_resets_when_server_ignores_range() {
        let (dir, store) = temp_store("reset");
        let compressed = gzip(&vec![3u8; 120_000]);
        let hash = sha256_bytes_hex(&compressed);
        let (url, server) = spawn_server(vec![(
            200,
            vec![("ETag", "\"v2\"".to_string())],
            compressed.clone(),
        )]);
        fs::create_dir_all(store.partial_dir()).unwrap();
        let part = store.part_path("reset.tzf.gz");
        fs::write(&part, vec![9u8; 5000]).unwrap();
        let meta = PartMeta {
            url: url.clone(),
            expected_total_bytes: compressed.len() as u64,
            validator: Some("\"v1\"".to_string()),
            bytes_written: 5000,
        };
        save_meta(&store, "reset.tzf.gz", &meta).unwrap();
        let cancelled = AtomicBool::new(false);
        let mut noop = |_progress: DownloadProgress| {};
        let downloaded = download_to_partial(
            &store,
            "reset.tzf.gz",
            &url,
            compressed.len() as u64,
            &hash,
            &cancelled,
            &mut noop,
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(downloaded.bytes, compressed.len() as u64);
        assert_eq!(fs::read(&part).unwrap(), compressed);
        let _ = dir;
    }

    #[test]
    fn download_handles_416_and_oversized_body() {
        let (dir, store) = temp_store("416");
        let (url, server) = spawn_server(vec![(416, vec![], vec![])]);
        fs::write(store.partial_dir().join("x.part"), b"x").ok();
        fs::create_dir_all(store.partial_dir()).unwrap();
        let meta = PartMeta {
            url: url.clone(),
            expected_total_bytes: 10,
            validator: Some("\"v1\"".to_string()),
            bytes_written: 1,
        };
        fs::write(store.part_path("x.gz"), b"x").unwrap();
        save_meta(&store, "x.gz", &meta).unwrap();
        let cancelled = AtomicBool::new(false);
        let mut noop = |_progress: DownloadProgress| {};
        let error = download_to_partial(
            &store,
            "x.gz",
            &url,
            10,
            &"00".repeat(32),
            &cancelled,
            &mut noop,
        )
        .unwrap_err();
        server.join().unwrap();
        assert_eq!(error, DownloadError::HttpStatus(416));
        assert!(!store.part_path("x.gz").exists());
        assert!(!store.part_meta_path("x.gz").exists());
        let (url2, server2) = spawn_server(vec![(200, vec![], vec![1u8; 20])]);
        let error = download_to_partial(
            &store,
            "y.gz",
            &url2,
            10,
            &"00".repeat(32),
            &cancelled,
            &mut noop,
        )
        .unwrap_err();
        server2.join().unwrap();
        assert!(matches!(
            error,
            DownloadError::SizeMismatch { expected: 10, .. }
        ));
        let _ = dir;
    }

    #[test]
    fn cancellation_keeps_partial_and_meta() {
        let (dir, store) = temp_store("cancel");
        let payload = vec![5u8; 300_000];
        let (url, server) = spawn_server(vec![(
            200,
            vec![("ETag", "\"v1\"".to_string())],
            payload.clone(),
        )]);
        let cancelled = Arc::new(AtomicBool::new(true));
        let mut noop = |_progress: DownloadProgress| {};
        let error = download_to_partial(
            &store,
            "cancel.tzf.gz",
            &url,
            payload.len() as u64,
            &"00".repeat(32),
            &cancelled,
            &mut noop,
        )
        .unwrap_err();
        let _ = server.join();
        assert_eq!(error, DownloadError::Cancelled);
        assert!(store.part_path("cancel.tzf.gz").exists());
        assert!(store.part_meta_path("cancel.tzf.gz").exists());
        let _ = dir;
    }

    #[test]
    fn catalog_packs_have_pinned_uncompressed_hashes_where_required() {
        let bn = pack_by_id("bn").unwrap();
        assert!(bn.uncompressed_sha256.is_some());
        assert!(
            pack_by_id("en-ru-uk")
                .unwrap()
                .uncompressed_sha256
                .is_some()
        );
        assert_eq!(VAD.uncompressed_sha256, Some(expected_vad_hash()));
    }
}

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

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
pub const PARALLEL_MIN_BYTES: u64 = 4 * 1024 * 1024;
pub const DEFAULT_SEGMENT_COUNT: usize = 4;
pub const MAX_SEGMENT_COUNT: usize = 8;
pub const MIN_SEGMENT_BYTES: u64 = 512 * 1024;
const SEGMENT_MAX_ATTEMPTS: u32 = 5;
const SEGMENT_REPORT_BYTES: u64 = 256 * 1024;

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
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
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
        .max_idle_connections(32)
        .max_idle_connections_per_host(16)
        .max_idle_age(Duration::from_secs(30))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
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

fn parse_content_range_start(value: &str) -> Option<u64> {
    let range = value.trim().strip_prefix("bytes")?.trim();
    range
        .split('/')
        .next()?
        .split('-')
        .next()?
        .trim()
        .parse()
        .ok()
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

struct SpeedMeter {
    last_time: Instant,
    last_bytes: u64,
    bps: f64,
}

impl SpeedMeter {
    fn new(downloaded: u64) -> Self {
        Self {
            last_time: Instant::now(),
            last_bytes: downloaded,
            bps: 0.0,
        }
    }

    fn sample(&mut self, downloaded: u64, total: u64, _force: bool) -> (u64, Option<u64>) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f64();
        if downloaded > self.last_bytes && elapsed >= 0.02 {
            let instant = (downloaded - self.last_bytes) as f64 / elapsed;
            self.bps = if self.bps <= 0.0 {
                instant
            } else {
                self.bps * 0.65 + instant * 0.35
            };
            self.last_time = now;
            self.last_bytes = downloaded;
        }
        let bps = self.bps.max(0.0).round() as u64;
        let eta = if bps > 0 && total > downloaded {
            Some(((total - downloaded) as f64 / bps as f64).ceil() as u64)
        } else {
            None
        };
        (bps, eta)
    }
}

pub fn segment_count_for(total: u64, requested: usize) -> usize {
    if total < PARALLEL_MIN_BYTES {
        return 1;
    }
    let useful = (total / MIN_SEGMENT_BYTES).max(1) as usize;
    requested.clamp(1, MAX_SEGMENT_COUNT).min(useful)
}

fn configured_segment_count() -> usize {
    std::env::var("VOICE2TYPE_DOWNLOAD_SEGMENTS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_SEGMENT_COUNT)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SegmentMeta {
    start: u64,
    end: u64,
    written: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ParallelMeta {
    url: String,
    expected_total_bytes: u64,
    validator: Option<String>,
    segments: Vec<SegmentMeta>,
}

fn parallel_meta_path(store: &ModelStore, file_name: &str) -> PathBuf {
    store
        .partial_dir()
        .join(format!("{file_name}.segments.json"))
}

fn load_parallel_meta(
    store: &ModelStore,
    file_name: &str,
    url: &str,
    expected_total: u64,
) -> Option<ParallelMeta> {
    let raw = fs::read_to_string(parallel_meta_path(store, file_name)).ok()?;
    let meta: ParallelMeta = serde_json::from_str(&raw).ok()?;
    if meta.url != url || meta.expected_total_bytes != expected_total || meta.segments.is_empty() {
        return None;
    }
    let mut cursor = 0u64;
    for segment in &meta.segments {
        if segment.start != cursor
            || segment.end <= segment.start
            || segment.written > segment.end - segment.start
        {
            return None;
        }
        cursor = segment.end;
    }
    if cursor != expected_total {
        return None;
    }
    Some(meta)
}

fn save_parallel_meta(
    store: &ModelStore,
    file_name: &str,
    meta: &ParallelMeta,
) -> Result<(), DownloadError> {
    let bytes =
        serde_json::to_vec_pretty(meta).map_err(|error| DownloadError::Io(error.to_string()))?;
    crate::store::write_atomic(&parallel_meta_path(store, file_name), &bytes)?;
    Ok(())
}

pub fn remove_partial_download(store: &ModelStore, file_name: &str) {
    let _ = store.remove_partial(file_name);
    let segments = parallel_meta_path(store, file_name);
    if segments.exists() {
        let _ = fs::remove_file(segments);
    }
}

fn validators_match(stored: &Option<String>, current: &Option<String>) -> bool {
    match (stored, current) {
        (Some(stored), Some(current)) => stored == current,
        (None, _) => true,
        (Some(_), None) => false,
    }
}

fn plan_segments(total: u64, count: usize) -> Vec<SegmentMeta> {
    let count = count.max(1) as u64;
    let base = total / count;
    let remainder = total % count;
    let mut start = 0u64;
    let mut segments = Vec::with_capacity(count as usize);
    for index in 0..count {
        let size = base + if index < remainder { 1 } else { 0 };
        if size == 0 {
            continue;
        }
        segments.push(SegmentMeta {
            start,
            end: start + size,
            written: 0,
        });
        start += size;
    }
    segments
}

#[cfg(windows)]
fn write_all_at(file: &File, mut buffer: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buffer.is_empty() {
        let written = file.seek_write(buffer, offset)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write download segment",
            ));
        }
        offset += written as u64;
        buffer = &buffer[written..];
    }
    Ok(())
}

#[cfg(unix)]
fn write_all_at(file: &File, mut buffer: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    while !buffer.is_empty() {
        let written = file.write_at(buffer, offset)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write download segment",
            ));
        }
        offset += written as u64;
        buffer = &buffer[written..];
    }
    Ok(())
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
        remove_partial_download(store, file_name);
        written = 0;
        existing = None;
    }
    let mut hasher = Sha256::new();
    if written == expected_bytes && expected_bytes > 0 {
        let mut hashed = 0u64;
        hash_prefix(&part_path, written, &mut hasher, &mut hashed)?;
        progress(DownloadProgress {
            downloaded: written,
            total: expected_bytes,
            stage: DownloadStage::Verifying,
            speed_bps: 0,
            eta_secs: None,
        });
        let compressed_sha256 = hex(&hasher.finalize());
        validate_sha256("compressed", expected_sha256, &compressed_sha256)?;
        return Ok(DownloadedFile { bytes: written });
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
        remove_partial_download(store, file_name);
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
        let range_start = content_range
            .as_deref()
            .and_then(|value| value.split_whitespace().nth(1))
            .and_then(|value| value.split('-').next())
            .and_then(|value| value.parse::<u64>().ok());
        if validators_match(&stored_validator, &validator) && range_start == Some(written) {
            append = true;
        } else {
            written = 0;
        }
    } else {
        written = 0;
    }
    if status == 206 && !append {
        remove_partial_download(store, file_name);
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
    let mut meter = SpeedMeter::new(written);
    hasher = Sha256::new();
    let mut hashed = 0u64;
    if append && written > 0 {
        hash_prefix(&part_path, written, &mut hasher, &mut hashed)?;
        file.seek(SeekFrom::End(0))?;
    }
    let mut meta = PartMeta {
        url: url.to_string(),
        expected_total_bytes: expected_bytes,
        validator: validator.clone(),
        bytes_written: written,
    };
    save_meta(store, file_name, &meta)?;
    let (speed_bps, eta_secs) = meter.sample(written, expected_bytes, true);
    progress(DownloadProgress {
        downloaded: written,
        total: expected_bytes,
        stage: DownloadStage::Downloading,
        speed_bps,
        eta_secs,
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
            remove_partial_download(store, file_name);
            return Err(DownloadError::SizeMismatch {
                expected: expected_bytes,
                actual: written + read as u64,
            });
        }
        file.write_all(&buffer[..read])?;
        hasher.update(&buffer[..read]);
        written += read as u64;
        meta.bytes_written = written;
        if written - last_reported >= 256 * 1024 || written == expected_bytes {
            file.flush()?;
            save_meta(store, file_name, &meta)?;
            let (speed_bps, eta_secs) = meter.sample(written, expected_bytes, false);
            progress(DownloadProgress {
                downloaded: written,
                total: expected_bytes,
                stage: DownloadStage::Downloading,
                speed_bps,
                eta_secs,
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
        remove_partial_download(store, file_name);
        return Err(DownloadError::SizeMismatch {
            expected: expected_bytes,
            actual: written,
        });
    }
    progress(DownloadProgress {
        downloaded: written,
        total: expected_bytes,
        stage: DownloadStage::Verifying,
        speed_bps: 0,
        eta_secs: None,
    });
    let compressed_sha256 = hex(&hasher.finalize());
    if let Err(error) = validate_sha256("compressed", expected_sha256, &compressed_sha256) {
        drop(file);
        remove_partial_download(store, file_name);
        return Err(error);
    }
    Ok(DownloadedFile { bytes: written })
}

fn hash_prefix(
    path: &Path,
    limit: u64,
    hasher: &mut Sha256,
    hashed: &mut u64,
) -> Result<(), DownloadError> {
    let mut file = File::open(path)?;
    let mut remaining = limit.saturating_sub(*hashed);
    let mut buffer = vec![0u8; DOWNLOAD_CHUNK_BYTES];
    while remaining > 0 {
        let want = (remaining as usize).min(buffer.len());
        let read = file.read(&mut buffer[..want])?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        *hashed += read as u64;
        remaining -= read as u64;
    }
    Ok(())
}

enum ProbeOutcome {
    Range(Option<String>),
    NoRange,
}

fn probe_range(
    agent: &ureq::Agent,
    url: &str,
    expected_bytes: u64,
) -> Result<ProbeOutcome, DownloadError> {
    let response = agent
        .get(url)
        .header("Range", "bytes=0-0")
        .call()
        .map_err(|error| DownloadError::Http(error.to_string()))?;
    let status = response.status().as_u16();
    match status {
        206 => {
            let total = header_value(&response, "content-range")
                .as_deref()
                .and_then(parse_content_range_total);
            if total != Some(expected_bytes) {
                return Ok(ProbeOutcome::NoRange);
            }
            let validator = header_value(&response, "etag")
                .or_else(|| header_value(&response, "last-modified"));
            Ok(ProbeOutcome::Range(validator))
        }
        200 | 416 => Ok(ProbeOutcome::NoRange),
        other => Err(DownloadError::HttpStatus(other)),
    }
}

enum SegmentMessage {
    Progress,
    Done(Result<(), SegmentFailure>),
}

enum SegmentFailure {
    Cancelled,
    Aborted,
    Fallback(String),
    Fatal(DownloadError),
}

#[allow(clippy::too_many_arguments)]
fn segment_worker(
    agent: ureq::Agent,
    url: String,
    part_path: PathBuf,
    start: u64,
    end: u64,
    expected_total: u64,
    initial_written: u64,
    validator: Option<String>,
    cancelled: Arc<AtomicBool>,
    abort: Arc<AtomicBool>,
    written_counter: Arc<AtomicU64>,
    tx: mpsc::Sender<SegmentMessage>,
) {
    let result = run_segment(
        &agent,
        &url,
        &part_path,
        start,
        end,
        expected_total,
        initial_written,
        validator.as_deref(),
        &cancelled,
        &abort,
        &written_counter,
        &tx,
    );
    let _ = tx.send(SegmentMessage::Done(result));
}

#[allow(clippy::too_many_arguments)]
fn run_segment(
    agent: &ureq::Agent,
    url: &str,
    part_path: &Path,
    start: u64,
    end: u64,
    expected_total: u64,
    initial_written: u64,
    validator: Option<&str>,
    cancelled: &AtomicBool,
    abort: &AtomicBool,
    written_counter: &AtomicU64,
    tx: &mpsc::Sender<SegmentMessage>,
) -> Result<(), SegmentFailure> {
    let file = OpenOptions::new()
        .write(true)
        .open(part_path)
        .map_err(|error| SegmentFailure::Fatal(DownloadError::Io(error.to_string())))?;
    let mut position = start + initial_written;
    let mut attempts = 0u32;
    let mut buffer = vec![0u8; DOWNLOAD_CHUNK_BYTES];
    while position < end {
        if cancelled.load(Ordering::Relaxed) {
            return Err(SegmentFailure::Cancelled);
        }
        if abort.load(Ordering::Relaxed) {
            return Err(SegmentFailure::Aborted);
        }
        let mut request = agent
            .get(url)
            .header("Range", format!("bytes={position}-{}", end - 1));
        if let Some(validator) = validator {
            request = request.header("If-Range", validator);
        }
        let mut response = match request.call() {
            Ok(response) => response,
            Err(error) => {
                attempts += 1;
                if attempts > SEGMENT_MAX_ATTEMPTS {
                    return Err(SegmentFailure::Fatal(DownloadError::Http(
                        error.to_string(),
                    )));
                }
                thread::sleep(Duration::from_millis(150 * attempts as u64));
                continue;
            }
        };
        let status = response.status().as_u16();
        match status {
            206 => {
                let range = header_value(&response, "content-range");
                let range_start = range.as_deref().and_then(parse_content_range_start);
                let range_total = range.as_deref().and_then(parse_content_range_total);
                if range_start != Some(position) || range_total != Some(expected_total) {
                    return Err(SegmentFailure::Fallback(
                        "server sent an unexpected Content-Range".to_string(),
                    ));
                }
            }
            200 => {
                return Err(SegmentFailure::Fallback(
                    "server ignored the range request".to_string(),
                ));
            }
            408 | 425 | 429 | 500..=599 => {
                attempts += 1;
                if attempts > SEGMENT_MAX_ATTEMPTS {
                    return Err(SegmentFailure::Fatal(DownloadError::HttpStatus(status)));
                }
                thread::sleep(Duration::from_millis(150 * attempts as u64));
                continue;
            }
            other => {
                return Err(SegmentFailure::Fatal(DownloadError::HttpStatus(other)));
            }
        }
        let mut reader = response.body_mut().as_reader();
        let mut reported = 0u64;
        let mut stream_error: Option<String> = None;
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err(SegmentFailure::Cancelled);
            }
            if abort.load(Ordering::Relaxed) {
                return Err(SegmentFailure::Aborted);
            }
            let remaining = end - position;
            let want = (remaining as usize).min(buffer.len());
            match reader.read(&mut buffer[..want]) {
                Ok(0) => {
                    if position < end {
                        stream_error =
                            Some("connection closed before the range completed".to_string());
                    }
                    break;
                }
                Ok(read) => {
                    if position + read as u64 > end {
                        return Err(SegmentFailure::Fatal(DownloadError::SizeMismatch {
                            expected: end - start,
                            actual: position + read as u64 - start,
                        }));
                    }
                    write_all_at(&file, &buffer[..read], position).map_err(|error| {
                        SegmentFailure::Fatal(DownloadError::Io(error.to_string()))
                    })?;
                    position += read as u64;
                    written_counter.fetch_add(read as u64, Ordering::Relaxed);
                    reported += read as u64;
                    if reported >= SEGMENT_REPORT_BYTES {
                        reported = 0;
                        let _ = tx.send(SegmentMessage::Progress);
                    }
                }
                Err(error) => {
                    stream_error = Some(error.to_string());
                    break;
                }
            }
        }
        if position >= end {
            break;
        }
        let message = stream_error.unwrap_or_else(|| "segment ended early".to_string());
        attempts += 1;
        if attempts > SEGMENT_MAX_ATTEMPTS {
            return Err(SegmentFailure::Fatal(DownloadError::Http(message)));
        }
        thread::sleep(Duration::from_millis(150 * attempts as u64));
    }
    file.sync_all()
        .map_err(|error| SegmentFailure::Fatal(DownloadError::Io(error.to_string())))?;
    Ok(())
}

enum ParallelOutcome {
    Done(DownloadedFile),
    Fallback,
    Failed(DownloadError),
}

#[allow(clippy::too_many_arguments)]
fn download_parallel(
    store: &ModelStore,
    file_name: &str,
    url: &str,
    expected_bytes: u64,
    expected_sha256: &str,
    agent: &ureq::Agent,
    validator: Option<String>,
    existing: Option<ParallelMeta>,
    requested_segments: usize,
    cancelled: &AtomicBool,
    progress: &mut dyn FnMut(DownloadProgress),
) -> Result<ParallelOutcome, DownloadError> {
    let part_path = store.part_path(file_name);
    let wanted = segment_count_for(expected_bytes, requested_segments);
    let reuse = existing.filter(|meta| {
        meta.segments.len() == wanted
            && validators_match(&meta.validator, &validator)
            && fs::metadata(&part_path)
                .map(|entry| entry.len() == expected_bytes)
                .unwrap_or(false)
    });
    let segments = match reuse {
        Some(meta) => meta.segments,
        None => {
            let file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&part_path)?;
            file.set_len(expected_bytes)?;
            file.sync_all()?;
            plan_segments(expected_bytes, wanted)
        }
    };
    let mut meta = ParallelMeta {
        url: url.to_string(),
        expected_total_bytes: expected_bytes,
        validator,
        segments,
    };
    save_parallel_meta(store, file_name, &meta)?;
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let abort_flag = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let mut handles = Vec::with_capacity(meta.segments.len());
    let mut counters = Vec::with_capacity(meta.segments.len());
    let bases: Vec<u64> = meta
        .segments
        .iter()
        .map(|segment| segment.written)
        .collect();
    let mut initial_total = 0u64;
    for segment in &meta.segments {
        let counter = Arc::new(AtomicU64::new(0));
        initial_total += segment.written;
        counters.push(counter.clone());
        let tx = tx.clone();
        let agent = agent.clone();
        let url = url.to_string();
        let part_path = part_path.clone();
        let cancel_flag = cancel_flag.clone();
        let abort_flag = abort_flag.clone();
        let start = segment.start;
        let end = segment.end;
        let initial_written = segment.written;
        let validator = meta.validator.clone();
        let handle = thread::Builder::new()
            .name("voice2type-download-segment".to_string())
            .spawn(move || {
                segment_worker(
                    agent,
                    url,
                    part_path,
                    start,
                    end,
                    expected_bytes,
                    initial_written,
                    validator,
                    cancel_flag,
                    abort_flag,
                    counter,
                    tx,
                );
            })
            .map_err(|error| DownloadError::Io(error.to_string()))?;
        handles.push(handle);
    }
    drop(tx);
    let mut meter = SpeedMeter::new(initial_total);
    let mut last_emit = Instant::now() - Duration::from_millis(100);
    let mut last_save = Instant::now();
    let mut finished = 0usize;
    let total_segments = meta.segments.len();
    let mut failure: Option<SegmentFailure> = None;
    let mut was_cancelled = false;
    let mut reached_total = false;
    let (speed_bps, eta_secs) = meter.sample(initial_total, expected_bytes, true);
    progress(DownloadProgress {
        downloaded: initial_total,
        total: expected_bytes,
        stage: DownloadStage::Downloading,
        speed_bps,
        eta_secs,
    });
    while finished < total_segments {
        if cancelled.load(Ordering::Relaxed) {
            was_cancelled = true;
            break;
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(SegmentMessage::Progress) => {}
            Ok(SegmentMessage::Done(result)) => {
                finished += 1;
                match result {
                    Ok(()) | Err(SegmentFailure::Aborted) => {}
                    Err(SegmentFailure::Cancelled) => {
                        if cancelled.load(Ordering::Relaxed) {
                            was_cancelled = true;
                        }
                    }
                    Err(other) => {
                        if failure.is_none() {
                            failure = Some(other);
                        }
                        abort_flag.store(true, Ordering::Relaxed);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let downloaded = initial_total
            + counters
                .iter()
                .map(|counter| counter.load(Ordering::Relaxed))
                .sum::<u64>();
        let now = Instant::now();
        if last_emit.elapsed() >= Duration::from_millis(100) {
            if last_save.elapsed() >= Duration::from_millis(400) {
                for ((segment, counter), base) in
                    meta.segments.iter_mut().zip(&counters).zip(&bases)
                {
                    let limit = segment.end - segment.start - *base;
                    segment.written = *base + counter.load(Ordering::Relaxed).min(limit);
                }
                let _ = save_parallel_meta(store, file_name, &meta);
                last_save = now;
            }
            let (speed_bps, eta_secs) = meter.sample(downloaded, expected_bytes, false);
            progress(DownloadProgress {
                downloaded,
                total: expected_bytes,
                stage: DownloadStage::Downloading,
                speed_bps,
                eta_secs,
            });
            last_emit = now;
            if downloaded >= expected_bytes && !reached_total {
                reached_total = true;
            }
        }
        if failure.is_some() {
            abort_flag.store(true, Ordering::Relaxed);
            if finished >= total_segments {
                break;
            }
        }
    }
    abort_flag.store(true, Ordering::Relaxed);
    for handle in handles {
        let _ = handle.join();
    }
    for ((segment, counter), base) in meta.segments.iter_mut().zip(&counters).zip(&bases) {
        let limit = segment.end - segment.start - *base;
        segment.written = *base + counter.load(Ordering::Relaxed).min(limit);
    }
    let _ = save_parallel_meta(store, file_name, &meta);
    if let Some(failure) = failure {
        return match failure {
            SegmentFailure::Cancelled | SegmentFailure::Aborted => {
                Ok(ParallelOutcome::Failed(DownloadError::Cancelled))
            }
            SegmentFailure::Fallback(reason) => {
                let _ = reason;
                remove_partial_download(store, file_name);
                Ok(ParallelOutcome::Fallback)
            }
            SegmentFailure::Fatal(error) => Ok(ParallelOutcome::Failed(error)),
        };
    }
    if was_cancelled || cancelled.load(Ordering::Relaxed) {
        return Ok(ParallelOutcome::Failed(DownloadError::Cancelled));
    }
    let complete = meta
        .segments
        .iter()
        .all(|segment| segment.written == segment.end - segment.start);
    if !complete {
        return Ok(ParallelOutcome::Failed(DownloadError::Http(
            "download ended before all segments completed".to_string(),
        )));
    }
    progress(DownloadProgress {
        downloaded: expected_bytes,
        total: expected_bytes,
        stage: DownloadStage::Verifying,
        speed_bps: 0,
        eta_secs: None,
    });
    let compressed_sha256 = sha256_file_hex(&part_path)?;
    if let Err(error) = validate_sha256("compressed", expected_sha256, &compressed_sha256) {
        remove_partial_download(store, file_name);
        return Ok(ParallelOutcome::Failed(error));
    }
    Ok(ParallelOutcome::Done(DownloadedFile {
        bytes: expected_bytes,
    }))
}

fn download_to_partial_resumable(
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
    let part_len = fs::metadata(&part_path).map(|meta| meta.len()).unwrap_or(0);
    let single_meta = load_meta(store, file_name, url, expected_bytes);
    let parallel_meta = load_parallel_meta(store, file_name, url, expected_bytes);
    if parallel_meta.is_none() && part_len > 0 && single_meta.is_some() {
        return download_to_partial(
            store,
            file_name,
            url,
            expected_bytes,
            expected_sha256,
            cancelled,
            progress,
        );
    }
    if parallel_meta.is_none() && (part_len > 0 || single_meta.is_some()) {
        remove_partial_download(store, file_name);
    }
    let requested = configured_segment_count();
    if segment_count_for(expected_bytes, requested) <= 1 {
        return download_to_partial(
            store,
            file_name,
            url,
            expected_bytes,
            expected_sha256,
            cancelled,
            progress,
        );
    }
    let agent = build_agent();
    let validator = match probe_range(&agent, url, expected_bytes)? {
        ProbeOutcome::Range(validator) => validator,
        ProbeOutcome::NoRange => {
            remove_partial_download(store, file_name);
            return download_to_partial(
                store,
                file_name,
                url,
                expected_bytes,
                expected_sha256,
                cancelled,
                progress,
            );
        }
    };
    match download_parallel(
        store,
        file_name,
        url,
        expected_bytes,
        expected_sha256,
        &agent,
        validator,
        parallel_meta,
        requested,
        cancelled,
        progress,
    )? {
        ParallelOutcome::Done(file) => Ok(file),
        ParallelOutcome::Fallback => download_to_partial(
            store,
            file_name,
            url,
            expected_bytes,
            expected_sha256,
            cancelled,
            progress,
        ),
        ParallelOutcome::Failed(error) => Err(error),
    }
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
            remove_partial_download(store, file_name);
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
    store.update_registry(|registry| {
        registry.add_pack(installed_pack_from_catalog(
            pack,
            uncompressed_sha256,
            bytes,
        ));
    })?;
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
    let downloaded = download_to_partial_resumable(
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
        speed_bps: 0,
        eta_secs: None,
    });
    let tmp_path = store.asr_tmp_path(pack.id);
    let uncompressed =
        decompress_partial_to_tmp(store, pack.file_name, &tmp_path, pack.uncompressed_sha256)?;
    let final_path = store.asr_path(pack.id);
    finalize_rename(&tmp_path, &final_path)?;
    if let Err(error) = verify_asr_load(store, pack) {
        let _ = fs::remove_file(&final_path);
        let _ = fs::remove_dir_all(store.pack_dir(pack.id));
        remove_partial_download(store, pack.file_name);
        return Err(error);
    }
    remove_partial_download(store, pack.file_name);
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
    let downloaded = download_to_partial_resumable(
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
        speed_bps: 0,
        eta_secs: None,
    });
    let tmp_path = store.vad_tmp_path();
    let uncompressed =
        decompress_partial_to_tmp(store, VAD.file_name, &tmp_path, VAD.uncompressed_sha256)?;
    let final_path = store.vad_path();
    finalize_rename(&tmp_path, &final_path)?;
    remove_partial_download(store, VAD.file_name);
    store.update_registry(|registry| {
        registry.shared = Some(SharedAsset {
            id: crate::store::SHARED_ID.to_string(),
            sha256: uncompressed.clone(),
            bytes: downloaded.bytes,
            installed_unix: unix_now(),
        });
    })?;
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
    store.update_registry(|registry| {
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
    })?;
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

    fn patterned_payload(len: usize) -> Vec<u8> {
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        (0..len)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) as u8
            })
            .collect()
    }

    type RangeLog = Arc<std::sync::Mutex<Vec<Option<(u64, u64)>>>>;

    struct TestServer {
        url: String,
        log: RangeLog,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl TestServer {
        fn stop(mut self) -> RangeLog {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
            self.log.clone()
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn spawn_range_server(
        payload: Vec<u8>,
        etag: &'static str,
        support_range: bool,
        chunk_delay: Option<Duration>,
    ) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let log: RangeLog = Arc::new(std::sync::Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let log_for_thread = log.clone();
        let stop_for_thread = stop.clone();
        let handle = thread::spawn(move || {
            let mut handlers: Vec<thread::JoinHandle<()>> = Vec::new();
            while !stop_for_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let payload = payload.clone();
                        let log = log_for_thread.clone();
                        handlers.push(thread::spawn(move || {
                            let mut request = Vec::new();
                            let mut buffer = [0u8; 2048];
                            loop {
                                let read = match stream.read(&mut buffer) {
                                    Ok(0) | Err(_) => break,
                                    Ok(read) => read,
                                };
                                request.extend_from_slice(&buffer[..read]);
                                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                                    break;
                                }
                            }
                            let text = String::from_utf8_lossy(&request).to_string();
                            let lower = text.to_ascii_lowercase();
                            let range = lower.lines().find_map(|line| {
                                let value = line.strip_prefix("range: bytes=")?.trim();
                                let (start, end) = value.split_once('-')?;
                                let start = start.parse::<u64>().ok()?;
                                let end = if end.is_empty() {
                                    payload.len() as u64 - 1
                                } else {
                                    end.parse::<u64>().ok()?
                                };
                                Some((start, end))
                            });
                            log.lock().unwrap().push(range);
                            if support_range && let Some((start, end)) = range {
                                let last = payload.len() as u64 - 1;
                                if start > end || start > last {
                                    let head = format!(
                                        "HTTP/1.1 416 Range Not Satisfiable\r\nConnection: close\r\nContent-Length: 0\r\nETag: {etag}\r\n\r\n"
                                    );
                                    let _ = stream.write_all(head.as_bytes());
                                    return;
                                }
                                let end = end.min(last);
                                let body = &payload[start as usize..=end as usize];
                                let head = format!(
                                    "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nETag: {etag}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\n\r\n",
                                    body.len(),
                                    payload.len()
                                );
                                let _ = stream.write_all(head.as_bytes());
                                write_test_body(&mut stream, body, chunk_delay);
                                return;
                            }
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nConnection: close\r\nETag: {etag}\r\nContent-Length: {}\r\n\r\n",
                                payload.len()
                            );
                            let _ = stream.write_all(head.as_bytes());
                            write_test_body(&mut stream, &payload, chunk_delay);
                        }));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
            for handler in handlers {
                let _ = handler.join();
            }
        });
        TestServer {
            url: format!("http://{address}/model.gz"),
            log,
            stop,
            handle: Some(handle),
        }
    }

    fn write_test_body(
        stream: &mut std::net::TcpStream,
        body: &[u8],
        chunk_delay: Option<Duration>,
    ) {
        match chunk_delay {
            None => {
                let _ = stream.write_all(body);
                let _ = stream.flush();
            }
            Some(delay) => {
                for chunk in body.chunks(32 * 1024) {
                    if stream.write_all(chunk).is_err() {
                        return;
                    }
                    let _ = stream.flush();
                    thread::sleep(delay);
                }
            }
        }
    }

    #[test]
    fn segment_count_tuning_and_bounds() {
        assert_eq!(segment_count_for(1024, 4), 1);
        assert_eq!(segment_count_for(PARALLEL_MIN_BYTES - 1, 8), 1);
        assert_eq!(segment_count_for(PARALLEL_MIN_BYTES, 4), 4);
        assert_eq!(segment_count_for(4 * 1024 * 1024, 1), 1);
        assert_eq!(segment_count_for(64 * 1024 * 1024, 4), 4);
        assert_eq!(segment_count_for(1024 * 1024 * 1024, 64), MAX_SEGMENT_COUNT);
        assert_eq!(segment_count_for(8 * MIN_SEGMENT_BYTES, 8), 8);
    }

    #[test]
    fn speed_meter_reports_speed_and_remaining_time() {
        let mut meter = SpeedMeter {
            last_time: Instant::now() - Duration::from_secs(1),
            last_bytes: 0,
            bps: 0.0,
        };
        let (bps, eta) = meter.sample(5_000_000, 10_000_000, false);
        assert!((4_500_000..=5_500_000).contains(&bps), "bps was {bps}");
        assert!(matches!(eta, Some(1) | Some(2)), "eta was {eta:?}");
        let (bps_done, eta_done) = meter.sample(10_000_000, 10_000_000, false);
        assert!(bps_done > 0);
        assert_eq!(eta_done, None);
        let mut fresh = SpeedMeter::new(0);
        let (fresh_bps, fresh_eta) = fresh.sample(0, 1000, true);
        assert_eq!(fresh_bps, 0);
        assert_eq!(fresh_eta, None);
    }

    #[test]
    fn parallel_download_resumes_partial_segments() {
        let (dir, store) = temp_store("parallel-resume");
        let file_name = "big-resume.tzf.gz";
        let payload = patterned_payload((PARALLEL_MIN_BYTES + 123_457) as usize);
        let total = payload.len() as u64;
        let hash = sha256_bytes_hex(&payload);
        let server = spawn_range_server(payload.clone(), "\"v1\"", true, None);
        let mut segments = plan_segments(total, 4);
        assert_eq!(segments.len(), 4);
        fs::create_dir_all(store.partial_dir()).unwrap();
        let part_path = store.part_path(file_name);
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)
            .unwrap();
        file.set_len(total).unwrap();
        for index in [0usize, 2usize] {
            let segment = &mut segments[index];
            let prewritten = (segment.end - segment.start) / 2;
            let start = segment.start as usize;
            let end = start + prewritten as usize;
            write_all_at(&file, &payload[start..end], segment.start).unwrap();
            segment.written = prewritten;
        }
        file.sync_all().unwrap();
        drop(file);
        let meta = ParallelMeta {
            url: server.url.clone(),
            expected_total_bytes: total,
            validator: Some("\"v1\"".to_string()),
            segments: segments.clone(),
        };
        save_parallel_meta(&store, file_name, &meta).unwrap();
        let cancelled = AtomicBool::new(false);
        let mut seen = Vec::new();
        let downloaded = download_to_partial_resumable(
            &store,
            file_name,
            &server.url,
            total,
            &hash,
            &cancelled,
            &mut |progress| seen.push(progress),
        )
        .unwrap();
        assert_eq!(downloaded.bytes, total);
        assert_eq!(fs::read(&part_path).unwrap(), payload);
        let log = server.stop();
        let requests = log.lock().unwrap().clone();
        assert!(requests.contains(&Some((0, 0))));
        for segment in &meta.segments {
            let expected_start = segment.start + segment.written;
            let expected = Some((expected_start, segment.end - 1));
            assert!(
                requests.contains(&expected),
                "missing range request {expected:?} in {requests:?}"
            );
        }
        assert!(seen.iter().any(
            |progress| progress.stage == DownloadStage::Downloading && progress.total == total
        ));
        assert!(
            seen.iter()
                .any(|progress| progress.stage == DownloadStage::Verifying
                    && progress.downloaded == total)
        );
        remove_partial_download(&store, file_name);
        assert!(!part_path.exists());
        assert!(!parallel_meta_path(&store, file_name).exists());
        let _ = dir;
    }

    #[test]
    fn parallel_download_falls_back_when_ranges_are_ignored() {
        let (dir, store) = temp_store("parallel-fallback");
        let file_name = "fallback.tzf.gz";
        let payload = patterned_payload((PARALLEL_MIN_BYTES + 4096) as usize);
        let total = payload.len() as u64;
        let hash = sha256_bytes_hex(&payload);
        let server = spawn_range_server(payload.clone(), "\"v1\"", false, None);
        let cancelled = AtomicBool::new(false);
        let mut seen = Vec::new();
        let downloaded = download_to_partial_resumable(
            &store,
            file_name,
            &server.url,
            total,
            &hash,
            &cancelled,
            &mut |progress| seen.push(progress),
        )
        .unwrap();
        assert_eq!(downloaded.bytes, total);
        assert_eq!(fs::read(store.part_path(file_name)).unwrap(), payload);
        let log = server.stop();
        let requests = log.lock().unwrap().clone();
        assert!(requests.len() >= 2, "requests were {requests:?}");
        assert!(!parallel_meta_path(&store, file_name).exists());
        assert!(
            seen.iter()
                .any(|progress| progress.stage == DownloadStage::Verifying
                    && progress.downloaded == total)
        );
        assert!(
            seen.iter()
                .any(|progress| progress.stage == DownloadStage::Downloading
                    && progress.downloaded == total)
        );
        remove_partial_download(&store, file_name);
        let _ = dir;
    }

    #[test]
    fn parallel_download_cancels_and_resumes_to_completion() {
        let (dir, store) = temp_store("parallel-cancel");
        let file_name = "cancel-big.tzf.gz";
        let payload = patterned_payload((PARALLEL_MIN_BYTES + 777) as usize);
        let total = payload.len() as u64;
        let hash = sha256_bytes_hex(&payload);
        let server = spawn_range_server(
            payload.clone(),
            "\"v2\"",
            true,
            Some(Duration::from_millis(20)),
        );
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel_flag = cancelled.clone();
        let mut progress_cb = |progress: DownloadProgress| {
            if progress.stage == DownloadStage::Downloading
                && progress.downloaded >= 400_000
                && progress.downloaded < total
            {
                cancel_flag.store(true, Ordering::SeqCst);
            }
        };
        let error = download_to_partial_resumable(
            &store,
            file_name,
            &server.url,
            total,
            &hash,
            &cancelled,
            &mut progress_cb,
        )
        .unwrap_err();
        assert_eq!(error, DownloadError::Cancelled);
        let part_path = store.part_path(file_name);
        assert!(part_path.exists());
        assert!(parallel_meta_path(&store, file_name).exists());
        let saved = load_parallel_meta(&store, file_name, &server.url, total).unwrap();
        let partial_bytes: u64 = saved.segments.iter().map(|segment| segment.written).sum();
        assert!(partial_bytes > 0, "no partial progress was saved");
        assert!(partial_bytes < total, "download finished before cancelling");
        assert!(
            saved
                .segments
                .iter()
                .any(|segment| segment.written < segment.end - segment.start)
        );

        let resumed_flag = AtomicBool::new(false);
        let mut noop = |_progress: DownloadProgress| {};
        let downloaded = download_to_partial_resumable(
            &store,
            file_name,
            &server.url,
            total,
            &hash,
            &resumed_flag,
            &mut noop,
        )
        .unwrap();
        assert_eq!(downloaded.bytes, total);
        assert_eq!(fs::read(&part_path).unwrap(), payload);
        let log = server.stop();
        let requests = log.lock().unwrap().clone();
        assert!(requests.iter().filter(|entry| entry.is_some()).count() > 4);
        remove_partial_download(&store, file_name);
        assert!(!part_path.exists());
        assert!(!parallel_meta_path(&store, file_name).exists());
        let _ = dir;
    }
}

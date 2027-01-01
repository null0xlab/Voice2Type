pub mod audio;
pub mod download;
pub mod engine;
pub mod store;

pub use audio::{
    AudioClip, AudioError, encode_wav_float32_mono, encode_wav_pcm16_mono, load_wav_16k_mono,
    parse_wav_bytes, resample, wav_bytes_to_16k_mono,
};
pub use download::{
    DEFAULT_SEGMENT_COUNT, DownloadError, DownloadOutcome, DownloadProgress, PartMeta,
    ProgressSink, download_pack, download_shared_vad, install_local_compressed,
    install_local_uncompressed, remove_partial_download, segment_count_for,
};
pub use engine::{
    AsrError, AsrSession, AsrWord, EngineConfig, Eou, FileTranscript, LoadedModel, SAMPLE_RATE,
    SessionUpdate, assemble_words, default_thread_count,
};
pub use store::{
    ASR_MODEL_FILE, InstalledPack, ModelStore, Registry, SHARED_ID, SharedAsset, StoreError,
    VAD_FILE, installed_pack_from_catalog, sha256_bytes_hex, sha256_file_hex, short_hash,
};

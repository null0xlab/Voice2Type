use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use voice2type_core::catalog::{Pack, VAD};

pub const REGISTRY_SCHEMA: u32 = 1;
pub const SHARED_ID: &str = "_shared";
pub const ASR_MODEL_FILE: &str = "model.tzf";
pub const VAD_FILE: &str = "silero_vad.onnx";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPack {
    pub id: String,
    pub languages: Vec<String>,
    pub verified: bool,
    pub source: String,
    pub bytes: u64,
    pub installed_unix: u64,
    pub compressed_sha256: Option<String>,
    pub uncompressed_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedAsset {
    pub id: String,
    pub sha256: String,
    pub bytes: u64,
    pub installed_unix: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    pub schema: u32,
    #[serde(default)]
    pub packs: Vec<InstalledPack>,
    #[serde(default)]
    pub shared: Option<SharedAsset>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            schema: REGISTRY_SCHEMA,
            packs: Vec::new(),
            shared: None,
        }
    }
}

impl Registry {
    pub fn installed_ids(&self) -> Vec<String> {
        self.packs.iter().map(|pack| pack.id.clone()).collect()
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.packs.iter().any(|pack| pack.id == id)
    }

    pub fn pack(&self, id: &str) -> Option<&InstalledPack> {
        self.packs.iter().find(|pack| pack.id == id)
    }

    pub fn add_pack(&mut self, pack: InstalledPack) {
        if let Some(existing) = self.packs.iter_mut().find(|entry| entry.id == pack.id) {
            *existing = pack;
        } else {
            self.packs.push(pack);
        }
    }

    pub fn remove_pack(&mut self, id: &str) -> Option<InstalledPack> {
        let index = self.packs.iter().position(|pack| pack.id == id)?;
        Some(self.packs.remove(index))
    }

    pub fn shared_installed(&self) -> bool {
        self.shared.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    Io(String),
    Registry(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message) => write!(f, "model store I/O error: {message}"),
            Self::Registry(message) => write!(f, "installed model registry error: {message}"),
        }
    }
}

impl std::error::Error for StoreError {}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_encode(&hasher.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn sha256_reader_hex(mut reader: impl Read) -> Result<String, StoreError> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

pub fn sha256_file_hex(path: &Path) -> Result<String, StoreError> {
    let file = fs::File::open(path).map_err(|error| StoreError::Io(error.to_string()))?;
    sha256_reader_hex(file)
}

pub fn short_hash(hash: &str) -> String {
    hash.chars().take(12).collect()
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let parent = path
        .parent()
        .ok_or_else(|| StoreError::Io("path has no parent directory".to_string()))?;
    fs::create_dir_all(parent).map_err(|error| StoreError::Io(error.to_string()))?;
    let mut tmp_name = path.as_os_str().to_os_string();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    {
        let mut file = fs::File::create(&tmp).map_err(|error| StoreError::Io(error.to_string()))?;
        file.write_all(bytes)
            .map_err(|error| StoreError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| StoreError::Io(error.to_string()))?;
    }
    let mut backup_name = path.as_os_str().to_os_string();
    backup_name.push(".bak");
    let backup = PathBuf::from(backup_name);
    if path.exists() {
        let _ = fs::remove_file(&backup);
        fs::rename(path, &backup).map_err(|error| StoreError::Io(error.to_string()))?;
        match fs::rename(&tmp, path) {
            Ok(()) => {
                let _ = fs::remove_file(&backup);
            }
            Err(error) => {
                let _ = fs::rename(&backup, path);
                let _ = fs::remove_file(&tmp);
                return Err(StoreError::Io(error.to_string()));
            }
        }
    } else {
        fs::rename(&tmp, path).map_err(|error| StoreError::Io(error.to_string()))?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct ModelStore {
    root: PathBuf,
}

impl ModelStore {
    pub fn new(data_dir: impl AsRef<Path>) -> Self {
        Self {
            root: data_dir.as_ref().join("models"),
        }
    }

    pub fn from_models_dir(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            root: models_dir.into(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn registry_path(&self) -> PathBuf {
        self.root.join("installed.json")
    }

    pub fn pack_dir(&self, pack_id: &str) -> PathBuf {
        self.root.join(pack_id)
    }

    pub fn asr_path(&self, pack_id: &str) -> PathBuf {
        self.pack_dir(pack_id).join(ASR_MODEL_FILE)
    }

    pub fn asr_tmp_path(&self, pack_id: &str) -> PathBuf {
        self.pack_dir(pack_id).join("model.tzf.tmp")
    }

    pub fn shared_dir(&self) -> PathBuf {
        self.root.join(SHARED_ID)
    }

    pub fn vad_path(&self) -> PathBuf {
        self.shared_dir().join(VAD_FILE)
    }

    pub fn vad_tmp_path(&self) -> PathBuf {
        self.shared_dir().join("silero_vad.onnx.tmp")
    }

    pub fn partial_dir(&self) -> PathBuf {
        self.root.join("partial")
    }

    pub fn part_path(&self, file_name: &str) -> PathBuf {
        self.partial_dir().join(format!("{file_name}.part"))
    }

    pub fn part_meta_path(&self, file_name: &str) -> PathBuf {
        self.partial_dir().join(format!("{file_name}.part.json"))
    }

    pub fn remove_partial(&self, file_name: &str) -> Result<(), StoreError> {
        for path in [self.part_path(file_name), self.part_meta_path(file_name)] {
            if path.exists() {
                fs::remove_file(&path).map_err(|error| StoreError::Io(error.to_string()))?;
            }
        }
        Ok(())
    }

    pub fn load_registry(&self) -> Result<Registry, StoreError> {
        let path = self.registry_path();
        if !path.exists() {
            return Ok(Registry::default());
        }
        let raw = fs::read_to_string(&path).map_err(|error| StoreError::Io(error.to_string()))?;
        let registry: Registry =
            serde_json::from_str(&raw).map_err(|error| StoreError::Registry(error.to_string()))?;
        if registry.schema != REGISTRY_SCHEMA {
            return Err(StoreError::Registry(format!(
                "unsupported registry schema {}",
                registry.schema
            )));
        }
        Ok(registry)
    }

    pub fn save_registry(&self, registry: &Registry) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec_pretty(registry)
            .map_err(|error| StoreError::Registry(error.to_string()))?;
        write_atomic(&self.registry_path(), &bytes)
    }

    pub fn update_registry(
        &self,
        update: impl FnOnce(&mut Registry),
    ) -> Result<Registry, StoreError> {
        static REGISTRY_LOCK: Mutex<()> = Mutex::new(());
        let _guard = REGISTRY_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut registry = self.load_registry()?;
        update(&mut registry);
        self.save_registry(&registry)?;
        Ok(registry)
    }

    pub fn remove_pack(&self, pack_id: &str) -> Result<Option<InstalledPack>, StoreError> {
        static REGISTRY_LOCK: Mutex<()> = Mutex::new(());
        let _guard = REGISTRY_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut registry = self.load_registry()?;
        let removed = registry.remove_pack(pack_id);
        let dir = self.pack_dir(pack_id);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|error| StoreError::Io(error.to_string()))?;
        }
        self.save_registry(&registry)?;
        Ok(removed)
    }

    pub fn shared_verified(&self, registry: &Registry) -> bool {
        let Some(shared) = &registry.shared else {
            return false;
        };
        let path = self.vad_path();
        if !path.exists() {
            return false;
        }
        sha256_file_hex(&path).is_ok_and(|hash| hash == shared.sha256)
    }

    pub fn pack_file_present(&self, pack_id: &str) -> bool {
        self.asr_path(pack_id).exists()
    }

    pub fn verify_pack_file(&self, pack_id: &str, expected_sha256: Option<&str>) -> bool {
        let path = self.asr_path(pack_id);
        if !path.exists() {
            return false;
        }
        let Some(expected) = expected_sha256 else {
            return true;
        };
        sha256_file_hex(&path).is_ok_and(|hash| hash == expected)
    }
}

pub fn installed_pack_from_catalog(
    pack: &Pack,
    uncompressed_sha256: String,
    bytes: u64,
) -> InstalledPack {
    InstalledPack {
        id: pack.id.to_string(),
        languages: pack
            .languages
            .iter()
            .map(|code| (*code).to_string())
            .collect(),
        verified: true,
        source: "catalog".to_string(),
        bytes,
        installed_unix: unix_now(),
        compressed_sha256: Some(pack.compressed_sha256.to_string()),
        uncompressed_sha256: Some(uncompressed_sha256),
    }
}

pub fn shared_asset_from_hash(sha256: String, bytes: u64) -> SharedAsset {
    SharedAsset {
        id: SHARED_ID.to_string(),
        sha256,
        bytes,
        installed_unix: unix_now(),
    }
}

pub fn expected_vad_hash() -> &'static str {
    VAD.uncompressed_sha256.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_store(label: &str) -> (PathBuf, ModelStore) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "voice2type-asr-store-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let store = ModelStore::new(&dir);
        (dir, store)
    }

    #[test]
    fn layout_matches_plan() {
        let store = ModelStore::new("data");
        assert_eq!(
            store.registry_path(),
            Path::new("data/models/installed.json")
        );
        assert_eq!(store.asr_path("bn"), Path::new("data/models/bn/model.tzf"));
        assert_eq!(
            store.vad_path(),
            Path::new("data/models/_shared/silero_vad.onnx")
        );
        assert_eq!(
            store.part_path("bn.tzf.gz"),
            Path::new("data/models/partial/bn.tzf.gz.part")
        );
        assert_eq!(
            store.part_meta_path("bn.tzf.gz"),
            Path::new("data/models/partial/bn.tzf.gz.part.json")
        );
    }

    #[test]
    fn registry_roundtrip_and_remove() {
        let (_dir, store) = temp_store("registry");
        let mut registry = store.load_registry().unwrap();
        assert!(registry.packs.is_empty());
        assert!(!registry.shared_installed());
        let pack = InstalledPack {
            id: "bn".to_string(),
            languages: vec!["bn".to_string()],
            verified: true,
            source: "catalog".to_string(),
            bytes: 40_115_488,
            installed_unix: 1,
            compressed_sha256: Some("aa".repeat(32)),
            uncompressed_sha256: Some("bb".repeat(32)),
        };
        registry.add_pack(pack.clone());
        registry.shared = Some(SharedAsset {
            id: "_shared".to_string(),
            sha256: "cc".repeat(32),
            bytes: 10,
            installed_unix: 2,
        });
        store.save_registry(&registry).unwrap();
        let loaded = store.load_registry().unwrap();
        assert_eq!(loaded, registry);
        assert_eq!(loaded.installed_ids(), vec!["bn".to_string()]);
        assert!(loaded.is_installed("bn"));
        assert_eq!(loaded.pack("bn"), Some(&pack));
        fs::create_dir_all(store.pack_dir("bn")).unwrap();
        fs::write(store.asr_path("bn"), b"model").unwrap();
        let removed = store.remove_pack("bn").unwrap().unwrap();
        assert_eq!(removed.id, "bn");
        assert!(!store.pack_dir("bn").exists());
        assert!(store.load_registry().unwrap().packs.is_empty());
    }

    #[test]
    fn hashing_matches_known_vectors() {
        assert_eq!(
            sha256_bytes_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(short_hash(&sha256_bytes_hex(b"abc")), "ba7816bf8f01");
    }

    #[test]
    fn corrupt_registry_is_an_error() {
        let (_dir, store) = temp_store("corrupt");
        fs::create_dir_all(store.root()).unwrap();
        fs::write(store.registry_path(), b"{not json").unwrap();
        assert!(matches!(
            store.load_registry(),
            Err(StoreError::Registry(_))
        ));
        fs::write(store.registry_path(), br#"{"schema":99,"packs":[]}"#).unwrap();
        assert!(matches!(
            store.load_registry(),
            Err(StoreError::Registry(_))
        ));
    }

    #[test]
    fn atomic_write_leaves_no_temp_files() {
        let (dir, store) = temp_store("atomic");
        store.save_registry(&Registry::default()).unwrap();
        assert!(store.registry_path().exists());
        assert!(!dir.join("models/installed.json.tmp").exists());
        assert!(!dir.join("models/installed.json.bak").exists());
    }

    #[test]
    fn shared_hash_matches_catalog() {
        assert_eq!(
            expected_vad_hash(),
            "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"
        );
    }
}

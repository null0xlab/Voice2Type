use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use directories::ProjectDirs;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub log_file: PathBuf,
    pub lock_file: PathBuf,
    pub ipc_name: String,
}

impl AppPaths {
    pub fn discover() -> Self {
        let project = ProjectDirs::from("dev", "voice2type", "Voice2Type");
        let (config_dir, data_dir) = match project {
            Some(dirs) => (
                dirs.config_dir().to_path_buf(),
                dirs.data_dir().to_path_buf(),
            ),
            None => {
                let home = std::env::var_os("USERPROFILE")
                    .or_else(|| std::env::var_os("HOME"))
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir);
                let root = home.join(".voice2type");
                (root.join("config"), root.join("data"))
            }
        };
        Self::from_dirs(config_dir, data_dir)
    }

    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf) -> Self {
        let config_file = config_dir.join("config.toml");
        let log_file = data_dir.join("logs").join("voice2type.log");
        let lock_file = data_dir.join("voice2type.lock");
        let ipc_name = ipc_endpoint_name(&config_dir);
        Self {
            config_dir,
            config_file,
            data_dir,
            log_file,
            lock_file,
            ipc_name,
        }
    }
}

pub fn ipc_endpoint_name(config_dir: &std::path::Path) -> String {
    let mut hasher = DefaultHasher::new();
    config_dir.as_os_str().hash(&mut hasher);
    format!("voice2type-{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_stable_for_the_same_directories() {
        let first = AppPaths::from_dirs(PathBuf::from("a/config"), PathBuf::from("a/data"));
        let second = AppPaths::from_dirs(PathBuf::from("a/config"), PathBuf::from("a/data"));
        assert_eq!(first, second);
        assert_eq!(
            first.config_file,
            PathBuf::from("a/config").join("config.toml")
        );
        assert_eq!(
            first.lock_file,
            PathBuf::from("a/data").join("voice2type.lock")
        );
        assert!(first.ipc_name.starts_with("voice2type-"));
        assert_eq!(first.ipc_name.len(), "voice2type-".len() + 16);
    }

    #[test]
    fn different_users_get_different_endpoints() {
        let first = ipc_endpoint_name(std::path::Path::new("users/alice/config"));
        let second = ipc_endpoint_name(std::path::Path::new("users/bob/config"));
        assert_ne!(first, second);
    }
}

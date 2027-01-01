use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

use voice2type_core::config::{self, Config};

enum SaveRequest {
    Save(PathBuf, Box<Config>),
    Flush(Sender<()>),
}

static SAVER: OnceLock<Option<Sender<SaveRequest>>> = OnceLock::new();

fn sender() -> Option<&'static Sender<SaveRequest>> {
    SAVER
        .get_or_init(|| {
            let (sender, receiver) = channel::<SaveRequest>();
            std::thread::Builder::new()
                .name("config-saver".to_string())
                .spawn(move || {
                    while let Ok(request) = receiver.recv() {
                        match request {
                            SaveRequest::Save(path, config) => {
                                if let Err(error) = config::save_to(&path, &config) {
                                    crate::logging::error(format!(
                                        "Could not save configuration: {error}"
                                    ));
                                }
                            }
                            SaveRequest::Flush(done) => {
                                let _ = done.send(());
                            }
                        }
                    }
                })
                .ok()
                .map(|_| sender)
        })
        .as_ref()
}

pub fn save(path: &Path, config: &Config) {
    if let Some(sender) = sender()
        && sender
            .send(SaveRequest::Save(
                path.to_path_buf(),
                Box::new(config.clone()),
            ))
            .is_ok()
    {
        return;
    }
    if let Err(error) = config::save_to(path, config) {
        crate::logging::error(format!("Could not save configuration: {error}"));
    }
}

pub fn flush() {
    if let Some(sender) = sender() {
        let (done, receiver) = channel();
        if sender.send(SaveRequest::Flush(done)).is_ok() {
            let _ = receiver.recv();
        }
    }
}

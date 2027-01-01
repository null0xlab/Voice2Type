use std::fmt;
use std::path::Path;

use tinyasr::{Event, Models, Options, Session, Transcription};

use voice2type_core::text::assemble_pairs;

pub const DEFAULT_BEAM: usize = tinyasr::DEFAULT_BEAM;
pub const SAMPLE_RATE: u32 = tinyasr::SAMPLE_RATE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AsrError {
    Load(String),
    LanguageNotAvailable {
        language: String,
        available: Vec<String>,
    },
    Session(String),
    Transcription(String),
}

impl fmt::Display for AsrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(message) => write!(f, "could not load speech model: {message}"),
            Self::LanguageNotAvailable {
                language,
                available,
            } => write!(
                f,
                "model does not support language {language}; available: {}",
                available.join(", ")
            ),
            Self::Session(message) => write!(f, "could not start recognition session: {message}"),
            Self::Transcription(message) => {
                write!(f, "could not start file transcription: {message}")
            }
        }
    }
}

impl std::error::Error for AsrError {}

pub fn default_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get().min(2))
        .unwrap_or(1)
        .max(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineConfig {
    pub threads: usize,
    pub beam: usize,
    pub low_cpu: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            threads: default_thread_count(),
            beam: DEFAULT_BEAM,
            low_cpu: false,
        }
    }
}

pub struct LoadedModel {
    models: Models,
    langs: Vec<String>,
    chunk_ms: u32,
    threads: usize,
}

impl LoadedModel {
    pub fn load(asr_path: &Path, vad_path: &Path, config: EngineConfig) -> Result<Self, AsrError> {
        let mut models = Models::load_file(asr_path, vad_path)
            .map_err(|message| AsrError::Load(message.to_string()))?;
        let threads = config.threads.max(1);
        models.set_threads(threads);
        let langs: Vec<String> = models.langs().into_iter().map(str::to_string).collect();
        let chunk_ms = models.chunk_ms();
        Ok(Self {
            models,
            langs,
            chunk_ms,
            threads,
        })
    }

    pub fn langs(&self) -> &[String] {
        &self.langs
    }

    pub fn chunk_ms(&self) -> u32 {
        self.chunk_ms
    }

    pub fn chunk_samples(&self) -> usize {
        ((self.chunk_ms.max(20) as usize) * SAMPLE_RATE as usize) / 1000
    }

    pub fn threads(&self) -> usize {
        self.threads
    }

    pub fn supports_language(&self, language: &str) -> bool {
        self.langs.iter().any(|code| code == language)
    }

    pub fn require_language(&self, language: &str) -> Result<(), AsrError> {
        if self.supports_language(language) {
            Ok(())
        } else {
            Err(AsrError::LanguageNotAvailable {
                language: language.to_string(),
                available: self.langs.clone(),
            })
        }
    }

    pub fn start_session(
        &self,
        language: &str,
        config: EngineConfig,
    ) -> Result<AsrSession<'_>, AsrError> {
        AsrSession::new(self, language, config)
    }

    pub fn transcribe(
        &self,
        language: &str,
        samples: &[f32],
        beam: usize,
    ) -> Result<FileTranscript, AsrError> {
        let mut transcription = Transcription::new(&self.models, language, beam.max(1))
            .map_err(AsrError::Transcription)?;
        transcription.push(samples);
        transcription.finish();
        let canonical_language = transcription.lang().to_string();
        let mut words = Vec::new();
        for piece in transcription {
            words.extend(piece.into_iter().map(AsrWord::from));
        }
        let text = assemble_words(&words);
        Ok(FileTranscript {
            text,
            words,
            language: canonical_language,
            audio_seconds: samples.len() as f32 / SAMPLE_RATE as f32,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AsrWord {
    pub text: String,
    pub start: f32,
    pub end: f32,
    pub join: bool,
}

impl From<tinyasr::Word> for AsrWord {
    fn from(word: tinyasr::Word) -> Self {
        Self {
            text: word.text,
            start: word.start,
            end: word.end,
            join: word.join,
        }
    }
}

pub fn assemble_words(words: &[AsrWord]) -> String {
    assemble_pairs(words.iter().map(|word| (word.text.as_str(), word.join)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileTranscript {
    pub text: String,
    pub words: Vec<AsrWord>,
    pub language: String,
    pub audio_seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eou {
    pub at: f32,
    pub p: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionUpdate {
    pub preview: String,
    pub eou: Option<Eou>,
    pub changed: bool,
    pub committed_words: usize,
}

pub struct AsrSession<'m> {
    session: Session<'m>,
    committed: Vec<AsrWord>,
    open: Vec<AsrWord>,
    tail: Vec<AsrWord>,
    language: String,
    chunk_ms: u32,
}

impl<'m> AsrSession<'m> {
    pub fn new(
        model: &'m LoadedModel,
        language: &str,
        config: EngineConfig,
    ) -> Result<Self, AsrError> {
        let options = Options {
            clock: None,
            decode_rtf: 0.1,
            beam: config.beam.max(1),
            low_cpu: config.low_cpu,
        };
        let session = Session::new(&model.models, language, options).map_err(AsrError::Session)?;
        let canonical = session.lang().to_string();
        Ok(Self {
            session,
            committed: Vec::new(),
            open: Vec::new(),
            tail: Vec::new(),
            language: canonical,
            chunk_ms: model.chunk_ms,
        })
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn chunk_ms(&self) -> u32 {
        self.chunk_ms
    }

    pub fn committed_words(&self) -> &[AsrWord] {
        &self.committed
    }

    pub fn preview_text(&self) -> String {
        let mut words =
            Vec::with_capacity(self.committed.len() + self.open.len() + self.tail.len());
        words.extend(self.committed.iter().cloned());
        words.extend(self.open.iter().cloned());
        words.extend(self.tail.iter().cloned());
        assemble_words(&words)
    }

    fn apply_events(&mut self, events: Vec<Event>) -> (Option<Eou>, bool) {
        let mut eou = None;
        let mut changed = false;
        for event in events {
            changed = true;
            match event {
                Event::Commit(words) => {
                    self.committed.extend(words.into_iter().map(AsrWord::from));
                    self.open.clear();
                    self.tail.clear();
                }
                Event::Replace(words) => {
                    self.committed = words.into_iter().map(AsrWord::from).collect();
                }
                Event::Partial { open, tail } => {
                    self.open = open.into_iter().map(AsrWord::from).collect();
                    self.tail = tail.into_iter().map(AsrWord::from).collect();
                }
                Event::Eou { at, p } => {
                    eou = Some(Eou { at, p });
                }
            }
        }
        (eou, changed)
    }

    pub fn push(&mut self, pcm: &[f32]) -> SessionUpdate {
        let events = self.session.push(pcm);
        let (eou, changed) = self.apply_events(events);
        SessionUpdate {
            preview: self.preview_text(),
            eou,
            changed,
            committed_words: self.committed.len(),
        }
    }

    pub fn finish(&mut self) -> FileTranscript {
        let events = self.session.finish();
        let _ = self.apply_events(events);
        self.open.clear();
        self.tail.clear();
        let words = std::mem::take(&mut self.committed);
        let text = assemble_words(&words);
        FileTranscript {
            text,
            words,
            language: self.language.clone(),
            audio_seconds: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_assembly_preserves_join_flags() {
        let words = vec![
            AsrWord {
                text: "Hello".to_string(),
                start: 0.0,
                end: 0.4,
                join: false,
            },
            AsrWord {
                text: ",".to_string(),
                start: 0.4,
                end: 0.45,
                join: true,
            },
            AsrWord {
                text: "world".to_string(),
                start: 0.5,
                end: 0.9,
                join: false,
            },
            AsrWord {
                text: "।".to_string(),
                start: 0.9,
                end: 1.0,
                join: true,
            },
        ];
        assert_eq!(assemble_words(&words), "Hello, world।");
    }

    #[test]
    fn default_threads_are_bounded() {
        let threads = default_thread_count();
        assert!((1..=2).contains(&threads));
        assert_eq!(default_thread_count(), default_thread_count());
    }

    #[test]
    fn default_config_uses_plan_beam_and_threads() {
        let config = EngineConfig::default();
        assert_eq!(config.beam, 4);
        assert!(!config.low_cpu);
        assert!((1..=2).contains(&config.threads));
    }

    #[test]
    fn missing_model_reports_load_error() {
        let config = EngineConfig::default();
        let result = LoadedModel::load(
            Path::new("definitely-missing-model.tzf"),
            Path::new("definitely-missing-vad.onnx"),
            config,
        );
        assert!(matches!(result, Err(AsrError::Load(_))));
    }
}

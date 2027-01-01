use std::collections::VecDeque;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use voice2type_asr::engine::{AsrSession, EngineConfig, LoadedModel};
use voice2type_asr::store::sha256_file_hex;
use voice2type_asr::{SAMPLE_RATE, load_wav_16k_mono};
use voice2type_core::gate::{EnergyGate, GateSignal, rms_dbfs};

const PRE_ROLL_MS: u32 = 300;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct TranscribeRun {
    label: String,
    language: String,
    wav: String,
    model_sha256: String,
    vad_sha256: String,
    model_bytes: u64,
    vad_bytes: u64,
    audio_seconds: f32,
    output: String,
    expected: Option<String>,
    exact_match: Option<bool>,
    normalized_match: Option<bool>,
    load_ms: f64,
    transcribe_ms: f64,
    real_time_factor: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PhraseRun {
    index: usize,
    text: String,
    expected: Option<String>,
    exact_match: Option<bool>,
    normalized_match: Option<bool>,
    similarity_to_reference: Option<f64>,
    similarity_to_other_reference: Option<f64>,
    session_create_ms: f64,
    finalize_ms: f64,
    pre_roll_frames: usize,
    audio_ms: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct SessionPairRun {
    label: String,
    language: String,
    model_sha256: String,
    vad_sha256: String,
    gap_ms: u32,
    pre_roll_ms: u32,
    boundary_ms: u32,
    phrases: Vec<PhraseRun>,
    no_cross_phrase_bleed: bool,
    total_ms: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Report {
    schema: u32,
    platform: String,
    transcribe_runs: Vec<TranscribeRun>,
    session_pair_runs: Vec<SessionPairRun>,
}

impl Report {
    fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_else(|| Report {
                schema: 1,
                platform: format!("{}-{}", env::consts::OS, env::consts::ARCH),
                ..Default::default()
            })
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(path, json).map_err(|error| error.to_string())
    }
}

struct Args {
    values: Vec<(String, String)>,
}

impl Args {
    fn parse() -> Self {
        let mut values = Vec::new();
        let mut iter = env::args().skip(2);
        while let Some(arg) = iter.next() {
            let Some(name) = arg.strip_prefix("--") else {
                continue;
            };
            if let Some((key, value)) = name.split_once('=') {
                values.push((key.to_string(), value.to_string()));
            } else if matches!(name, "help" | "json" | "skip-load-check") {
                continue;
            } else if let Some(value) = iter.next() {
                values.push((name.to_string(), value));
            }
        }
        Self { values }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    fn require(&self, key: &str) -> Result<&str, String> {
        self.get(key)
            .ok_or_else(|| format!("missing required option --{key}"))
    }
}

fn normalize_for_diagnostic(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            last_space = false;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

fn similarity(reference: &str, hypothesis: &str) -> f64 {
    fn normalized(text: &str) -> Vec<char> {
        text.chars()
            .filter(|ch| ch.is_alphanumeric())
            .flat_map(|ch| ch.to_lowercase())
            .collect()
    }
    fn bigrams(chars: &[char]) -> Vec<(char, char)> {
        if chars.len() < 2 {
            return Vec::new();
        }
        chars.windows(2).map(|pair| (pair[0], pair[1])).collect()
    }
    let reference = bigrams(&normalized(reference));
    let hypothesis = bigrams(&normalized(hypothesis));
    if reference.is_empty() && hypothesis.is_empty() {
        return 1.0;
    }
    if reference.is_empty() || hypothesis.is_empty() {
        return 0.0;
    }
    let mut remaining = hypothesis.clone();
    let mut shared = 0usize;
    for pair in &reference {
        if let Some(position) = remaining.iter().position(|candidate| candidate == pair) {
            remaining.swap_remove(position);
            shared += 1;
        }
    }
    2.0 * shared as f64 / (reference.len() + hypothesis.len()) as f64
}

fn emit_json<T: Serialize>(value: &T) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    println!("{json}");
    Ok(())
}

fn command_transcribe(args: &Args) -> Result<(), String> {
    let asr_path = PathBuf::from(args.require("asr")?);
    let vad_path = PathBuf::from(args.require("vad")?);
    let wav_path = PathBuf::from(args.require("wav")?);
    let language = args.require("lang")?.to_string();
    let beam = args
        .get("beam")
        .map(|value| {
            value
                .parse::<usize>()
                .map_err(|_| "invalid --beam".to_string())
        })
        .transpose()?
        .unwrap_or(4);
    let threads = args
        .get("threads")
        .map(|value| {
            value
                .parse::<usize>()
                .map_err(|_| "invalid --threads".to_string())
        })
        .transpose()?
        .unwrap_or_else(voice2type_asr::default_thread_count);
    let label = args.get("label").unwrap_or("transcribe").to_string();
    let clip = load_wav_16k_mono(&wav_path).map_err(|error| error.to_string())?;
    let config = EngineConfig {
        threads,
        beam,
        low_cpu: false,
    };
    let load_start = Instant::now();
    let model =
        LoadedModel::load(&asr_path, &vad_path, config).map_err(|error| error.to_string())?;
    let load_ms = load_start.elapsed().as_secs_f64() * 1000.0;
    let transcribe_start = Instant::now();
    let transcript = model
        .transcribe(&language, &clip.samples, beam)
        .map_err(|error| error.to_string())?;
    let transcribe_ms = transcribe_start.elapsed().as_secs_f64() * 1000.0;
    let expected = args.get("expected").map(str::to_string);
    let exact_match = expected.as_ref().map(|text| *text == transcript.text);
    let normalized_match = expected
        .as_ref()
        .map(|text| normalize_for_diagnostic(text) == normalize_for_diagnostic(&transcript.text));
    let run = TranscribeRun {
        label,
        language,
        wav: wav_path.display().to_string(),
        model_sha256: sha256_file_hex(&asr_path).map_err(|error| error.to_string())?,
        vad_sha256: sha256_file_hex(&vad_path).map_err(|error| error.to_string())?,
        model_bytes: fs::metadata(&asr_path)
            .map_err(|error| error.to_string())?
            .len(),
        vad_bytes: fs::metadata(&vad_path)
            .map_err(|error| error.to_string())?
            .len(),
        audio_seconds: clip.duration_seconds(),
        output: transcript.text.clone(),
        expected,
        exact_match,
        normalized_match,
        load_ms,
        transcribe_ms,
        real_time_factor: transcribe_ms / 1000.0 / clip.duration_seconds().max(0.001) as f64,
    };
    if let Some(report_path) = args.get("report") {
        let path = PathBuf::from(report_path);
        let mut report = Report::load(&path);
        if report.schema == 0 {
            report.schema = 1;
            report.platform = format!("{}-{}", env::consts::OS, env::consts::ARCH);
        }
        report.transcribe_runs.push(run.clone());
        report.save(&path)?;
    }
    emit_json(&run)
}

struct CapturedPhrase {
    samples: Vec<f32>,
    pre_roll_frames: usize,
}

fn slice_phrases(samples: &[f32], gap_ms: u32, boundary_ms: u32) -> Vec<CapturedPhrase> {
    let frame_len = (SAMPLE_RATE as usize * 20) / 1000;
    let pre_roll_frames = (PRE_ROLL_MS / 20) as usize;
    let mut gate = EnergyGate::new(boundary_ms);
    let mut ring: VecDeque<Vec<f32>> = VecDeque::with_capacity(pre_roll_frames);
    let mut phrases = Vec::new();
    let mut active: Option<(Vec<f32>, usize)> = None;
    let total_frames = samples.len().div_ceil(frame_len);
    let silence_frame = vec![0.0f32; frame_len];
    let gap_frames = (gap_ms / 20) as usize;
    for frame_index in 0..total_frames + gap_frames {
        let frame: Vec<f32> = if frame_index < total_frames {
            let start = frame_index * frame_len;
            let end = (start + frame_len).min(samples.len());
            let mut frame = samples[start..end].to_vec();
            frame.resize(frame_len, 0.0);
            frame
        } else {
            silence_frame.clone()
        };
        let db = rms_dbfs(&frame);
        let signal = gate.push_frame(db);
        match signal {
            GateSignal::Onset => {
                ring.push_back(frame.clone());
                while ring.len() > pre_roll_frames + 1 {
                    ring.pop_front();
                }
                let mut audio = Vec::with_capacity((ring.len()) * frame_len);
                let frames_in_ring = ring.len();
                for buffered in &ring {
                    audio.extend_from_slice(buffered);
                }
                active = Some((audio, frames_in_ring));
                ring.clear();
            }
            GateSignal::None if active.is_some() => {
                if let Some((audio, _)) = active.as_mut() {
                    audio.extend_from_slice(&frame);
                }
            }
            GateSignal::None => {
                ring.push_back(frame);
                while ring.len() > pre_roll_frames {
                    ring.pop_front();
                }
            }
            GateSignal::Boundary => {
                if let Some((mut audio, ring_frames)) = active.take() {
                    audio.extend_from_slice(&frame);
                    phrases.push(CapturedPhrase {
                        samples: audio,
                        pre_roll_frames: ring_frames,
                    });
                }
                ring.clear();
                gate.end_phrase();
            }
        }
    }
    if let Some((audio, ring_frames)) = active.take() {
        phrases.push(CapturedPhrase {
            samples: audio,
            pre_roll_frames: ring_frames,
        });
    }
    phrases
}

fn command_sessions(args: &Args) -> Result<(), String> {
    let asr_path = PathBuf::from(args.require("asr")?);
    let vad_path = PathBuf::from(args.require("vad")?);
    let language = args.require("lang")?.to_string();
    let wav_a = PathBuf::from(args.require("wav")?);
    let wav_b = PathBuf::from(args.require("wav2")?);
    let gap_ms = args
        .get("gap-ms")
        .map(|value| {
            value
                .parse::<u32>()
                .map_err(|_| "invalid --gap-ms".to_string())
        })
        .transpose()?
        .unwrap_or(2000);
    let boundary_ms = args
        .get("boundary-ms")
        .map(|value| {
            value
                .parse::<u32>()
                .map_err(|_| "invalid --boundary-ms".to_string())
        })
        .transpose()?
        .unwrap_or(900);
    let beam = args
        .get("beam")
        .map(|value| {
            value
                .parse::<usize>()
                .map_err(|_| "invalid --beam".to_string())
        })
        .transpose()?
        .unwrap_or(4);
    let threads = args
        .get("threads")
        .map(|value| {
            value
                .parse::<usize>()
                .map_err(|_| "invalid --threads".to_string())
        })
        .transpose()?
        .unwrap_or_else(voice2type_asr::default_thread_count);
    let label = args.get("label").unwrap_or("sessions").to_string();
    let clip_a = load_wav_16k_mono(&wav_a).map_err(|error| error.to_string())?;
    let clip_b = load_wav_16k_mono(&wav_b).map_err(|error| error.to_string())?;
    let expected: Vec<Option<String>> = (0..2)
        .map(|index| {
            args.get(&format!("expected{}", index + 1))
                .map(str::to_string)
        })
        .collect();
    let other_expected: Vec<Option<String>> =
        (0..2).map(|index| expected[1 - index].clone()).collect();
    let config = EngineConfig {
        threads,
        beam,
        low_cpu: false,
    };
    let model =
        LoadedModel::load(&asr_path, &vad_path, config).map_err(|error| error.to_string())?;
    let mut combined = clip_a.samples.clone();
    combined.resize(
        combined.len() + (SAMPLE_RATE as usize * gap_ms as usize) / 1000,
        0.0,
    );
    combined.extend_from_slice(&clip_b.samples);
    let total_start = Instant::now();
    let phrases = slice_phrases(&combined, gap_ms, boundary_ms);
    let mut runs = Vec::new();
    for (index, phrase) in phrases.into_iter().enumerate() {
        let create_start = Instant::now();
        let mut session =
            AsrSession::new(&model, &language, config).map_err(|error| error.to_string())?;
        let session_create_ms = create_start.elapsed().as_secs_f64() * 1000.0;
        let chunk = session.chunk_ms().max(20) as usize * SAMPLE_RATE as usize / 1000;
        let mut offset = 0usize;
        while offset < phrase.samples.len() {
            let end = (offset + chunk.max(1)).min(phrase.samples.len());
            let _update = session.push(&phrase.samples[offset..end]);
            offset = end;
        }
        let finalize_start = Instant::now();
        let transcript = session.finish();
        let finalize_ms = finalize_start.elapsed().as_secs_f64() * 1000.0;
        let expected_text = expected.get(index).cloned().flatten();
        let exact_match = expected_text.as_ref().map(|text| *text == transcript.text);
        let normalized_match = expected_text.as_ref().map(|text| {
            normalize_for_diagnostic(text) == normalize_for_diagnostic(&transcript.text)
        });
        let similarity_to_reference = expected_text
            .as_ref()
            .map(|text| similarity(text, &transcript.text));
        let similarity_to_other_reference = other_expected[index]
            .as_ref()
            .map(|text| similarity(text, &transcript.text));
        runs.push(PhraseRun {
            index,
            text: transcript.text,
            expected: expected_text,
            exact_match,
            normalized_match,
            similarity_to_reference,
            similarity_to_other_reference,
            session_create_ms,
            finalize_ms,
            pre_roll_frames: phrase.pre_roll_frames,
            audio_ms: phrase.samples.len() as f64 / SAMPLE_RATE as f64 * 1000.0,
        });
    }
    let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;
    let distinct_non_empty = runs.len() == 2
        && runs.iter().all(|run| !run.text.trim().is_empty())
        && runs[0].text != runs[1].text;
    let closer_to_own_reference = runs.iter().all(|run| {
        match (
            run.similarity_to_reference,
            run.similarity_to_other_reference,
        ) {
            (Some(own), Some(other)) => own > other,
            _ => true,
        }
    });
    let no_cross_phrase_bleed = distinct_non_empty && closer_to_own_reference;
    let run = SessionPairRun {
        label,
        language,
        model_sha256: sha256_file_hex(&asr_path).map_err(|error| error.to_string())?,
        vad_sha256: sha256_file_hex(&vad_path).map_err(|error| error.to_string())?,
        gap_ms,
        pre_roll_ms: PRE_ROLL_MS,
        boundary_ms,
        phrases: runs,
        no_cross_phrase_bleed,
        total_ms,
    };
    if let Some(report_path) = args.get("report") {
        let path = PathBuf::from(report_path);
        let mut report = Report::load(&path);
        report.session_pair_runs.push(run.clone());
        report.save(&path)?;
    }
    emit_json(&run)
}

fn main() -> ExitCode {
    let mut raw = env::args();
    let _program = raw.next();
    let command = raw.next().unwrap_or_else(|| "help".to_string());
    if command == "help" || command == "--help" || command == "-h" {
        println!(
            "voice2type-poc transcribe --asr PATH --vad PATH --wav PATH --lang CODE [--expected TEXT] [--report PATH]"
        );
        println!(
            "voice2type-poc sessions --asr PATH --vad PATH --wav PATH --wav2 PATH --lang CODE [--gap-ms N] [--expected1 TEXT] [--expected2 TEXT]"
        );
        return ExitCode::SUCCESS;
    }
    let args = Args::parse();
    let result = match command.as_str() {
        "transcribe" => command_transcribe(&args),
        "sessions" => command_sessions(&args),
        other => Err(format!("unknown probe command {other}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

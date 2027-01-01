use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded, select};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use voice2type_asr::SAMPLE_RATE;
use voice2type_core::gate::{EnergyGate, FRAME_SAMPLES, GateSignal, rms_dbfs};

const RAW_QUEUE_BLOCKS: usize = 64;
const METER_INTERVAL_MS: u64 = 50;
const DEFAULT_BOUNDARY_MS: u32 = 900;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioMode {
    Capture,
    Meter,
}

#[derive(Debug)]
pub enum AudioCommand {
    Open {
        device_id: String,
        mode: AudioMode,
        boundary_ms: u32,
    },
    Close,
    ResetGate,
    Shutdown,
}

#[derive(Clone, Debug)]
pub struct AudioFrame {
    pub pcm: [f32; FRAME_SAMPLES],
    pub rms_db: f32,
    pub signal: GateSignal,
    pub trailing_ms: u32,
}

#[derive(Clone, Debug)]
pub enum AudioEvent {
    Opened {
        device_label: String,
        fallback: bool,
    },
    OpenFailed {
        message: String,
    },
    StreamError(String),
    Frame(Box<AudioFrame>),
    Meter(f32),
    Closed,
}

pub struct AudioHandle {
    pub tx: Sender<AudioCommand>,
    pub rx: Receiver<AudioEvent>,
    join: Option<JoinHandle<()>>,
}

impl AudioHandle {
    pub fn send(&self, command: AudioCommand) {
        let _ = self.tx.send(command);
    }
}

impl Drop for AudioHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(AudioCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn spawn_audio_service() -> Result<AudioHandle, String> {
    let (cmd_tx, cmd_rx) = bounded::<AudioCommand>(32);
    let (ev_tx, ev_rx) = bounded::<AudioEvent>(256);
    let join = thread::Builder::new()
        .name("voice2type-audio".to_string())
        .spawn(move || audio_thread(cmd_rx, ev_tx))
        .map_err(|error| format!("could not start the audio thread: {error}"))?;
    Ok(AudioHandle {
        tx: cmd_tx,
        rx: ev_rx,
        join: Some(join),
    })
}

pub fn input_device_options() -> Vec<(String, String)> {
    let host = cpal::default_host();
    let mut options = Vec::new();
    let Ok(devices) = host.input_devices() else {
        return options;
    };
    for device in devices {
        let Ok(id) = device.id() else {
            continue;
        };
        options.push((id.to_string(), device.to_string()));
    }
    options
}

struct ResamplerState {
    fft: Fft<f32>,
}

struct Converter {
    resampler: Option<ResamplerState>,
    input_pending: Vec<f32>,
    output_pending: Vec<f32>,
}

impl Converter {
    fn new(sample_rate: u32) -> Self {
        let resampler = if sample_rate == SAMPLE_RATE || sample_rate == 0 {
            None
        } else {
            make_resampler(sample_rate).map(|fft| ResamplerState { fft })
        };
        Self {
            resampler,
            input_pending: Vec::new(),
            output_pending: Vec::new(),
        }
    }

    fn push(&mut self, samples: &[f32]) {
        let Some(resampler) = self.resampler.as_mut() else {
            self.output_pending.extend_from_slice(samples);
            return;
        };
        self.input_pending.extend_from_slice(samples);
        loop {
            let needed = resampler.fft.input_frames_next();
            if self.input_pending.len() < needed {
                break;
            }
            let block: Vec<f32> = self.input_pending.drain(..needed).collect();
            let out_frames = resampler.fft.output_frames_next();
            let mut output = vec![0.0f32; out_frames];
            let Ok(input_adapter) = InterleavedSlice::new(&block, 1, needed) else {
                break;
            };
            let Ok(mut output_adapter) = InterleavedSlice::new_mut(&mut output, 1, out_frames)
            else {
                break;
            };
            match resampler
                .fft
                .process_into_buffer(&input_adapter, &mut output_adapter, None)
            {
                Ok((_, produced)) => {
                    self.output_pending.extend_from_slice(&output[..produced]);
                }
                Err(_) => break,
            }
        }
    }

    fn take_frame(&mut self) -> Option<[f32; FRAME_SAMPLES]> {
        if self.output_pending.len() < FRAME_SAMPLES {
            return None;
        }
        let mut frame = [0.0f32; FRAME_SAMPLES];
        frame.copy_from_slice(&self.output_pending[..FRAME_SAMPLES]);
        self.output_pending.drain(..FRAME_SAMPLES);
        Some(frame)
    }
}

fn make_resampler(sample_rate: u32) -> Option<Fft<f32>> {
    let rate = sample_rate as usize;
    let candidates = [(rate / 50).clamp(64, 1024), 1024usize, 512, 256, 128];
    for chunk in candidates {
        if let Ok(fft) = Fft::<f32>::new(rate, SAMPLE_RATE as usize, chunk, 1, FixedSync::Input) {
            return Some(fft);
        }
    }
    None
}

struct AudioThread {
    cmd_rx: Receiver<AudioCommand>,
    ev_tx: Sender<AudioEvent>,
    stream: Option<Stream>,
    raw_rx: Option<Receiver<Vec<f32>>>,
    converter: Option<Converter>,
    gate: EnergyGate,
    mode: AudioMode,
    meter_smooth: f32,
    last_meter: Instant,
}

fn audio_thread(cmd_rx: Receiver<AudioCommand>, ev_tx: Sender<AudioEvent>) {
    let mut thread = AudioThread {
        cmd_rx,
        ev_tx,
        stream: None,
        raw_rx: None,
        converter: None,
        gate: EnergyGate::new(DEFAULT_BOUNDARY_MS),
        mode: AudioMode::Capture,
        meter_smooth: -60.0,
        last_meter: Instant::now(),
    };
    loop {
        if let Some(raw_rx) = thread.raw_rx.clone() {
            select! {
                recv(thread.cmd_rx) -> message => {
                    match message {
                        Ok(command) => {
                            if thread.handle_command(command) {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                recv(raw_rx) -> message => {
                    match message {
                        Ok(samples) => thread.handle_raw(samples),
                        Err(_) => thread.raw_rx = None,
                    }
                }
                default(Duration::from_millis(50)) => {}
            }
        } else {
            match thread.cmd_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(command) => {
                    if thread.handle_command(command) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }
    thread.stream = None;
    thread.raw_rx = None;
}

impl AudioThread {
    fn handle_command(&mut self, command: AudioCommand) -> bool {
        match command {
            AudioCommand::Shutdown => return true,
            AudioCommand::Close => self.close(),
            AudioCommand::ResetGate => self.gate.end_phrase(),
            AudioCommand::Open {
                device_id,
                mode,
                boundary_ms,
            } => {
                self.close();
                self.mode = mode;
                self.gate = EnergyGate::new(boundary_ms);
                self.meter_smooth = -60.0;
                self.last_meter = Instant::now();
                match open_stream(&device_id, self.ev_tx.clone()) {
                    Ok(opened) => {
                        match make_resampler_state(opened.sample_rate) {
                            Some(converter) => self.converter = Some(converter),
                            None => {
                                self.ev_tx
                                    .send(AudioEvent::OpenFailed {
                                        message: format!(
                                            "could not resample {} Hz audio to 16 kHz",
                                            opened.sample_rate
                                        ),
                                    })
                                    .ok();
                                return false;
                            }
                        }
                        self.stream = Some(opened.stream);
                        self.raw_rx = Some(opened.raw_rx);
                        self.ev_tx
                            .send(AudioEvent::Opened {
                                device_label: opened.label,
                                fallback: opened.fallback,
                            })
                            .ok();
                    }
                    Err(message) => {
                        self.ev_tx.send(AudioEvent::OpenFailed { message }).ok();
                    }
                }
            }
        }
        false
    }

    fn close(&mut self) {
        let was_open = self.stream.take().is_some();
        self.raw_rx = None;
        self.converter = None;
        if was_open {
            self.ev_tx.send(AudioEvent::Closed).ok();
        }
    }

    fn handle_raw(&mut self, samples: Vec<f32>) {
        let mut frames = Vec::new();
        if let Some(converter) = self.converter.as_mut() {
            converter.push(&samples);
            while let Some(frame) = converter.take_frame() {
                frames.push(frame);
            }
        }
        for frame in frames {
            self.handle_frame(frame);
        }
    }

    fn handle_frame(&mut self, pcm: [f32; FRAME_SAMPLES]) {
        let rms_db = rms_dbfs(&pcm);
        let event = match self.mode {
            AudioMode::Capture => {
                let signal = self.gate.push_frame(rms_db);
                let trailing_ms = self.gate.trailing_silence_ms();
                Some(AudioEvent::Frame(Box::new(AudioFrame {
                    pcm,
                    rms_db,
                    signal,
                    trailing_ms,
                })))
            }
            AudioMode::Meter => None,
        };
        if let Some(event) = event {
            self.ev_tx.send(event).ok();
        }
        let clamped = if rms_db.is_finite() {
            rms_db.clamp(-60.0, 0.0)
        } else {
            -60.0
        };
        self.meter_smooth += (clamped - self.meter_smooth) * 0.25;
        if self.last_meter.elapsed() >= Duration::from_millis(METER_INTERVAL_MS) {
            self.last_meter = Instant::now();
            self.ev_tx.send(AudioEvent::Meter(self.meter_smooth)).ok();
        }
    }
}

fn make_resampler_state(sample_rate: u32) -> Option<Converter> {
    let converter = Converter::new(sample_rate);
    if sample_rate == SAMPLE_RATE || converter.resampler.is_some() {
        Some(converter)
    } else {
        None
    }
}

struct OpenedStream {
    stream: Stream,
    raw_rx: Receiver<Vec<f32>>,
    label: String,
    fallback: bool,
    sample_rate: u32,
}

fn open_stream(device_id: &str, ev_tx: Sender<AudioEvent>) -> Result<OpenedStream, String> {
    let host = cpal::default_host();
    let requested = device_id.trim();
    let mut fallback = false;
    let device = if requested.is_empty() || requested == "default" {
        host.default_input_device()
            .ok_or_else(|| "no microphone is available".to_string())?
    } else {
        let parsed: Option<cpal::DeviceId> = requested.parse().ok();
        let found = parsed
            .as_ref()
            .and_then(|id| host.device_by_id(id))
            .filter(|device| device.supports_input());
        match found {
            Some(device) => device,
            None => {
                fallback = true;
                host.default_input_device()
                    .ok_or_else(|| "no microphone is available".to_string())?
            }
        }
    };
    let label = device.to_string();
    let supported = device
        .default_input_config()
        .map_err(|error| format!("could not read the microphone format: {error}"))?;
    let channels = supported.channels();
    let sample_rate = supported.sample_rate();
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let (raw_tx, raw_rx) = bounded::<Vec<f32>>(RAW_QUEUE_BLOCKS);
    let stream = match format {
        SampleFormat::F32 => build_stream::<f32>(&device, &config, channels, raw_tx, ev_tx),
        SampleFormat::I16 => build_stream::<i16>(&device, &config, channels, raw_tx, ev_tx),
        SampleFormat::U16 => build_stream::<u16>(&device, &config, channels, raw_tx, ev_tx),
        SampleFormat::I32 => build_stream::<i32>(&device, &config, channels, raw_tx, ev_tx),
        other => Err(format!("unsupported microphone sample format {other}")),
    }?;
    stream
        .play()
        .map_err(|error| format!("could not start the microphone stream: {error}"))?;
    Ok(OpenedStream {
        stream,
        raw_rx,
        label,
        fallback,
        sample_rate,
    })
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    channels: u16,
    raw_tx: Sender<Vec<f32>>,
    ev_tx: Sender<AudioEvent>,
) -> Result<Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let error_tx = ev_tx;
    device
        .build_input_stream::<T, _, _>(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                let channel_count = channels.max(1) as usize;
                let frames = data.len() / channel_count;
                if frames == 0 {
                    return;
                }
                let mut mono = Vec::with_capacity(frames);
                for frame in data.chunks_exact(channel_count) {
                    let mut sum = 0.0f32;
                    for sample in frame {
                        sum += f32::from_sample(*sample);
                    }
                    mono.push(sum / channel_count as f32);
                }
                let _ = raw_tx.try_send(mono);
            },
            move |error| {
                if is_recoverable_stream_error(error.kind()) {
                    return;
                }
                let _ = error_tx.send(AudioEvent::StreamError(error.to_string()));
            },
            None,
        )
        .map_err(|error| format!("could not open the microphone: {error}"))
}

fn is_recoverable_stream_error(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_converter_emits_exact_16k_frames() {
        let mut converter = Converter::new(16_000);
        assert!(converter.resampler.is_none());
        converter.push(&vec![0.1f32; 320]);
        assert_eq!(converter.take_frame(), Some([0.1f32; 320]));
        assert!(converter.take_frame().is_none());
        converter.push(&vec![0.2f32; 100]);
        assert!(converter.take_frame().is_none());
        converter.push(&vec![0.2f32; 220]);
        assert_eq!(converter.take_frame(), Some([0.2f32; 320]));
    }

    #[test]
    fn rubato_converter_resamples_48k_to_16k_one_second() {
        let mut converter = Converter::new(48_000);
        assert!(converter.resampler.is_some());
        let mut produced = 0usize;
        let mut phase = 0usize;
        for _ in 0..100 {
            let block: Vec<f32> = (0..480)
                .map(|index| {
                    let t = (phase + index) as f32 / 48_000.0;
                    (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5
                })
                .collect();
            phase += 480;
            converter.push(&block);
            while let Some(frame) = converter.take_frame() {
                assert_eq!(frame.len(), 320);
                produced += frame.len();
            }
        }
        let buffered = converter.output_pending.len();
        let total = produced + buffered;
        assert!(
            (15_800..=16_000).contains(&total),
            "expected about 16000 samples within resampler delay, produced {produced} buffered {buffered}"
        );
    }

    #[test]
    fn recoverable_stream_errors_do_not_disconnect() {
        assert!(is_recoverable_stream_error(ErrorKind::Xrun));
        assert!(is_recoverable_stream_error(ErrorKind::RealtimeDenied));
        assert!(is_recoverable_stream_error(ErrorKind::DeviceChanged));
        assert!(!is_recoverable_stream_error(ErrorKind::DeviceNotAvailable));
        assert!(!is_recoverable_stream_error(ErrorKind::StreamInvalidated));
    }

    #[test]
    fn gate_signal_is_carried_on_frames() {
        let (tx, rx) = bounded::<AudioEvent>(8);
        let mut thread = AudioThread {
            cmd_rx: bounded(1).1,
            ev_tx: tx,
            stream: None,
            raw_rx: None,
            converter: None,
            gate: EnergyGate::new(600),
            mode: AudioMode::Capture,
            meter_smooth: -60.0,
            last_meter: Instant::now(),
        };
        for _ in 0..3 {
            thread.handle_frame([0.05f32; FRAME_SAMPLES]);
        }
        let mut saw_onset = false;
        while let Ok(event) = rx.try_recv() {
            if let AudioEvent::Frame(frame) = event
                && frame.signal == GateSignal::Onset
            {
                saw_onset = true;
            }
        }
        assert!(saw_onset);
    }
}

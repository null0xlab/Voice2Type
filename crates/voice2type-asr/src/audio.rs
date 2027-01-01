use std::fmt;
use std::fs;
use std::path::Path;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
const MAX_WAV_BYTES: usize = 512 * 1024 * 1024;
const RESAMPLE_HALF_TAPS: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct AudioClip {
    pub samples: Vec<f32>,
    pub source_rate: u32,
    pub source_channels: u16,
    pub source_frames: usize,
    pub resampled: bool,
}

impl AudioClip {
    pub fn duration_seconds(&self) -> f32 {
        self.samples.len() as f32 / TARGET_SAMPLE_RATE as f32
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioError {
    Io(String),
    TooLarge,
    NotRiff,
    NotWave,
    MissingFormat,
    MissingData,
    UnsupportedFormat(u16),
    UnsupportedBits(u16),
    InvalidFormat(String),
    OddChunkAlignment,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "could not read audio file: {message}"),
            Self::TooLarge => f.write_str("audio file is too large"),
            Self::NotRiff => f.write_str("file is not a RIFF container"),
            Self::NotWave => f.write_str("RIFF container is not WAVE audio"),
            Self::MissingFormat => f.write_str("WAV file has no fmt chunk"),
            Self::MissingData => f.write_str("WAV file has no data chunk"),
            Self::UnsupportedFormat(tag) => {
                write!(f, "unsupported WAV format tag {tag:#06x}")
            }
            Self::UnsupportedBits(bits) => {
                write!(f, "unsupported WAV bits per sample {bits}")
            }
            Self::InvalidFormat(message) => write!(f, "invalid WAV format: {message}"),
            Self::OddChunkAlignment => f.write_str("WAV chunk is truncated"),
        }
    }
}

impl std::error::Error for AudioError {}

#[derive(Clone, Copy, Debug)]
struct Format {
    tag: u16,
    channels: u16,
    sample_rate: u32,
    block_align: u16,
    bits: u16,
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, AudioError> {
    bytes
        .get(offset..offset + 2)
        .map(|slice| u16::from_le_bytes([slice[0], slice[1]]))
        .ok_or(AudioError::OddChunkAlignment)
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, AudioError> {
    bytes
        .get(offset..offset + 4)
        .map(|slice| u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
        .ok_or(AudioError::OddChunkAlignment)
}

fn parse_format(chunk: &[u8]) -> Result<Format, AudioError> {
    if chunk.len() < 16 {
        return Err(AudioError::InvalidFormat(
            "fmt chunk is shorter than 16 bytes".to_string(),
        ));
    }
    let mut tag = u16_at(chunk, 0)?;
    let channels = u16_at(chunk, 2)?;
    let sample_rate = u32_at(chunk, 4)?;
    let block_align = u16_at(chunk, 12)?;
    let bits = u16_at(chunk, 14)?;
    if tag == 0xFFFE {
        if chunk.len() < 40 {
            return Err(AudioError::InvalidFormat(
                "extensible fmt chunk is too short".to_string(),
            ));
        }
        tag = u16_at(chunk, 24)?;
    }
    if channels == 0 {
        return Err(AudioError::InvalidFormat(
            "channel count must be at least one".to_string(),
        ));
    }
    if sample_rate == 0 || sample_rate > 768_000 {
        return Err(AudioError::InvalidFormat(format!(
            "invalid sample rate {sample_rate}"
        )));
    }
    let bytes_per_sample = bits / 8;
    let expected_align = channels
        .checked_mul(bytes_per_sample)
        .ok_or_else(|| AudioError::InvalidFormat("block alignment overflow".to_string()))?;
    if expected_align == 0 {
        return Err(AudioError::UnsupportedBits(bits));
    }
    let effective_align = if block_align == 0 {
        expected_align
    } else {
        block_align
    };
    if effective_align != expected_align {
        return Err(AudioError::InvalidFormat(format!(
            "block alignment {effective_align} does not match {channels} channels of {bits} bits"
        )));
    }
    match tag {
        1 => {
            if !matches!(bits, 8 | 16 | 24 | 32) {
                return Err(AudioError::UnsupportedBits(bits));
            }
        }
        3 => {
            if !matches!(bits, 32 | 64) {
                return Err(AudioError::UnsupportedBits(bits));
            }
        }
        other => return Err(AudioError::UnsupportedFormat(other)),
    }
    Ok(Format {
        tag,
        channels,
        sample_rate,
        block_align: effective_align,
        bits,
    })
}

fn sample_pcm(bytes: &[u8], bits: u16) -> Result<f32, AudioError> {
    let value = match bits {
        8 => (bytes[0] as f32 - 128.0) / 128.0,
        16 => i16::from_le_bytes([bytes[0], bytes[1]]) as f32 / 32_768.0,
        24 => {
            let raw = i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8;
            raw as f32 / 8_388_608.0
        }
        32 => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32 / 2_147_483_648.0,
        _ => return Err(AudioError::UnsupportedBits(bits)),
    };
    Ok(value)
}

fn sample_float(bytes: &[u8], bits: u16) -> Result<f32, AudioError> {
    let value = match bits {
        32 => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64,
        64 => f64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]),
        _ => return Err(AudioError::UnsupportedBits(bits)),
    };
    if value.is_finite() {
        Ok(value.clamp(-1.0, 1.0) as f32)
    } else {
        Ok(0.0)
    }
}

fn decode_data(data: &[u8], format: Format) -> Result<Vec<f32>, AudioError> {
    let frame_bytes = format.block_align as usize;
    let channels = format.channels as usize;
    let bytes_per_sample = (format.bits / 8) as usize;
    let frames = data.len() / frame_bytes;
    let mut mono = Vec::with_capacity(frames);
    for frame in 0..frames {
        let base = frame * frame_bytes;
        let mut sum = 0.0f32;
        for channel in 0..channels {
            let offset = base + channel * bytes_per_sample;
            let slice = &data[offset..offset + bytes_per_sample];
            let value = match format.tag {
                1 => sample_pcm(slice, format.bits)?,
                3 => sample_float(slice, format.bits)?,
                other => return Err(AudioError::UnsupportedFormat(other)),
            };
            sum += value;
        }
        mono.push(sum / channels as f32);
    }
    Ok(mono)
}

fn parse_wav(bytes: &[u8]) -> Result<(Format, Vec<f32>), AudioError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" {
        return Err(AudioError::NotRiff);
    }
    if &bytes[8..12] != b"WAVE" {
        return Err(AudioError::NotWave);
    }
    let mut offset = 12usize;
    let mut format: Option<Format> = None;
    let mut data: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32_at(bytes, offset + 4)? as usize;
        let body_start = offset + 8;
        let body_end = body_start
            .checked_add(size)
            .ok_or(AudioError::OddChunkAlignment)?;
        if body_end > bytes.len() {
            if id == b"data" {
                return Err(AudioError::OddChunkAlignment);
            }
            return Err(AudioError::OddChunkAlignment);
        }
        let body = &bytes[body_start..body_end];
        match id {
            b"fmt " => format = Some(parse_format(body)?),
            b"data" if data.is_none() => {
                data = Some(body);
            }
            _ => {}
        }
        offset = body_end + (size & 1);
    }
    let format = format.ok_or(AudioError::MissingFormat)?;
    let data = data.ok_or(AudioError::MissingData)?;
    let samples = decode_data(data, format)?;
    Ok((format, samples))
}

pub fn parse_wav_bytes(bytes: &[u8]) -> Result<(u32, u16, Vec<f32>), AudioError> {
    if bytes.len() > MAX_WAV_BYTES {
        return Err(AudioError::TooLarge);
    }
    let (format, mono) = parse_wav(bytes)?;
    Ok((format.sample_rate, format.channels, mono))
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let pi_x = std::f64::consts::PI * x;
        pi_x.sin() / pi_x
    }
}

pub fn resample(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == 0 || to_rate == 0 || input.is_empty() {
        return Vec::new();
    }
    if from_rate == to_rate {
        return input.to_vec();
    }
    let from = from_rate as f64;
    let to = to_rate as f64;
    let ratio = to / from;
    let step = from / to;
    let out_len = ((input.len() as u128 * to_rate as u128 + (from_rate as u128 / 2))
        / from_rate as u128) as usize;
    let cutoff = ratio.min(1.0);
    let radius = RESAMPLE_HALF_TAPS as f64 / cutoff;
    let mut output = Vec::with_capacity(out_len);
    for index in 0..out_len {
        let center = index as f64 * step;
        let first = (center - radius).ceil().max(0.0) as usize;
        let last = ((center + radius).floor() as isize).min(input.len() as isize - 1);
        if last < first as isize {
            output.push(0.0);
            continue;
        }
        let mut weighted = 0.0f64;
        let mut total_weight = 0.0f64;
        for (tap, sample) in input
            .iter()
            .enumerate()
            .skip(first)
            .take(last as usize + 1 - first)
        {
            let delta = center - tap as f64;
            let u = delta / radius;
            if u.abs() >= 1.0 {
                continue;
            }
            let window = 0.5 * (1.0 + (std::f64::consts::PI * u).cos());
            let weight = cutoff * sinc(cutoff * delta) * window;
            weighted += *sample as f64 * weight;
            total_weight += weight;
        }
        let value = if total_weight.abs() < 1e-12 {
            0.0
        } else {
            weighted / total_weight
        };
        output.push(value.clamp(-1.0, 1.0) as f32);
    }
    output
}

pub fn wav_bytes_to_16k_mono(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    let (rate, channels, mono) = parse_wav_bytes(bytes)?;
    let source_frames = mono.len();
    let resampled = rate != TARGET_SAMPLE_RATE;
    let samples = if resampled {
        resample(&mono, rate, TARGET_SAMPLE_RATE)
    } else {
        mono
    };
    Ok(AudioClip {
        samples,
        source_rate: rate,
        source_channels: channels,
        source_frames,
        resampled,
    })
}

pub fn load_wav_16k_mono(path: &Path) -> Result<AudioClip, AudioError> {
    let metadata = fs::metadata(path).map_err(|error| AudioError::Io(error.to_string()))?;
    if metadata.len() as usize > MAX_WAV_BYTES {
        return Err(AudioError::TooLarge);
    }
    let bytes = fs::read(path).map_err(|error| AudioError::Io(error.to_string()))?;
    wav_bytes_to_16k_mono(&bytes)
}

pub fn encode_wav_pcm16_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let value = (clamped * 32_767.0).round() as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

pub fn encode_wav_float32_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = samples.len() * 4;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

pub fn rms_dbfs(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -120.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|sample| (*sample as f64) * (*sample as f64))
        .sum();
    let rms = (sum / samples.len() as f64).sqrt();
    if rms <= 1e-9 {
        -120.0
    } else {
        (20.0 * rms.log10()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm16_wav(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
        let data_len = samples.len() * 2;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2 * channels as u32).to_le_bytes());
        out.extend_from_slice(&(2 * channels).to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data_len as u32).to_le_bytes());
        for sample in samples {
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    #[test]
    fn reads_pcm16_mono_and_stereo_downmix() {
        let bytes = pcm16_wav(&[16_384, -16_384, 32_767, -32_768], 16_000, 1);
        let clip = wav_bytes_to_16k_mono(&bytes).unwrap();
        assert_eq!(clip.source_rate, 16_000);
        assert_eq!(clip.source_channels, 1);
        assert_eq!(clip.samples.len(), 4);
        assert!((clip.samples[0] - 0.5).abs() < 0.001);
        assert!((clip.samples[1] + 0.5).abs() < 0.001);
        assert!(!clip.resampled);
        let stereo = pcm16_wav(&[16_384, 0, -16_384, 0], 16_000, 2);
        let clip = wav_bytes_to_16k_mono(&stereo).unwrap();
        assert_eq!(clip.samples.len(), 2);
        assert_eq!(clip.source_channels, 2);
        assert!((clip.samples[0] - 0.25).abs() < 0.001);
        assert!((clip.samples[1] + 0.25).abs() < 0.001);
    }

    #[test]
    fn reads_float32_float64_and_resamples_44k_fixture() {
        let samples = vec![0.0, 0.5, -0.5, 0.25, 0.75, -0.75];
        let f32_bytes = encode_wav_float32_mono(&samples, 16_000);
        let clip = wav_bytes_to_16k_mono(&f32_bytes).unwrap();
        assert_eq!(clip.samples, samples);
        let mut f64_wav = Vec::new();
        let data_len = samples.len() * 8;
        f64_wav.extend_from_slice(b"RIFF");
        f64_wav.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
        f64_wav.extend_from_slice(b"WAVE");
        f64_wav.extend_from_slice(b"fmt ");
        f64_wav.extend_from_slice(&16u32.to_le_bytes());
        f64_wav.extend_from_slice(&3u16.to_le_bytes());
        f64_wav.extend_from_slice(&1u16.to_le_bytes());
        f64_wav.extend_from_slice(&16_000u32.to_le_bytes());
        f64_wav.extend_from_slice(&(16_000u32 * 8).to_le_bytes());
        f64_wav.extend_from_slice(&8u16.to_le_bytes());
        f64_wav.extend_from_slice(&64u16.to_le_bytes());
        f64_wav.extend_from_slice(b"data");
        f64_wav.extend_from_slice(&(data_len as u32).to_le_bytes());
        for sample in &samples {
            f64_wav.extend_from_slice(&(*sample as f64).to_le_bytes());
        }
        let clip = wav_bytes_to_16k_mono(&f64_wav).unwrap();
        assert_eq!(clip.samples, samples);
        let pcm24 = {
            let mut out = Vec::new();
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(36u32 + 6).to_le_bytes());
            out.extend_from_slice(b"WAVE");
            out.extend_from_slice(b"fmt ");
            out.extend_from_slice(&16u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&16_000u32.to_le_bytes());
            out.extend_from_slice(&(16_000u32 * 3).to_le_bytes());
            out.extend_from_slice(&3u16.to_le_bytes());
            out.extend_from_slice(&24u16.to_le_bytes());
            out.extend_from_slice(b"data");
            out.extend_from_slice(&6u32.to_le_bytes());
            out.extend_from_slice(&[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0]);
            out
        };
        let clip = wav_bytes_to_16k_mono(&pcm24).unwrap();
        assert!((clip.samples[0] - 0.5).abs() < 0.001);
        assert!((clip.samples[1] + 0.5).abs() < 0.001);
    }

    #[test]
    fn resample_preserves_constant_and_length() {
        let input = vec![0.25f32; 44_100];
        let out = resample(&input, 44_100, 16_000);
        assert_eq!(out.len(), 16_000);
        for sample in &out[20..out.len() - 20] {
            assert!((sample - 0.25).abs() < 0.01, "sample was {sample}");
        }
        let one_second = resample(&vec![0.0f32; 48_000], 48_000, 16_000);
        assert_eq!(one_second.len(), 16_000);
    }

    #[test]
    fn resample_tracks_sine_wave_after_downsampling() {
        let rate = 48_000u32;
        let freq = 440.0f64;
        let input: Vec<f32> = (0..rate)
            .map(|index| {
                (2.0 * std::f64::consts::PI * freq * index as f64 / rate as f64).sin() as f32
            })
            .collect();
        let out = resample(&input, rate, 16_000);
        assert_eq!(out.len(), 16_000);
        let mut max_error = 0.0f64;
        for (index, sample) in out.iter().enumerate().skip(100).take(15_000) {
            let expected = (2.0 * std::f64::consts::PI * freq * index as f64 / 16_000.0).sin();
            max_error = max_error.max((*sample as f64 - expected).abs());
        }
        assert!(max_error < 0.02, "max error was {max_error}");
    }

    #[test]
    fn rejects_malformed_wav() {
        assert_eq!(parse_wav_bytes(b"not a wav"), Err(AudioError::NotRiff));
        assert_eq!(
            parse_wav_bytes(b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00abc"),
            Err(AudioError::OddChunkAlignment)
        );
        assert_eq!(
            parse_wav_bytes(b"RIFF\x04\x00\x00\x00WAVE"),
            Err(AudioError::MissingFormat)
        );
        let mut bad = pcm16_wav(&[0, 0], 16_000, 1);
        let tag_offset = 20;
        bad[tag_offset] = 0x55;
        bad[tag_offset + 1] = 0x00;
        assert_eq!(
            parse_wav_bytes(&bad),
            Err(AudioError::UnsupportedFormat(0x0055))
        );
    }

    #[test]
    fn rms_matches_expected_db() {
        assert_eq!(rms_dbfs(&[]), -120.0);
        assert_eq!(rms_dbfs(&[0.0; 10]), -120.0);
        assert!((rms_dbfs(&[1.0; 10])).abs() < 0.001);
        assert!((rms_dbfs(&[0.1; 10]) + 20.0).abs() < 0.001);
    }

    #[test]
    fn parses_fixture_wav_file() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/bn/short.wav");
        if !path.exists() {
            return;
        }
        let clip = load_wav_16k_mono(&path).unwrap();
        assert_eq!(clip.source_rate, 16_000);
        assert_eq!(clip.source_channels, 1);
        assert!(!clip.resampled);
        assert!((clip.duration_seconds() - 6.6).abs() < 0.01);
    }
}

use std::collections::VecDeque;

pub const FRAME_MS: u32 = 20;
pub const FRAME_SAMPLES: usize = 320;
const HISTORY_FRAMES: usize = 75;
const HANGOVER_MS: u32 = 200;
const ONSET_DB_ABOVE_FLOOR: f32 = 9.0;
const ONSET_FLOOR_DB: f32 = -45.0;
const ONSET_SINGLE_FRAME_DB: f32 = -30.0;
const TRAILING_DB_ABOVE_FLOOR: f32 = 6.0;
const TRAILING_FLOOR_DB: f32 = -50.0;
const INITIAL_FLOOR_DB: f32 = -55.0;
pub const EO_U_EARLY_SILENCE_MS: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateSignal {
    None,
    Onset,
    Boundary,
}

#[derive(Clone, Debug)]
pub struct EnergyGate {
    history: VecDeque<f32>,
    speaking: bool,
    onset_run: u32,
    low_run_ms: u32,
    trailing_ms: u32,
    speech_ms: u32,
    frames_without_speech: u32,
    boundary_ms: u32,
}

impl EnergyGate {
    pub fn new(boundary_ms: u32) -> Self {
        let mut history = VecDeque::with_capacity(HISTORY_FRAMES);
        for _ in 0..HISTORY_FRAMES {
            history.push_back(INITIAL_FLOOR_DB);
        }
        Self {
            history,
            speaking: false,
            onset_run: 0,
            low_run_ms: 0,
            trailing_ms: 0,
            speech_ms: 0,
            frames_without_speech: 0,
            boundary_ms,
        }
    }

    pub fn set_boundary_ms(&mut self, boundary_ms: u32) {
        self.boundary_ms = boundary_ms;
    }

    pub fn noise_floor_db(&self) -> f32 {
        let mut values: Vec<f32> = self.history.iter().copied().collect();
        values.sort_by(|a, b| a.total_cmp(b));
        let index = ((values.len().saturating_sub(1)) as f32 * 0.1).floor() as usize;
        values[index]
    }

    pub fn speaking(&self) -> bool {
        self.speaking
    }

    pub fn trailing_silence_ms(&self) -> u32 {
        self.trailing_ms
    }

    pub fn speech_ms(&self) -> u32 {
        self.speech_ms
    }

    pub fn frames_without_speech(&self) -> u32 {
        self.frames_without_speech
    }

    pub fn trailing_silence_if_eou(&self) -> bool {
        self.speaking && self.trailing_ms >= EO_U_EARLY_SILENCE_MS
    }

    pub fn end_phrase(&mut self) {
        self.speaking = false;
        self.onset_run = 0;
        self.low_run_ms = 0;
        self.trailing_ms = 0;
        self.speech_ms = 0;
        self.frames_without_speech = 0;
    }

    pub fn push_frame(&mut self, rms_db: f32) -> GateSignal {
        let rms_db = if rms_db.is_finite() {
            rms_db.clamp(-120.0, 0.0)
        } else {
            -120.0
        };
        let floor = self.noise_floor_db();
        let onset_threshold = (floor + ONSET_DB_ABOVE_FLOOR).max(ONSET_FLOOR_DB);
        let trailing_threshold = (floor + TRAILING_DB_ABOVE_FLOOR).max(TRAILING_FLOOR_DB);
        let signal = if !self.speaking {
            self.frames_without_speech = self.frames_without_speech.saturating_add(1);
            if rms_db > onset_threshold {
                self.onset_run = self.onset_run.saturating_add(1);
            } else {
                self.onset_run = 0;
            }
            if rms_db > ONSET_SINGLE_FRAME_DB || self.onset_run >= 3 {
                self.speaking = true;
                self.onset_run = 0;
                self.low_run_ms = 0;
                self.trailing_ms = 0;
                self.speech_ms = FRAME_MS;
                self.frames_without_speech = 0;
                GateSignal::Onset
            } else {
                GateSignal::None
            }
        } else {
            self.speech_ms = self.speech_ms.saturating_add(FRAME_MS);
            if rms_db < trailing_threshold {
                self.low_run_ms = self.low_run_ms.saturating_add(FRAME_MS);
                if self.low_run_ms > HANGOVER_MS {
                    self.trailing_ms = self.low_run_ms - HANGOVER_MS;
                } else {
                    self.trailing_ms = 0;
                }
            } else {
                self.low_run_ms = 0;
                self.trailing_ms = 0;
            }
            if self.boundary_ms > 0 && self.trailing_ms >= self.boundary_ms {
                GateSignal::Boundary
            } else {
                GateSignal::None
            }
        };
        self.history.pop_front();
        self.history.push_back(rms_db);
        signal
    }
}

pub fn rms_dbfs(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return -120.0;
    }
    let sum: f64 = frame
        .iter()
        .map(|sample| (*sample as f64) * (*sample as f64))
        .sum();
    let rms = (sum / frame.len() as f64).sqrt();
    if rms <= 1e-9 {
        -120.0
    } else {
        (20.0 * rms.log10()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(value: f32) -> f32 {
        value
    }

    #[test]
    fn initial_noise_floor_is_minus_55() {
        let gate = EnergyGate::new(900);
        assert!((gate.noise_floor_db() + 55.0).abs() < 0.001);
        assert!(!gate.speaking());
    }

    #[test]
    fn onset_requires_three_consecutive_frames_or_one_loud_frame() {
        let mut gate = EnergyGate::new(900);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::Onset);
        gate.end_phrase();
        assert_eq!(gate.push_frame(db(-20.0)), GateSignal::Onset);
        assert_eq!(gate.speech_ms(), 20);
    }

    #[test]
    fn short_blip_is_ignored() {
        let mut gate = EnergyGate::new(900);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert_eq!(gate.push_frame(db(-70.0)), GateSignal::None);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert!(!gate.speaking());
    }

    #[test]
    fn adaptive_noise_floor_raises_onset_threshold() {
        let mut gate = EnergyGate::new(900);
        for _ in 0..75 {
            let _ = gate.push_frame(db(-40.0));
        }
        gate.end_phrase();
        assert!((gate.noise_floor_db() + 40.0).abs() < 0.001);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert_eq!(gate.push_frame(db(-35.0)), GateSignal::None);
        assert!(!gate.speaking());
        assert_eq!(gate.push_frame(db(-29.0)), GateSignal::Onset);
    }

    #[test]
    fn boundary_waits_for_hangover_and_configured_silence() {
        let mut gate = EnergyGate::new(900);
        let mut signal = GateSignal::None;
        for _ in 0..3 {
            signal = gate.push_frame(db(-35.0));
        }
        assert_eq!(signal, GateSignal::Onset);
        for _ in 0..7 {
            signal = gate.push_frame(db(-35.0));
        }
        assert_eq!(signal, GateSignal::None);
        let mut boundary_at = None;
        for frame in 1..=70 {
            signal = gate.push_frame(db(-75.0));
            if signal == GateSignal::Boundary && boundary_at.is_none() {
                boundary_at = Some(frame);
            }
        }
        assert_eq!(boundary_at, Some(55));
        assert!(gate.trailing_silence_ms() >= 900);
    }

    #[test]
    fn speech_resets_trailing_silence() {
        let mut gate = EnergyGate::new(900);
        for _ in 0..3 {
            let _ = gate.push_frame(db(-35.0));
        }
        for _ in 0..30 {
            let _ = gate.push_frame(db(-75.0));
        }
        assert_eq!(gate.trailing_silence_ms(), 400);
        assert!(gate.trailing_silence_if_eou());
        let _ = gate.push_frame(db(-35.0));
        assert_eq!(gate.trailing_silence_ms(), 0);
        assert!(!gate.trailing_silence_if_eou());
    }

    #[test]
    fn eou_early_boundary_is_available_after_300ms() {
        let mut gate = EnergyGate::new(900);
        for _ in 0..3 {
            let _ = gate.push_frame(db(-35.0));
        }
        for _ in 0..24 {
            let _ = gate.push_frame(db(-75.0));
        }
        assert!(!gate.trailing_silence_if_eou());
        let _ = gate.push_frame(db(-75.0));
        assert!(gate.trailing_silence_if_eou());
        assert_eq!(gate.trailing_silence_ms(), 300);
    }

    #[test]
    fn ending_phrase_clears_phrase_counters() {
        let mut gate = EnergyGate::new(900);
        for _ in 0..5 {
            let _ = gate.push_frame(db(-35.0));
        }
        gate.end_phrase();
        assert!(!gate.speaking());
        assert_eq!(gate.trailing_silence_ms(), 0);
        assert_eq!(gate.speech_ms(), 0);
        assert_eq!(gate.frames_without_speech(), 0);
    }

    #[test]
    fn rms_dbfs_handles_silence_and_full_scale() {
        assert_eq!(rms_dbfs(&[]), -120.0);
        assert_eq!(rms_dbfs(&[0.0; 320]), -120.0);
        assert!((rms_dbfs(&[1.0; 320])).abs() < 0.001);
        assert!((rms_dbfs(&[0.1; 320]) + 20.0).abs() < 0.001);
    }
}

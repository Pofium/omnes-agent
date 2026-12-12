//! Voice Activity Detection trait and event types.

/// Result of processing a chunk of audio samples through a VAD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    /// No speech detected; continue listening.
    Silence,
    /// Speech has just started.
    SpeechStart,
    /// Speech has just ended.
    SpeechEnd,
}

/// Pluggable Voice Activity Detector.
/// Implementations receive mono f32 samples and emit [`VadEvent`] transitions.
pub trait Vad: Send + Sync {
    /// Process a buffer of mono f32 samples and return the detected event.
    fn process(&mut self, samples: &[f32]) -> VadEvent;
}

#[derive(Debug, Default)]
pub struct NoopVad;

impl Vad for NoopVad {
    fn process(&mut self, _samples: &[f32]) -> VadEvent {
        VadEvent::Silence
    }
}

/// Tuning for [`EnergyVad`]. Defaults target 16 kHz mono f32 in `[-1.0, 1.0]`,
/// matching the Gemini Live input format (`audio/pcm;rate=16000`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnergyVadConfig {
    /// RMS amplitude at/above which a frame counts as speech (`0.01` ≈ −40 dBFS).
    pub energy_threshold: f32,
    /// Consecutive speech frames required before `SpeechStart` (onset debounce).
    pub onset_frames: u32,
    /// Consecutive silent frames required before `SpeechEnd` (hangover debounce).
    pub release_frames: u32,
}

impl Default for EnergyVadConfig {
    fn default() -> Self {
        Self {
            energy_threshold: 0.01,
            onset_frames: 3,
            release_frames: 8,
        }
    }
}

/// Deterministic, dependency-free energy VAD (I7.3, ADR-I7).
///
/// Tracks per-frame RMS energy with onset/release debouncing so broadband noise
/// does not flap the state. Emits `SpeechStart` on the frame that completes the
/// onset run and `SpeechEnd` on the frame that completes the release run; every
/// other frame is `Silence`. During active speech, isolated silent frames do not
/// end the turn until the release run is reached.
#[derive(Debug, Clone)]
pub struct EnergyVad {
    config: EnergyVadConfig,
    speaking: bool,
    speech_run: u32,
    silence_run: u32,
}

impl EnergyVad {
    /// Build an `EnergyVad` with the default config.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(EnergyVadConfig::default())
    }

    /// Build an `EnergyVad` with an explicit config.
    #[must_use]
    pub fn with_config(config: EnergyVadConfig) -> Self {
        Self {
            config,
            speaking: false,
            speech_run: 0,
            silence_run: 0,
        }
    }

    /// Whether the detector currently considers speech active.
    #[must_use]
    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    /// RMS amplitude of a mono frame (`0.0` for empty input).
    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }
}

impl Default for EnergyVad {
    fn default() -> Self {
        Self::new()
    }
}

impl Vad for EnergyVad {
    fn process(&mut self, samples: &[f32]) -> VadEvent {
        if samples.is_empty() {
            return VadEvent::Silence;
        }
        if Self::rms(samples) >= self.config.energy_threshold {
            self.silence_run = 0;
            if self.speaking {
                return VadEvent::Silence;
            }
            self.speech_run += 1;
            if self.speech_run >= self.config.onset_frames {
                self.speaking = true;
                self.speech_run = 0;
                return VadEvent::SpeechStart;
            }
        } else {
            self.speech_run = 0;
            if !self.speaking {
                return VadEvent::Silence;
            }
            self.silence_run += 1;
            if self.silence_run >= self.config.release_frames {
                self.speaking = false;
                self.silence_run = 0;
                return VadEvent::SpeechEnd;
            }
        }
        VadEvent::Silence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_vad_always_silence() {
        let mut vad = NoopVad;
        assert_eq!(vad.process(&[0.0; 160]), VadEvent::Silence);
        assert_eq!(vad.process(&[0.5; 160]), VadEvent::Silence);
    }

    #[test]
    fn default_noop_vad_treats_empty_input_as_silence() {
        let mut vad = NoopVad;
        assert_eq!(vad.process(&[]), VadEvent::Silence);
    }

    #[test]
    fn energy_vad_detects_speech_burst_with_hysteresis() {
        let mut vad = EnergyVad::new(); // onset 3, release 8, threshold 0.01
        for _ in 0..10 {
            assert_eq!(vad.process(&[0.0; 160]), VadEvent::Silence);
        }
        // Two loud frames are below the onset run.
        assert_eq!(vad.process(&[0.5; 160]), VadEvent::Silence);
        assert_eq!(vad.process(&[0.5; 160]), VadEvent::Silence);
        // The third loud frame trips onset.
        assert_eq!(vad.process(&[0.5; 160]), VadEvent::SpeechStart);
        assert!(vad.is_speaking());
        // Continued speech stays `Silence` (already speaking).
        assert_eq!(vad.process(&[0.5; 160]), VadEvent::Silence);
        // Release needs the full hangover run.
        for _ in 0..7 {
            assert_eq!(vad.process(&[0.0; 160]), VadEvent::Silence);
        }
        assert_eq!(vad.process(&[0.0; 160]), VadEvent::SpeechEnd);
        assert!(!vad.is_speaking());
        assert_eq!(vad.process(&[0.0; 160]), VadEvent::Silence);
    }

    #[test]
    fn energy_vad_treats_below_threshold_as_silence() {
        let mut vad = EnergyVad::new();
        for _ in 0..20 {
            assert_eq!(vad.process(&[0.005; 160]), VadEvent::Silence);
        }
        assert!(!vad.is_speaking());
    }

    #[test]
    fn energy_vad_speech_frame_resets_release_run() {
        let mut vad = EnergyVad::new();
        for _ in 0..3 {
            vad.process(&[0.5; 160]);
        }
        assert!(vad.is_speaking());
        // Seven silent frames, then one loud frame resets the hangover.
        for _ in 0..7 {
            assert_eq!(vad.process(&[0.0; 160]), VadEvent::Silence);
        }
        assert_eq!(vad.process(&[0.5; 160]), VadEvent::Silence);
        assert!(vad.is_speaking());
        // Now the full release run is required again.
        for _ in 0..7 {
            assert_eq!(vad.process(&[0.0; 160]), VadEvent::Silence);
        }
        assert_eq!(vad.process(&[0.0; 160]), VadEvent::SpeechEnd);
    }

    #[test]
    fn energy_vad_honours_custom_debounce_config() {
        let mut vad = EnergyVad::with_config(EnergyVadConfig {
            energy_threshold: 0.02,
            onset_frames: 1,
            release_frames: 1,
        });
        assert_eq!(vad.process(&[0.1; 8]), VadEvent::SpeechStart);
        assert_eq!(vad.process(&[0.0; 8]), VadEvent::SpeechEnd);
    }

    #[test]
    fn energy_vad_empty_input_keeps_state() {
        let mut vad = EnergyVad::new();
        for _ in 0..3 {
            vad.process(&[0.5; 160]);
        }
        assert!(vad.is_speaking());
        assert_eq!(vad.process(&[]), VadEvent::Silence);
        assert!(vad.is_speaking());
    }
}

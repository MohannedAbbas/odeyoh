use std::collections::VecDeque;

use odeyoh_core::PcmAudio;

use crate::AudioError;

/// Configuration for the deterministic energy-based utterance segmenter.
///
/// Durations are milliseconds and converted to samples using the segmenter's
/// sample rate. Thresholds are RMS amplitudes in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmenterConfig {
    /// Analysis frame size.
    pub frame_ms: u32,
    /// Audio kept from before speech onset so the first syllable is not lost.
    pub pre_roll_ms: u32,
    /// RMS threshold that starts an utterance while idle.
    pub start_threshold: f32,
    /// Lower RMS threshold that keeps an utterance active (hysteresis).
    pub end_threshold: f32,
    /// Minimum speech duration required to emit a segment.
    pub min_speech_ms: u32,
    /// Silence duration that finalizes an utterance.
    pub min_silence_ms: u32,
    /// Hard upper bound on one segment; longer speech is split.
    pub max_segment_ms: u32,
}

impl Default for SegmenterConfig {
    fn default() -> Self {
        Self {
            frame_ms: 20,
            pre_roll_ms: 300,
            start_threshold: 0.05,
            end_threshold: 0.02,
            min_speech_ms: 200,
            min_silence_ms: 600,
            max_segment_ms: 30_000,
        }
    }
}

/// Streaming energy-based voice activity segmenter with pre-roll.
///
/// It emits finalized [`PcmAudio`] utterances at the segmenter's native sample
/// rate. Call [`Segmenter::flush`] at end of stream to emit an utterance that
/// is still in progress. This is the deterministic first VAD; a model-based VAD
/// can replace it behind the same push/flush shape later.
#[derive(Debug)]
pub struct Segmenter {
    sample_rate: u32,
    frame_len: usize,
    pre_roll_len: usize,
    min_speech_len: usize,
    min_silence_len: usize,
    max_segment_len: usize,
    start_threshold: f32,
    end_threshold: f32,
    pending: Vec<f32>,
    pre_roll: VecDeque<f32>,
    current: Vec<f32>,
    last_speech_len: usize,
    speech_samples: usize,
    silence_samples: usize,
    active: bool,
}

impl Segmenter {
    /// Create a segmenter for mono samples at `sample_rate`.
    pub fn new(sample_rate: u32, config: SegmenterConfig) -> Result<Self, AudioError> {
        if sample_rate == 0 {
            return Err(AudioError::InvalidConfig(
                "sample rate must be greater than zero".to_owned(),
            ));
        }
        if config.frame_ms == 0 {
            return Err(AudioError::InvalidConfig(
                "frame_ms must be greater than zero".to_owned(),
            ));
        }
        if config.min_speech_ms == 0 {
            return Err(AudioError::InvalidConfig(
                "min_speech_ms must be greater than zero".to_owned(),
            ));
        }
        if config.min_silence_ms == 0 {
            return Err(AudioError::InvalidConfig(
                "min_silence_ms must be greater than zero".to_owned(),
            ));
        }
        if config.max_segment_ms < config.frame_ms {
            return Err(AudioError::InvalidConfig(
                "max_segment_ms must be at least frame_ms".to_owned(),
            ));
        }
        if !config.start_threshold.is_finite() || config.start_threshold <= 0.0 {
            return Err(AudioError::InvalidConfig(
                "start_threshold must be finite and greater than zero".to_owned(),
            ));
        }
        if !config.end_threshold.is_finite()
            || config.end_threshold <= 0.0
            || config.end_threshold > config.start_threshold
        {
            return Err(AudioError::InvalidConfig(
                "end_threshold must be finite, greater than zero and <= start_threshold".to_owned(),
            ));
        }

        let frame_len = ms_to_samples(sample_rate, config.frame_ms).max(1);
        let pre_roll_len = ms_to_samples(sample_rate, config.pre_roll_ms);
        let min_speech_len = ms_to_samples(sample_rate, config.min_speech_ms).max(1);
        let min_silence_len = ms_to_samples(sample_rate, config.min_silence_ms).max(1);
        let max_segment_len = ms_to_samples(sample_rate, config.max_segment_ms).max(frame_len);

        Ok(Self {
            sample_rate,
            frame_len,
            pre_roll_len,
            min_speech_len,
            min_silence_len,
            max_segment_len,
            start_threshold: config.start_threshold,
            end_threshold: config.end_threshold,
            pending: Vec::with_capacity(frame_len),
            pre_roll: VecDeque::with_capacity(pre_roll_len),
            current: Vec::new(),
            last_speech_len: 0,
            speech_samples: 0,
            silence_samples: 0,
            active: false,
        })
    }

    /// Whether an utterance is currently being accumulated.
    pub fn is_speech_active(&self) -> bool {
        self.active
    }

    /// Feed mono samples at the segmenter's native rate and return any
    /// utterances finalized by this call.
    pub fn push(&mut self, samples: &[f32]) -> Vec<PcmAudio> {
        let mut finalized = Vec::new();

        for &sample in samples {
            self.pending.push(sample);
            if self.pending.len() >= self.frame_len {
                let frame = std::mem::take(&mut self.pending);
                self.process_frame(frame, &mut finalized);
            }
        }

        finalized
    }

    /// Finalize an in-progress utterance at end of stream.
    pub fn flush(&mut self) -> Option<PcmAudio> {
        let mut finalized = Vec::new();

        if self.active && !self.pending.is_empty() {
            let mut frame = std::mem::take(&mut self.pending);
            frame.resize(self.frame_len, 0.0);
            self.process_frame(frame, &mut finalized);
        } else {
            self.pending.clear();
        }

        if self.active {
            self.finish_current(&mut finalized);
        }

        finalized.into_iter().next()
    }

    fn process_frame(&mut self, frame: Vec<f32>, finalized: &mut Vec<PcmAudio>) {
        let frame_len = frame.len();
        let rms = rms(&frame);

        if !self.active {
            if rms >= self.start_threshold {
                let mut current = Vec::with_capacity(self.pre_roll.len() + frame_len);
                current.extend(self.pre_roll.drain(..));
                current.extend_from_slice(&frame);
                self.current = current;
                self.last_speech_len = self.current.len();
                self.speech_samples = frame_len;
                self.silence_samples = 0;
                self.active = true;
                self.finalize_if_at_max(finalized);
            } else {
                self.pre_roll.extend(frame);
                while self.pre_roll.len() > self.pre_roll_len {
                    self.pre_roll.pop_front();
                }
            }
            return;
        }

        self.current.extend_from_slice(&frame);

        if rms >= self.end_threshold {
            self.last_speech_len = self.current.len();
            self.speech_samples += frame_len;
            self.silence_samples = 0;
        } else {
            self.silence_samples += frame_len;
            if self.silence_samples >= self.min_silence_len {
                self.finish_current(finalized);
                return;
            }
        }

        self.finalize_if_at_max(finalized);
    }

    fn finalize_if_at_max(&mut self, finalized: &mut Vec<PcmAudio>) {
        if self.active && self.current.len() >= self.max_segment_len {
            self.finish_current(finalized);
        }
    }

    fn finish_current(&mut self, finalized: &mut Vec<PcmAudio>) {
        if self.speech_samples >= self.min_speech_len && self.last_speech_len > 0 {
            let mut samples = std::mem::take(&mut self.current);
            samples.truncate(self.last_speech_len.min(samples.len()));
            if let Ok(audio) = PcmAudio::new(self.sample_rate, samples) {
                finalized.push(audio);
            }
        }

        self.active = false;
        self.current.clear();
        self.last_speech_len = 0;
        self.speech_samples = 0;
        self.silence_samples = 0;
        self.pre_roll.clear();
    }
}

fn ms_to_samples(sample_rate: u32, ms: u32) -> usize {
    ((sample_rate as u64 * ms as u64) / 1_000) as usize
}

fn rms(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    let power = frame.iter().map(|sample| sample * sample).sum::<f32>() / frame.len() as f32;
    power.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn millisecond_conversion_matches_common_sample_rates() {
        assert_eq!(ms_to_samples(16_000, 20), 320);
        assert_eq!(ms_to_samples(48_000, 20), 960);
        assert_eq!(ms_to_samples(44_100, 20), 882);
        assert_eq!(ms_to_samples(16_000, 0), 0);
    }

    #[test]
    fn rms_handles_empty_silence_and_constant_signals() {
        assert_eq!(rms(&[]), 0.0);
        assert_eq!(rms(&[0.0, 0.0, 0.0, 0.0]), 0.0);
        assert!((rms(&[0.5, 0.5, 0.5, 0.5]) - 0.5).abs() < 1e-6);
        // A full-scale sine has RMS 1/sqrt(2).
        let sine: Vec<f32> = (0..2_000)
            .map(|i| (i as f32 / 2_000.0 * std::f32::consts::TAU).sin())
            .collect();
        assert!((rms(&sine) - 1.0 / 2.0_f32.sqrt()).abs() < 1e-3);
    }
}

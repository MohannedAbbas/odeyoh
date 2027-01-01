use thiserror::Error;

/// Mono PCM audio held as normalized `f32` samples in `[-1.0, 1.0]`.
///
/// The core does not assume a particular sample rate at the type level, but
/// ASR engines expect canonical 16 kHz mono audio produced by `odeyoh-audio`.
#[derive(Debug, Clone, PartialEq)]
pub struct PcmAudio {
    sample_rate: u32,
    samples: Vec<f32>,
}

impl PcmAudio {
    /// Validate and construct a PCM buffer.
    ///
    /// Rejects a zero sample rate and any non-finite sample (NaN or infinity).
    pub fn new(sample_rate: u32, samples: Vec<f32>) -> Result<Self, AudioError> {
        if sample_rate == 0 {
            return Err(AudioError::ZeroSampleRate);
        }

        if let Some((index, _)) = samples.iter().enumerate().find(|(_, s)| !s.is_finite()) {
            return Err(AudioError::NonFiniteSample { index });
        }

        Ok(Self {
            sample_rate,
            samples,
        })
    }

    /// Sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Mono samples in `[-1.0, 1.0]`.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// Consume the buffer and return its samples.
    pub fn into_samples(self) -> Vec<f32> {
        self.samples
    }

    /// Duration in seconds.
    pub fn duration_secs(&self) -> f64 {
        self.samples.len() as f64 / self.sample_rate as f64
    }

    /// Whether the buffer contains no samples.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

/// Validation errors for [`PcmAudio`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudioError {
    #[error("sample rate must be greater than zero")]
    ZeroSampleRate,

    #[error("sample at index {index} is not finite")]
    NonFiniteSample { index: usize },
}

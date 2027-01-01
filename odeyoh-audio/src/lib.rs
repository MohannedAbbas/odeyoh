#![forbid(unsafe_code)]
//! WAV decoding and canonicalization for `odeyoh`.
//!
//! All speech that enters the ASR layer is canonicalized to **16 kHz mono
//! `f32`** audio. This crate handles WAV files first; compressed formats and
//! live capture arrive in later milestones behind the same [`PcmAudio`] type.
//!
//! ```no_run
//! use odeyoh_audio::load_wav;
//!
//! let audio = load_wav("fixtures/audio/en/jfk.wav")?;
//! assert_eq!(audio.sample_rate(), 16_000);
//! # Ok::<(), odeyoh_audio::AudioError>(())
//! ```

use std::fs::File;
use std::io::{BufReader, Cursor, Read};
use std::path::Path;

use hound::{SampleFormat, WavReader};
use odeyoh_core::{AudioError as CoreAudioError, PcmAudio};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use thiserror::Error;

mod capture;
mod segment;

pub use capture::{
    CaptureFormat, CaptureHandle, InputDeviceInfo, list_input_devices, start_default_input,
    start_input,
};
pub use segment::{Segmenter, SegmenterConfig};

/// Sample rate required by every ASR engine in the first milestone.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Errors returned while reading, downmixing or resampling audio.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AudioError {
    #[error("failed to read audio file: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid WAV file: {0}")]
    Wav(#[from] hound::Error),

    #[error(transparent)]
    Core(#[from] CoreAudioError),

    #[error("invalid channel count: {0} (must be at least 1)")]
    InvalidChannels(u16),

    #[error(
        "unsupported WAV bit depth: {0} bits (expected 16, 24, 32-bit integer or 32-bit float)"
    )]
    UnsupportedBitsPerSample(u16),

    #[error("resampling failed: {0}")]
    Resample(String),

    #[error("invalid segmenter configuration: {0}")]
    InvalidConfig(String),

    #[error("audio capture failed: {0}")]
    Capture(String),
}

/// Load a WAV file from disk and canonicalize it to 16 kHz mono audio.
pub fn load_wav(path: impl AsRef<Path>) -> Result<PcmAudio, AudioError> {
    let file = File::open(path)?;
    decode_reader(BufReader::new(file))
}

/// Decode WAV bytes in memory and canonicalize them to 16 kHz mono audio.
pub fn decode_wav(bytes: &[u8]) -> Result<PcmAudio, AudioError> {
    decode_reader(Cursor::new(bytes))
}

fn decode_reader<R: Read>(reader: R) -> Result<PcmAudio, AudioError> {
    let mut reader = WavReader::new(reader)?;
    let spec = reader.spec();

    if spec.channels == 0 {
        return Err(AudioError::InvalidChannels(0));
    }

    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => {
            if spec.bits_per_sample != 32 {
                return Err(AudioError::UnsupportedBitsPerSample(spec.bits_per_sample));
            }
            reader.samples::<f32>().collect::<Result<Vec<_>, _>>()?
        }
        SampleFormat::Int => match spec.bits_per_sample {
            16 => reader
                .samples::<i16>()
                .map(|sample| sample.map(|s| f32::from(s) / 32_768.0))
                .collect::<Result<Vec<_>, _>>()?,
            24 | 32 => {
                let scale = (1_i64 << (spec.bits_per_sample - 1)) as f32;
                reader
                    .samples::<i32>()
                    .map(|sample| sample.map(|s| s as f32 / scale))
                    .collect::<Result<Vec<_>, _>>()?
            }
            bits => return Err(AudioError::UnsupportedBitsPerSample(bits)),
        },
    };

    canonicalize_pcm(&samples, spec.sample_rate, spec.channels)
}

/// Downmix interleaved samples to mono by averaging each frame's channels.
///
/// A trailing partial frame, if any, is ignored.
pub fn downmix_interleaved(samples: &[f32], channels: u16) -> Result<Vec<f32>, AudioError> {
    if channels == 0 {
        return Err(AudioError::InvalidChannels(0));
    }

    let channel_count = usize::from(channels);
    let mut mono = Vec::with_capacity(samples.len() / channel_count);
    for frame in samples.chunks_exact(channel_count) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push(sum / channel_count as f32);
    }
    Ok(mono)
}

/// Downmix interleaved samples to mono and resample to [`TARGET_SAMPLE_RATE`].
pub fn canonicalize_pcm(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<PcmAudio, AudioError> {
    // Validate the rate and samples even when the input is already canonical.
    let _ = PcmAudio::new(sample_rate, Vec::new())?;

    let mono = downmix_interleaved(samples, channels)?;

    let resampled = if sample_rate == TARGET_SAMPLE_RATE {
        mono
    } else {
        resample_mono(&mono, sample_rate, TARGET_SAMPLE_RATE)?
    };

    Ok(PcmAudio::new(TARGET_SAMPLE_RATE, resampled)?)
}

fn resample_mono(input: &[f32], from_rate: u32, to_rate: u32) -> Result<Vec<f32>, AudioError> {
    if input.is_empty() {
        return Ok(Vec::new());
    }

    let ratio = to_rate as f64 / from_rate as f64;
    let params = SincInterpolationParameters {
        sinc_len: 128,
        f_cutoff: 0.95,
        interpolation: SincInterpolationType::Linear,
        oversampling_factor: 256,
        window: WindowFunction::BlackmanHarris2,
    };
    let mut resampler = SincFixedIn::<f32>::new(ratio, 1.0, params, 1024, 1)
        .map_err(|error| AudioError::Resample(error.to_string()))?;

    let delay = resampler.output_delay();
    let mut output = Vec::with_capacity((input.len() as f64 * ratio).ceil() as usize + delay);
    let mut offset = 0;

    while offset < input.len() {
        let end = (offset + resampler.input_frames_next()).min(input.len());
        let chunk = &input[offset..end];
        let mut produced = resampler
            .process_partial(Some(&[chunk]), None)
            .map_err(|error| AudioError::Resample(error.to_string()))?;
        if let Some(channel) = produced.first_mut() {
            output.append(channel);
        }
        offset = end;
    }

    if delay > 0 && output.len() > delay {
        output.drain(..delay);
    }

    let expected = ((input.len() as f64) * ratio).round() as usize;
    output.truncate(expected);
    Ok(output)
}

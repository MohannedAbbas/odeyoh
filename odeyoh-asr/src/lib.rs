#![forbid(unsafe_code)]
//! ASR engine adapters for `odeyoh`.
//!
//! The core trait lives in `odeyoh-core`. This crate wraps concrete engines
//! from existing runtimes instead of reimplementing inference:
//!
//! - `ParakeetEngine` (feature `parakeet`, default): NVIDIA Parakeet TDT 0.6B
//!   v3 int8 via `transcribe-rs`/ONNX Runtime.
//! - `WhisperEngine` (feature `whisper`, opt-in): whisper.cpp GGML models via
//!   `whisper-rs`.
//!
//! English and Spanish are the only languages in the first milestone.
//!
//! ```no_run
//! use odeyoh_asr::ParakeetEngine;
//! use odeyoh_core::{AsrEngine, Language, PcmAudio, TranscriptionRequest};
//!
//! let audio = PcmAudio::new(16_000, vec![0.0; 16_000]).unwrap();
//! let mut engine = ParakeetEngine::load("models/parakeet-tdt-0.6b-v3-int8")?;
//! let transcript = engine.transcribe(&TranscriptionRequest::new(audio, Language::English))?;
//! println!("{}", transcript.text());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#[cfg(feature = "parakeet")]
mod parakeet;
#[cfg(feature = "whisper")]
mod whisper;

#[cfg(feature = "parakeet")]
pub use parakeet::ParakeetEngine;
#[cfg(feature = "whisper")]
pub use whisper::WhisperEngine;

#[cfg(any(feature = "parakeet", feature = "whisper"))]
use odeyoh_core::{AsrError, PcmAudio};

#[cfg(any(feature = "parakeet", feature = "whisper"))]
const REQUIRED_SAMPLE_RATE: u32 = 16_000;

#[cfg(any(feature = "parakeet", feature = "whisper"))]
pub(crate) fn validate_audio(audio: &PcmAudio, engine: &str) -> Result<(), AsrError> {
    if audio.is_empty() {
        return Err(AsrError::EmptyAudio);
    }
    if audio.sample_rate() != REQUIRED_SAMPLE_RATE {
        return Err(AsrError::backend(
            engine,
            format!(
                "expected {REQUIRED_SAMPLE_RATE} Hz mono audio, got {} Hz",
                audio.sample_rate()
            ),
        ));
    }
    Ok(())
}

#[cfg(all(test, any(feature = "parakeet", feature = "whisper")))]
mod tests {
    use super::*;

    #[test]
    fn validate_audio_rejects_empty_and_non_canonical_rates() {
        let empty = PcmAudio::new(16_000, Vec::new()).unwrap();
        assert_eq!(validate_audio(&empty, "test"), Err(AsrError::EmptyAudio));

        let wrong_rate = PcmAudio::new(48_000, vec![0.0; 8]).unwrap();
        assert!(matches!(
            validate_audio(&wrong_rate, "test"),
            Err(AsrError::Backend { .. })
        ));

        let canonical = PcmAudio::new(16_000, vec![0.0; 8]).unwrap();
        assert_eq!(validate_audio(&canonical, "test"), Ok(()));
    }
}

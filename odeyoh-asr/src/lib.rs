#![forbid(unsafe_code)]
//! ASR engine adapters for `odeyoh`.
//!
//! The core trait lives in `odeyoh-core`. This crate wraps concrete engines
//! from existing runtimes instead of reimplementing inference:
//!
//! - `ParakeetEngine` (feature `parakeet`, default): NVIDIA Parakeet TDT 0.6B
//!   v3 int8 via `transcribe-rs`/ONNX Runtime.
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

#[cfg(feature = "parakeet")]
pub use parakeet::ParakeetEngine;

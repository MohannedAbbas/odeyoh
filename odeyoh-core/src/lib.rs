#![forbid(unsafe_code)]
//! Core types and contracts shared by all `odeyoh` crates.
//!
//! This crate deliberately contains no I/O, no async runtime and no model
//! dependencies. It defines the vocabulary the rest of the workspace speaks:
//! languages, canonical PCM audio, transcripts, ASR engines and text sinks.
//!
//! ```
//! use odeyoh_core::{Language, PcmAudio, Transcript, TranscriptionRequest};
//!
//! let audio = PcmAudio::new(16_000, vec![0.0; 160]).unwrap();
//! let request = TranscriptionRequest::new(audio, Language::English);
//! assert_eq!(request.language().code(), "en");
//!
//! let transcript = Transcript::new("hola", Some(Language::Spanish));
//! assert_eq!(transcript.into_text(), "hola");
//! ```

mod audio;
mod engine;
mod language;
mod sink;
mod transcript;

pub use audio::{AudioError, PcmAudio};
pub use engine::{AsrEngine, AsrError};
pub use language::{Language, ParseLanguageError};
pub use sink::{SinkError, TextSink};
pub use transcript::{Transcript, TranscriptionRequest};

#[cfg(feature = "test-util")]
pub mod testing;

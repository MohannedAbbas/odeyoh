use thiserror::Error;

use crate::{Language, Transcript, TranscriptionRequest};

/// A local speech-to-text engine.
///
/// The trait is synchronous because inference on a single utterance is a
/// CPU/GPU-bound operation. Async callers run it on a blocking worker.
pub trait AsrEngine: Send {
    /// Stable engine name used in diagnostics and CLI output.
    fn name(&self) -> &str;

    /// Transcribe one canonical utterance.
    fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError>;
}

/// Errors produced by ASR engines and engine adapters.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum AsrError {
    #[error("audio is empty")]
    EmptyAudio,

    #[error("language `{0}` is not supported by this engine")]
    UnsupportedLanguage(Language),

    #[error("model error: {0}")]
    Model(String),

    #[error("backend {engine} failed: {message}")]
    Backend { engine: String, message: String },
}

impl AsrError {
    /// Build a backend error without repeating the formatting at call sites.
    pub fn backend(engine: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Backend {
            engine: engine.into(),
            message: message.into(),
        }
    }
}

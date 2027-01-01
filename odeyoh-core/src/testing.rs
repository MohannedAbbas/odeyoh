//! Deterministic test doubles enabled by the `test-util` feature.

use std::collections::VecDeque;

use crate::{AsrEngine, AsrError, Language, Transcript, TranscriptionRequest};

/// An ASR engine that returns scripted results and records incoming requests.
///
/// This is a public helper behind the `test-util` feature so tests in
/// `odeyoh-asr`, `odeyoh-text` and downstream crates do not need to download a
/// model to exercise orchestration, cancellation and output handling.
#[derive(Debug)]
pub struct ScriptedAsrEngine {
    name: String,
    results: VecDeque<Result<Transcript, AsrError>>,
    repeating: Option<Transcript>,
    requests: Vec<TranscriptionRequest>,
}

impl ScriptedAsrEngine {
    /// Create an engine that returns each queued result once, in order.
    pub fn new(name: impl Into<String>, results: Vec<Result<Transcript, AsrError>>) -> Self {
        Self {
            name: name.into(),
            results: results.into(),
            repeating: None,
            requests: Vec::new(),
        }
    }

    /// Create an engine that returns the same transcript for every request.
    pub fn replying(text: impl Into<String>, language: Option<Language>) -> Self {
        Self {
            name: "scripted".to_owned(),
            results: VecDeque::new(),
            repeating: Some(Transcript::new(text, language)),
            requests: Vec::new(),
        }
    }

    /// Requests received so far, in call order.
    pub fn requests(&self) -> &[TranscriptionRequest] {
        &self.requests
    }

    /// Number of queued one-shot results that have not been consumed.
    pub fn remaining(&self) -> usize {
        self.results.len()
    }
}

impl AsrEngine for ScriptedAsrEngine {
    fn name(&self) -> &str {
        &self.name
    }

    fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
        self.requests.push(request.clone());

        if let Some(transcript) = &self.repeating {
            return Ok(transcript.clone());
        }

        self.results
            .pop_front()
            .unwrap_or_else(|| Err(AsrError::backend(&self.name, "script exhausted")))
    }
}

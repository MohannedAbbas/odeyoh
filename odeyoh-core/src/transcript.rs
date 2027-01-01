use crate::{Language, PcmAudio};

/// The text produced by an ASR engine for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    text: String,
    language: Option<Language>,
}

impl Transcript {
    pub fn new(text: impl Into<String>, language: Option<Language>) -> Self {
        Self {
            text: text.into(),
            language,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Language reported by the engine, when it can determine one.
    pub fn language(&self) -> Option<Language> {
        self.language
    }

    pub fn into_text(self) -> String {
        self.text
    }
}

/// Canonical input for an ASR engine: 16 kHz mono audio plus a language hint.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptionRequest {
    audio: PcmAudio,
    language: Language,
}

impl TranscriptionRequest {
    pub fn new(audio: PcmAudio, language: Language) -> Self {
        Self { audio, language }
    }

    pub fn audio(&self) -> &PcmAudio {
        &self.audio
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn into_parts(self) -> (PcmAudio, Language) {
        (self.audio, self.language)
    }
}

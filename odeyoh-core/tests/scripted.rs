#![cfg(feature = "test-util")]

use odeyoh_core::testing::ScriptedAsrEngine;
use odeyoh_core::{AsrEngine, AsrError, Language, PcmAudio, Transcript, TranscriptionRequest};

fn request(language: Language) -> TranscriptionRequest {
    TranscriptionRequest::new(PcmAudio::new(16_000, vec![0.0; 16]).unwrap(), language)
}

#[test]
fn scripted_engine_returns_results_in_order_and_records_requests() {
    let mut engine = ScriptedAsrEngine::new(
        "scripted",
        vec![
            Ok(Transcript::new("hello", Some(Language::English))),
            Err(AsrError::backend("scripted", "model unavailable")),
        ],
    );

    let first = engine.transcribe(&request(Language::English)).unwrap();
    assert_eq!(first.text(), "hello");

    let second = engine.transcribe(&request(Language::Spanish)).unwrap_err();
    assert_eq!(
        second,
        AsrError::Backend {
            engine: "scripted".into(),
            message: "model unavailable".into()
        }
    );

    assert_eq!(engine.name(), "scripted");
    assert_eq!(engine.remaining(), 0);
    assert_eq!(engine.requests().len(), 2);
    assert_eq!(engine.requests()[0].language(), Language::English);
    assert_eq!(engine.requests()[1].language(), Language::Spanish);
}

#[test]
fn scripted_engine_reports_exhaustion_as_a_backend_error() {
    let mut engine = ScriptedAsrEngine::new("scripted", vec![]);
    let error = engine.transcribe(&request(Language::English)).unwrap_err();
    assert_eq!(
        error,
        AsrError::Backend {
            engine: "scripted".into(),
            message: "script exhausted".into()
        }
    );
}

#[test]
fn replying_constructor_returns_the_same_transcript_every_time() {
    let mut engine = ScriptedAsrEngine::replying("hola", Some(Language::Spanish));
    let a = engine.transcribe(&request(Language::Spanish)).unwrap();
    let b = engine.transcribe(&request(Language::Spanish)).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.text(), "hola");
}

#![cfg(feature = "whisper")]

use std::path::PathBuf;

use odeyoh_asr::WhisperEngine;
use odeyoh_core::AsrError;

#[test]
fn loading_a_missing_whisper_model_file_returns_a_model_error() {
    let missing = PathBuf::from("/definitely/not/a/whisper/model.bin");
    let error = match WhisperEngine::load(&missing) {
        Ok(_) => panic!("loading a missing model file must fail"),
        Err(error) => error,
    };
    match error {
        AsrError::Model(message) => {
            assert!(message.contains("Whisper"), "{message}");
            assert!(message.contains("model.bin"), "{message}");
        }
        other => panic!("expected Model error, got {other:?}"),
    }
}

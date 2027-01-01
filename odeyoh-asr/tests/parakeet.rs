#![cfg(feature = "parakeet")]

use std::path::PathBuf;

use odeyoh_asr::ParakeetEngine;
use odeyoh_core::AsrError;

#[test]
fn loading_a_missing_parakeet_model_dir_returns_a_model_error() {
    let missing = PathBuf::from("/definitely/not/a/parakeet/model/dir");
    let error = match ParakeetEngine::load(&missing) {
        Ok(_) => panic!("loading a missing model directory must fail"),
        Err(error) => error,
    };
    match error {
        AsrError::Model(message) => {
            assert!(message.contains("Parakeet"), "{message}");
            assert!(message.contains("definitely"), "{message}");
        }
        other => panic!("expected Model error, got {other:?}"),
    }
}

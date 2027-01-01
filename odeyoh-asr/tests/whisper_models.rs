#![cfg(feature = "whisper")]

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use odeyoh_asr::WhisperEngine;
use odeyoh_audio::load_wav;
use odeyoh_core::{AsrEngine, Language, TranscriptionRequest};
use odeyoh_eval::{evaluate, normalize};
use serde::Deserialize;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
}

#[derive(Debug, Deserialize)]
struct Manifest {
    fixtures: Vec<Fixture>,
}

#[derive(Debug, Deserialize)]
struct Fixture {
    id: String,
    path: String,
    language: Language,
    transcript: String,
    key_terms: Vec<String>,
    max_wer: f64,
    max_cer: f64,
}

/// Real-model test for the feature-gated Whisper adapter. Run with:
/// `ODEYOH_WHISPER_MODEL=/path/to/ggml-large-v3-turbo-q5_0.bin \
///  cargo test -p odeyoh-asr --features whisper --test whisper_models -- --ignored --nocapture`
#[test]
#[ignore = "requires model: set ODEYOH_WHISPER_MODEL"]
fn whisper_meets_fixture_thresholds() {
    let model_path = std::env::var_os("ODEYOH_WHISPER_MODEL")
        .map(PathBuf::from)
        .expect("ODEYOH_WHISPER_MODEL must point to a whisper.cpp GGML model file");
    let mut engine = WhisperEngine::load(&model_path).expect("load Whisper model");

    let fixtures = fixtures_dir();
    let manifest: Manifest = toml::from_str(
        &fs::read_to_string(fixtures.join("manifest.toml")).expect("read fixtures/manifest.toml"),
    )
    .expect("parse fixtures/manifest.toml");

    for fixture in &manifest.fixtures {
        let audio = load_wav(fixtures.join(&fixture.path))
            .unwrap_or_else(|error| panic!("load {}: {error}", fixture.path));
        let request = TranscriptionRequest::new(audio, fixture.language);

        let started = Instant::now();
        let transcript = engine
            .transcribe(&request)
            .unwrap_or_else(|error| panic!("transcribe {}: {error}", fixture.id));
        let elapsed = started.elapsed();

        let metrics = evaluate(&fixture.transcript, transcript.text());
        let normalized_hypothesis = normalize(transcript.text());
        for term in &fixture.key_terms {
            assert!(
                normalized_hypothesis.contains(&normalize(term)),
                "{}: missing key term `{term}` in {:?}",
                fixture.id,
                transcript.text()
            );
        }

        println!(
            "{} (whisper): WER {:.4}, CER {:.4}, {:?} | {}",
            fixture.id,
            metrics.wer,
            metrics.cer,
            elapsed,
            transcript.text()
        );

        assert!(
            metrics.wer <= fixture.max_wer,
            "{}: WER {:.4} exceeds ceiling {:.4} (hypothesis: {:?})",
            fixture.id,
            metrics.wer,
            fixture.max_wer,
            transcript.text()
        );
        assert!(
            metrics.cer <= fixture.max_cer,
            "{}: CER {:.4} exceeds ceiling {:.4} (hypothesis: {:?})",
            fixture.id,
            metrics.cer,
            fixture.max_cer,
            transcript.text()
        );
    }
}

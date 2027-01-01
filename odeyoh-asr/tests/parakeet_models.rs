#![cfg(feature = "parakeet")]

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use odeyoh_asr::ParakeetEngine;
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

/// Real-model threshold test. Run with:
/// `ODEYOH_MODEL_CACHE=/path/to/models cargo test -p odeyoh-asr -- --ignored --nocapture`
///
/// The model directory is expected to be
/// `$ODEYOH_MODEL_CACHE/parakeet-tdt-0.6b-v3-int8/` and contain the int8 ONNX
/// files from `nvidia/parakeet-tdt-0.6b-v3`.
#[test]
#[ignore = "requires model: set ODEYOH_MODEL_CACHE"]
fn parakeet_meets_fixture_thresholds() {
    let cache = std::env::var_os("ODEYOH_MODEL_CACHE")
        .map(PathBuf::from)
        .expect("ODEYOH_MODEL_CACHE must point to the model cache");
    let model_dir = cache.join("parakeet-tdt-0.6b-v3-int8");
    let mut engine = ParakeetEngine::load(&model_dir).expect("load Parakeet model");

    let fixtures = fixtures_dir();
    let manifest: Manifest = toml::from_str(
        &fs::read_to_string(fixtures.join("manifest.toml")).expect("read fixtures/manifest.toml"),
    )
    .expect("parse fixtures/manifest.toml");

    assert!(!manifest.fixtures.is_empty());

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
            let normalized_term = normalize(term);
            assert!(
                normalized_hypothesis.contains(&normalized_term),
                "{}: missing key term `{term}` in {:?}",
                fixture.id,
                transcript.text()
            );
        }

        println!(
            "{}: WER {:.4}, CER {:.4}, {:?} | {}",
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

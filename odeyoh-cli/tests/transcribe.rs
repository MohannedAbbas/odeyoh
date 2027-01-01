use std::path::PathBuf;
use std::process::{Command, Output};

fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join(relative)
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_odeyoh"))
        .env_remove("ODEYOH_MODEL_DIR")
        .env_remove("ODEYOH_MODEL_CACHE")
        .env_remove("ODEYOH_WHISPER_MODEL")
        .env("XDG_CACHE_HOME", "/nonexistent-odeyoh-test-cache")
        .args(args)
        .output()
        .expect("run odeyoh binary")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout utf8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr utf8")
}

#[test]
fn transcribes_english_wav_with_fake_engine_and_spoken_punctuation() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "en",
        "--engine",
        "fake",
        "--fake-transcript",
        "hello comma world period",
        "--spoken-punctuation",
    ]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "hello, world.\n");
    assert_eq!(stderr(&output), "");
}

#[test]
fn transcribes_48k_spanish_wav_and_adds_spanish_openers() {
    let spanish = fixture("audio/es/lingualibre_buen_entendedor.wav");
    let output = run(&[
        "transcribe",
        spanish.to_str().unwrap(),
        "--lang",
        "es-MX",
        "--engine",
        "fake",
        "--fake-transcript",
        "hola mundo signo de interrogación",
        "--spoken-punctuation",
    ]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "¿hola mundo?\n");
}

#[test]
fn json_output_contains_text_language_engine_and_audio_metadata() {
    let spanish = fixture("audio/es/lingualibre_buen_entendedor.wav");
    let output = run(&[
        "transcribe",
        spanish.to_str().unwrap(),
        "--lang",
        "es-419",
        "--engine",
        "fake",
        "--fake-transcript",
        "El niño pidió piña.",
        "--json",
    ]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("valid JSON");

    assert_eq!(value["text"], "El niño pidió piña.");
    assert_eq!(value["language"], "es");
    assert_eq!(value["engine"], "fake");
    assert_eq!(value["audio"]["sample_rate"], 16_000);
    assert!(value["audio"]["samples"].as_u64().unwrap() > 0);
    let duration = value["audio"]["duration_secs"].as_f64().unwrap();
    assert!((duration - 2.8).abs() < 0.2, "duration {duration}");
}

#[test]
fn missing_wav_exits_nonzero_with_an_error_on_stderr() {
    let missing = fixture("audio/en/does-not-exist.wav");
    let output = run(&[
        "transcribe",
        missing.to_str().unwrap(),
        "--engine",
        "fake",
        "--fake-transcript",
        "irrelevant",
    ]);

    assert!(!output.status.success());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    let error = stderr(&output);
    assert!(error.starts_with("error:"), "{error}");
    assert!(error.contains("does-not-exist.wav"), "{error}");
}

#[test]
fn unsupported_language_is_a_usage_error() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "fr",
        "--engine",
        "fake",
        "--fake-transcript",
        "bonjour",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let error = stderr(&output);
    assert!(error.contains("unsupported language code `fr`"), "{error}");
}

#[test]
fn fake_engine_requires_a_fake_transcript() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "en",
        "--engine",
        "fake",
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("--fake-transcript"));
}

#[test]
fn parakeet_without_a_model_directory_explains_what_is_missing() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "en",
        "--engine",
        "parakeet",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("model"), "{error}");
    assert!(error.contains("--model"), "{error}");
}

#[cfg(not(feature = "whisper"))]
#[test]
fn whisper_engine_reports_the_build_feature_when_not_enabled() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "en",
        "--engine",
        "whisper",
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--features whisper"),
        "{}",
        stderr(&output)
    );
}

#[cfg(feature = "whisper")]
#[test]
fn whisper_engine_requires_a_model_file() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "en",
        "--engine",
        "whisper",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("--model <FILE>"), "{error}");
    assert!(error.contains("GGML"), "{error}");
}

#[cfg(feature = "whisper")]
#[test]
fn whisper_missing_model_file_reports_a_whisper_model_error() {
    let english = fixture("audio/en/jfk.wav");
    let output = run(&[
        "transcribe",
        english.to_str().unwrap(),
        "--lang",
        "en",
        "--engine",
        "whisper",
        "--model",
        "/definitely/not/whisper.bin",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("Whisper"), "{error}");
    assert!(error.contains("whisper.bin"), "{error}");
}

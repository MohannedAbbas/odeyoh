use std::path::PathBuf;
use std::process::{Command, Output};

use tempfile::TempDir;

fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join(relative)
}

fn run_with_cache(cache: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_odeyoh"))
        .env_remove("ODEYOH_MODEL_DIR")
        .env("ODEYOH_MODEL_CACHE", cache.path())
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
fn models_list_shows_missing_catalog_entry_with_license() {
    let cache = TempDir::new().unwrap();
    let output = run_with_cache(&cache, &["models", "list"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("parakeet-tdt-0.6b-v3-int8"), "{out}");
    assert!(out.contains("not installed"), "{out}");
    assert!(out.contains("CC-BY-4.0"), "{out}");
    assert!(out.contains("parakeet"), "{out}");
    assert!(out.contains("whisper-large-v3-turbo-q5_0"), "{out}");
    assert!(out.contains("alias=whisper"), "{out}");
    assert!(out.contains("MIT"), "{out}");
}

#[test]
fn models_path_whisper_prints_the_ggml_model_file() {
    let cache = TempDir::new().unwrap();
    let output = run_with_cache(&cache, &["models", "path", "whisper"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        format!(
            "{}\n",
            cache
                .path()
                .join("whisper-large-v3-turbo-q5_0")
                .join("ggml-large-v3-turbo-q5_0.bin")
                .display()
        )
    );
}

#[test]
fn models_path_prints_the_cache_target_for_the_alias() {
    let cache = TempDir::new().unwrap();
    let output = run_with_cache(&cache, &["models", "path", "parakeet"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        format!(
            "{}\n",
            cache.path().join("parakeet-tdt-0.6b-v3-int8").display()
        )
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn models_unknown_name_is_an_error_with_the_available_alias() {
    let cache = TempDir::new().unwrap();
    let output = run_with_cache(&cache, &["models", "install", "not-a-model"]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("unknown model"), "{error}");
    assert!(error.contains("parakeet"), "{error}");
    assert_eq!(stdout(&output), "");
}

#[test]
fn models_verify_missing_model_fails_with_not_installed() {
    let cache = TempDir::new().unwrap();
    let output = run_with_cache(&cache, &["models", "verify", "parakeet"]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("not installed"), "{error}");
    assert!(error.contains("parakeet-tdt-0.6b-v3-int8"), "{error}");
}

#[test]
fn auto_engine_explains_how_to_install_parakeet_when_cache_is_empty() {
    let cache = TempDir::new().unwrap();
    let english = fixture("audio/en/jfk.wav");
    let output = run_with_cache(
        &cache,
        &[
            "transcribe",
            english.to_str().unwrap(),
            "--lang",
            "en",
            "--engine",
            "auto",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("odeyoh models install parakeet"), "{error}");
    assert!(error.contains("--model"), "{error}");
}

#[cfg(feature = "whisper")]
#[test]
fn whisper_engine_explains_how_to_install_when_cache_is_empty() {
    let cache = TempDir::new().unwrap();
    let english = fixture("audio/en/jfk.wav");
    let output = run_with_cache(
        &cache,
        &[
            "transcribe",
            english.to_str().unwrap(),
            "--lang",
            "en",
            "--engine",
            "whisper",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("odeyoh models install whisper"), "{error}");
    assert!(error.contains("--model <FILE>"), "{error}");
}

#[test]
fn listen_auto_engine_uses_the_same_install_hint() {
    let cache = TempDir::new().unwrap();
    let output = run_with_cache(&cache, &["listen", "--lang", "en", "--once"]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("odeyoh models install parakeet"), "{error}");
}

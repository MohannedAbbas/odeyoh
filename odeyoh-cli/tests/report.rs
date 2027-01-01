use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use tempfile::TempDir;

fn fixture_manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join("manifest.toml")
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_odeyoh"))
        .env_remove("ODEYOH_MODEL_DIR")
        .env_remove("ODEYOH_MODEL_CACHE")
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

fn write_predictions(temp: &TempDir, json: &str) -> PathBuf {
    let path = temp.path().join("predictions.json");
    fs::write(&path, json).unwrap();
    path
}

const PASSING_PREDICTIONS: &str = r#"{
  "en_jfk": "And so, my fellow Americans, ask not what your country can do for you. Ask what you can do for your country.",
  "es_lingualibre_buen_entendedor": "A buen entendedor, pocas palabras bastan."
}"#;

#[test]
fn report_with_passing_predictions_exits_zero_and_prints_pass_lines() {
    let temp = TempDir::new().unwrap();
    let predictions = write_predictions(&temp, PASSING_PREDICTIONS);

    let output = run(&[
        "report",
        "--manifest",
        fixture_manifest().to_str().unwrap(),
        "--predictions",
        predictions.to_str().unwrap(),
    ]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "PASS en_jfk WER=0.0000 CER=0.0000\nPASS es_lingualibre_buen_entendedor WER=0.0000 CER=0.0000\n"
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn report_json_contains_metrics_and_passed_flag() {
    let temp = TempDir::new().unwrap();
    let predictions = write_predictions(&temp, PASSING_PREDICTIONS);

    let output = run(&[
        "report",
        "--manifest",
        fixture_manifest().to_str().unwrap(),
        "--predictions",
        predictions.to_str().unwrap(),
        "--json",
    ]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("valid JSON");

    assert_eq!(value["engine"], "predictions");
    assert_eq!(value["passed"], true);
    assert_eq!(value["results"].as_array().unwrap().len(), 2);
    assert_eq!(value["results"][0]["id"], "en_jfk");
    assert_eq!(value["results"][0]["language"], "en");
    assert_eq!(value["results"][0]["metrics"]["wer"], 0.0);
    assert_eq!(value["results"][1]["id"], "es_lingualibre_buen_entendedor");
    assert_eq!(value["results"][1]["language"], "es");
    assert_eq!(value["results"][1]["passed"], true);
}

#[test]
fn report_fails_when_wer_ceiling_or_key_terms_are_missed() {
    let temp = TempDir::new().unwrap();
    let predictions = write_predictions(
        &temp,
        r#"{
  "en_jfk": "And so, my fellow Americans, ask not what your country can do for you. Ask what you can do for your country.",
  "es_lingualibre_buen_entendedor": "A buen entendedor, otras cosas."
}"#,
    );

    let output = run(&[
        "report",
        "--manifest",
        fixture_manifest().to_str().unwrap(),
        "--predictions",
        predictions.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    let out = stdout(&output);
    assert!(out.contains("PASS en_jfk"), "{out}");
    assert!(out.contains("FAIL es_lingualibre_buen_entendedor"), "{out}");
    assert!(out.contains("WER=0.5000"), "{out}");
    assert!(out.contains("missing palabras"), "{out}");
    assert!(
        stderr(&output).contains("1 fixture(s) failed"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn report_json_marks_failures_and_lists_missing_terms() {
    let temp = TempDir::new().unwrap();
    let predictions = write_predictions(
        &temp,
        r#"{
  "en_jfk": "And so, my fellow Americans, ask not what your country can do for you. Ask what you can do for your country.",
  "es_lingualibre_buen_entendedor": "A buen entendedor, otras cosas."
}"#,
    );

    let output = run(&[
        "report",
        "--manifest",
        fixture_manifest().to_str().unwrap(),
        "--predictions",
        predictions.to_str().unwrap(),
        "--json",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("valid JSON");
    assert_eq!(value["passed"], false);
    let failed = &value["results"][1];
    assert_eq!(failed["id"], "es_lingualibre_buen_entendedor");
    assert_eq!(failed["passed"], false);
    assert_eq!(failed["missing_key_terms"][0], "palabras");
    assert!(failed["metrics"]["wer"].as_f64().unwrap() > 0.05);
}

#[test]
fn report_without_predictions_or_model_explains_the_choices() {
    let output = run(&["report", "--manifest", fixture_manifest().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("--model"), "{error}");
    assert!(error.contains("--predictions"), "{error}");
}

#[test]
fn report_rejects_predictions_missing_a_fixture_id() {
    let temp = TempDir::new().unwrap();
    let predictions = write_predictions(
        &temp,
        r#"{"en_jfk": "And so, my fellow Americans, ask not what your country can do for you. Ask what you can do for your country."}"#,
    );

    let output = run(&[
        "report",
        "--manifest",
        fixture_manifest().to_str().unwrap(),
        "--predictions",
        predictions.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("es_lingualibre_buen_entendedor"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn report_missing_manifest_is_a_runtime_error() {
    let temp = TempDir::new().unwrap();
    let predictions = write_predictions(&temp, PASSING_PREDICTIONS);

    let output = run(&[
        "report",
        "--manifest",
        "/definitely/not/manifest.toml",
        "--predictions",
        predictions.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("manifest.toml"),
        "{}",
        stderr(&output)
    );
}

use std::path::PathBuf;

use odeyoh_core::Language;
use odeyoh_eval::{FixtureManifest, ManifestError};

fn checked_in_manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join("manifest.toml")
}

#[test]
fn parses_the_checked_in_manifest() {
    let path = checked_in_manifest_path();
    let manifest = FixtureManifest::from_path(&path).expect("parse fixtures/manifest.toml");

    assert_eq!(manifest.version, 1);
    assert_eq!(manifest.fixtures.len(), 2);

    let english = &manifest.fixtures[0];
    assert_eq!(english.id, "en_jfk");
    assert_eq!(english.language, Language::English);
    assert_eq!(english.path, "audio/en/jfk.wav");
    assert!(english.max_wer <= 0.05);
    assert!(english.key_terms.contains(&"Americans".to_owned()));

    let spanish = &manifest.fixtures[1];
    assert_eq!(spanish.id, "es_lingualibre_buen_entendedor");
    assert_eq!(spanish.language, Language::Spanish);
    assert_eq!(spanish.path, "audio/es/lingualibre_buen_entendedor.wav");
    assert_eq!(spanish.license.as_deref(), Some("CC0-1.0"));

    // Paths are relative to the manifest, not the process working directory.
    let fixtures_dir = path.parent().unwrap();
    for fixture in &manifest.fixtures {
        assert!(
            fixtures_dir.join(&fixture.path).is_file(),
            "missing fixture file {}",
            fixture.path
        );
    }
}

#[test]
fn exact_transcript_passes_with_zero_errors() {
    let manifest = FixtureManifest::from_path(checked_in_manifest_path()).unwrap();
    for fixture in &manifest.fixtures {
        let verdict = fixture.evaluate(&fixture.transcript);
        assert!(verdict.passed, "{} should pass: {verdict:?}", fixture.id);
        assert_eq!(verdict.metrics.wer, 0.0);
        assert_eq!(verdict.metrics.cer, 0.0);
        assert!(verdict.missing_key_terms.is_empty());
    }
}

#[test]
fn missing_key_term_fails_even_with_a_good_wer() {
    let manifest = FixtureManifest::parse(
        r#"
version = 1

[[fixtures]]
id = "es_test"
path = "audio/es/test.wav"
language = "es"
transcript = "hola mundo"
key_terms = ["mundo", "niño"]
max_wer = 0.5
max_cer = 0.5
"#,
    )
    .unwrap();

    let fixture = &manifest.fixtures[0];
    let verdict = fixture.evaluate("hola amigo");
    assert!(!verdict.passed);
    assert_eq!(verdict.missing_key_terms, vec!["mundo", "niño"]);
}

#[test]
fn key_term_matching_ignores_case_and_punctuation_but_not_accents() {
    let manifest = FixtureManifest::parse(
        r#"
version = 1

[[fixtures]]
id = "es_test"
path = "audio/es/test.wav"
language = "es"
transcript = "El niño pidió piña."
key_terms = ["niño", "piña"]
max_wer = 1.0
max_cer = 1.0
"#,
    )
    .unwrap();

    let fixture = &manifest.fixtures[0];
    let verdict = fixture.evaluate("¡EL NIÑO PIDIÓ PIÑA!");
    assert!(verdict.passed, "{verdict:?}");
    assert!(verdict.missing_key_terms.is_empty());

    let verdict = fixture.evaluate("El nino pidio pina");
    assert!(!verdict.passed);
    assert_eq!(verdict.missing_key_terms, vec!["niño", "piña"]);
}

#[test]
fn over_ceiling_wer_or_cer_fails() {
    let manifest = FixtureManifest::parse(
        r#"
version = 1

[[fixtures]]
id = "en_test"
path = "audio/en/test.wav"
language = "en"
transcript = "hello world"
key_terms = []
max_wer = 0.1
max_cer = 0.1
"#,
    )
    .unwrap();

    let fixture = &manifest.fixtures[0];
    let verdict = fixture.evaluate("hello there");
    assert!(!verdict.passed);
    assert!(verdict.missing_key_terms.is_empty());
    assert!(verdict.metrics.wer > fixture.max_wer);
}

#[test]
fn rejects_duplicate_fixture_ids() {
    let error = FixtureManifest::parse(
        r#"
version = 1

[[fixtures]]
id = "dup"
path = "a.wav"
language = "en"
transcript = "a"
max_wer = 0.1
max_cer = 0.1

[[fixtures]]
id = "dup"
path = "b.wav"
language = "en"
transcript = "b"
max_wer = 0.1
max_cer = 0.1
"#,
    )
    .unwrap_err();

    assert!(matches!(error, ManifestError::DuplicateId(id) if id == "dup"));
}

#[test]
fn rejects_unsupported_manifest_versions() {
    let error = FixtureManifest::parse(
        r#"
version = 2
fixtures = []
"#,
    )
    .unwrap_err();

    assert!(matches!(error, ManifestError::UnsupportedVersion(2)));
}

#[test]
fn missing_manifest_file_reports_the_path() {
    let path = PathBuf::from("/definitely/not/a/manifest.toml");
    let error = FixtureManifest::from_path(&path).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("manifest.toml"), "{message}");
    assert!(message.contains("failed to read"), "{message}");
}

#[test]
fn parses_minimal_fixture_and_defaults_optional_fields() {
    let manifest = FixtureManifest::parse(
        r#"
version = 1

[[fixtures]]
id = "minimal"
path = "minimal.wav"
language = "en"
transcript = "hello"
max_wer = 0.0
max_cer = 0.0
"#,
    )
    .unwrap();

    let fixture = &manifest.fixtures[0];
    assert!(fixture.key_terms.is_empty());
    assert!(fixture.license.is_none());
    assert!(fixture.source.is_none());
    assert_eq!(fixture.language, Language::English);
    assert!(fixture.evaluate("hello").passed);
}

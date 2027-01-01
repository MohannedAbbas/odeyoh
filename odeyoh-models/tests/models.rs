use std::fs;
use std::io::Cursor;

use flate2::Compression;
use flate2::write::GzEncoder;
use odeyoh_models::{InstallPhase, ModelError, ModelFile, ModelSpec, ModelStore, find_model};
use sha2::{Digest, Sha256};
use tar::{Builder, EntryType, Header};
use tempfile::TempDir;

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn build_archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut builder = Builder::new(encoder);
    for (path, data) in entries {
        let mut header = Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(EntryType::Regular);
        if path.starts_with("../") {
            // `append_data` refuses `..`; write the raw name to model a hostile archive.
            header.as_gnu_mut().unwrap().name[..path.len()].copy_from_slice(path.as_bytes());
            header.set_cksum();
            builder.append(&header, *data).unwrap();
        } else {
            header.set_cksum();
            builder.append_data(&mut header, path, *data).unwrap();
        }
    }
    let encoder = builder.into_inner().unwrap();
    encoder.finish().unwrap()
}

fn build_archive_with_symlink(entries: &[(&str, &[u8])], link_path: &str, target: &str) -> Vec<u8> {
    let encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut builder = Builder::new(encoder);
    for (path, data) in entries {
        let mut header = Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(EntryType::Regular);
        header.set_cksum();
        builder.append_data(&mut header, path, *data).unwrap();
    }
    let mut header = Header::new_gnu();
    header.set_size(0);
    header.set_mode(0o777);
    header.set_entry_type(EntryType::Symlink);
    builder.append_link(&mut header, link_path, target).unwrap();
    let encoder = builder.into_inner().unwrap();
    encoder.finish().unwrap()
}

fn make_spec(id: &str, archive: &[u8], files: &[(&str, &[u8])]) -> ModelSpec {
    ModelSpec {
        id: id.to_owned(),
        name: "Test model".to_owned(),
        description: "Synthetic test model".to_owned(),
        archive_url: "https://example.invalid/test.tar.gz".to_owned(),
        archive_sha256: sha256_hex(archive),
        archive_size: archive.len() as u64,
        license: "CC0-1.0".to_owned(),
        source_url: "https://example.invalid/source".to_owned(),
        files: files
            .iter()
            .map(|(path, data)| ModelFile {
                path: (*path).to_owned(),
                sha256: sha256_hex(data),
                size: data.len() as u64,
            })
            .collect(),
    }
}

fn tiny_model() -> (TempDir, ModelSpec, Vec<u8>) {
    let entries: &[(&str, &[u8])] = &[
        ("tiny-model/weights.bin", b"weights-data"),
        ("tiny-model/vocab.txt", b"vocab-data"),
    ];
    let archive = build_archive(entries);
    let spec = make_spec(
        "tiny-model",
        &archive,
        &[
            ("weights.bin", b"weights-data"),
            ("vocab.txt", b"vocab-data"),
        ],
    );
    (TempDir::new().unwrap(), spec, archive)
}

#[test]
fn catalog_finds_parakeet_by_alias_and_full_id() {
    let by_alias = find_model("parakeet").unwrap();
    assert_eq!(by_alias.id, "parakeet-tdt-0.6b-v3-int8");
    assert_eq!(
        by_alias.archive_url,
        "https://blob.handy.computer/parakeet-v3-int8.tar.gz"
    );
    assert_eq!(by_alias.archive_size, 478_517_071);
    assert_eq!(
        by_alias.archive_sha256,
        "43d37191602727524a7d8c6da0eef11c4ba24320f5b4730f1a2497befc2efa77"
    );
    assert_eq!(by_alias.license, "CC-BY-4.0");
    assert_eq!(by_alias.files.len(), 5);

    let encoder = by_alias
        .files
        .iter()
        .find(|file| file.path == "encoder-model.int8.onnx")
        .unwrap();
    assert_eq!(encoder.size, 652_183_999);
    assert_eq!(
        encoder.sha256,
        "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09"
    );

    assert_eq!(find_model(&by_alias.id).unwrap(), by_alias);
    assert!(matches!(
        find_model("not-a-model"),
        Err(ModelError::UnknownModel(_))
    ));
}

#[test]
fn missing_model_reports_not_installed() {
    let cache = TempDir::new().unwrap();
    let store = ModelStore::new(cache.path());
    let spec = find_model("parakeet").unwrap();

    assert_eq!(store.installed_model_dir(&spec), None);
    assert!(matches!(
        store.verify(&spec),
        Err(ModelError::NotInstalled(_))
    ));
}

#[test]
fn install_extracts_verifies_and_is_idempotent() {
    let (cache, spec, archive) = tiny_model();
    let store = ModelStore::new(cache.path());
    let mut phases = Vec::new();

    let installed = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |progress| {
            phases.push(progress.phase)
        })
        .unwrap();

    assert_eq!(installed, cache.path().join("tiny-model"));
    assert_eq!(
        fs::read(installed.join("weights.bin")).unwrap(),
        b"weights-data"
    );
    assert_eq!(
        fs::read(installed.join("vocab.txt")).unwrap(),
        b"vocab-data"
    );
    assert!(phases.contains(&InstallPhase::VerifyingArchive));
    assert!(phases.contains(&InstallPhase::Extracting));
    assert!(phases.contains(&InstallPhase::VerifyingFiles));
    assert_eq!(store.installed_model_dir(&spec), Some(installed.clone()));
    store.verify(&spec).unwrap();

    let mut second_phases = Vec::new();
    let again = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |progress| {
            second_phases.push(progress.phase)
        })
        .unwrap();
    assert_eq!(again, installed);
    assert_eq!(second_phases, vec![InstallPhase::AlreadyInstalled]);
}

#[test]
fn verify_detects_tampered_files() {
    let (cache, spec, archive) = tiny_model();
    let store = ModelStore::new(cache.path());
    let installed = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |_| {})
        .unwrap();

    fs::write(installed.join("weights.bin"), b"tampered-dat").unwrap();
    let error = store.verify(&spec).unwrap_err();
    match error {
        ModelError::ChecksumMismatch { path, .. } => {
            assert!(path.ends_with("weights.bin"), "{}", path.display());
        }
        other => panic!("expected ChecksumMismatch, got {other:?}"),
    }
}

#[test]
fn install_rejects_an_archive_checksum_mismatch_without_leaving_a_target() {
    let (cache, mut spec, archive) = tiny_model();
    spec.archive_sha256 = sha256_hex(b"different archive");
    let store = ModelStore::new(cache.path());

    let error = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |_| {})
        .unwrap_err();

    assert!(matches!(error, ModelError::ArchiveChecksumMismatch { .. }));
    assert!(!cache.path().join("tiny-model").exists());
}

#[test]
fn install_fails_cleanly_when_an_expected_file_is_missing() {
    let (cache, mut spec, archive) = tiny_model();
    spec.files.push(ModelFile {
        path: "missing.bin".to_owned(),
        sha256: sha256_hex(b"missing"),
        size: 7,
    });
    let store = ModelStore::new(cache.path());

    let error = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |_| {})
        .unwrap_err();

    assert!(
        matches!(
            error,
            ModelError::MissingFile { .. } | ModelError::NotInstalled(_)
        ),
        "unexpected error: {error:?}"
    );
    assert!(!cache.path().join("tiny-model").exists());
}

#[test]
fn install_rejects_path_traversal_entries() {
    let outer = TempDir::new().unwrap();
    let cache_root = outer.path().join("cache");
    let entries: &[(&str, &[u8])] = &[
        ("../evil.txt", b"evil"),
        ("tiny-model/weights.bin", b"weights-data"),
    ];
    let archive = build_archive(entries);
    let spec = make_spec("tiny-model", &archive, &[("weights.bin", b"weights-data")]);
    let store = ModelStore::new(&cache_root);

    let error = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |_| {})
        .unwrap_err();

    assert!(matches!(error, ModelError::UnsafeArchive(_)), "{error:?}");
    assert!(!outer.path().join("evil.txt").exists());
    assert!(!cache_root.join("tiny-model").exists());
}

#[test]
fn install_rejects_symlink_entries() {
    let outer = TempDir::new().unwrap();
    let cache_root = outer.path().join("cache");
    let entries: &[(&str, &[u8])] = &[("tiny-model/weights.bin", b"weights-data")];
    let archive = build_archive_with_symlink(entries, "tiny-model/link", "/etc/passwd");
    let spec = make_spec("tiny-model", &archive, &[("weights.bin", b"weights-data")]);
    let store = ModelStore::new(&cache_root);

    let error = store
        .install_from_reader(&spec, Cursor::new(&archive), &mut |_| {})
        .unwrap_err();

    assert!(matches!(error, ModelError::UnsafeArchive(_)), "{error:?}");
    assert!(!cache_root.join("tiny-model").exists());
}

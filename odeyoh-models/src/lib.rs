#![forbid(unsafe_code)]
//! Model catalog, checksum verification, cache layout and installer for
//! `odeyoh`.
//!
//! The first catalog contains NVIDIA Parakeet TDT 0.6B v3 int8 (ONNX). Model
//! weights are not bundled; they are downloaded once from a pinned URL,
//! verified against a pinned SHA-256 and only then moved into the cache.
//!
//! ```no_run
//! use odeyoh_models::{ModelStore, find_model};
//!
//! let store = ModelStore::from_env()?;
//! let spec = find_model("parakeet")?;
//! let model_dir = store.install(&spec, &mut |_| {})?;
//! println!("installed at {}", model_dir.display());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar::Archive;
use tempfile::Builder;
use thiserror::Error;

/// Short alias accepted by the CLI and [`find_model`].
pub const PARAKEET_ALIAS: &str = "parakeet";
/// Full catalog id for the Parakeet model directory.
pub const PARAKEET_V3_INT8_ID: &str = "parakeet-tdt-0.6b-v3-int8";
/// Short alias for the Whisper model.
pub const WHISPER_ALIAS: &str = "whisper";
/// Full catalog id for the Whisper GGML model.
pub const WHISPER_V3_TURBO_Q5_0_ID: &str = "whisper-large-v3-turbo-q5_0";

/// One file inside an installed model directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    /// Path relative to the model directory.
    pub path: String,
    /// Pinned lowercase hex SHA-256.
    pub sha256: String,
    /// Expected size in bytes.
    pub size: u64,
}

/// How the downloaded artifact is laid out on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelLayout {
    /// A tar.gz archive whose entries live under a top-level `<model-id>/` directory.
    Archive,
    /// A single downloaded file stored as `<cache>/<model-id>/<file>`.
    SingleFile { file: String },
}

/// A curated, checksum-pinned model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub description: String,
    pub archive_url: String,
    pub archive_sha256: String,
    pub archive_size: u64,
    pub license: String,
    pub source_url: String,
    pub layout: ModelLayout,
    pub files: Vec<ModelFile>,
}

impl ModelSpec {
    /// Total size of the verified model files on disk.
    pub fn installed_size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    /// Path passed to the engine (`--model`). Archive-based models use the
    /// model directory; single-file models use the file inside it.
    pub fn artifact_path(&self, model_dir: &Path) -> PathBuf {
        match &self.layout {
            ModelLayout::Archive => model_dir.to_path_buf(),
            ModelLayout::SingleFile { file } => model_dir.join(file),
        }
    }

    /// Short CLI alias, if the model has one.
    pub fn alias(&self) -> Option<&'static str> {
        match self.id.as_str() {
            PARAKEET_V3_INT8_ID => Some(PARAKEET_ALIAS),
            WHISPER_V3_TURBO_Q5_0_ID => Some(WHISPER_ALIAS),
            _ => None,
        }
    }

    /// NVIDIA Parakeet TDT 0.6B v3 int8 ONNX export.
    pub fn parakeet_v3_int8() -> Self {
        Self {
            id: PARAKEET_V3_INT8_ID.to_owned(),
            name: "Parakeet TDT 0.6B v3 (int8 ONNX)".to_owned(),
            description: "Fast multilingual CPU ASR model (25 European languages; English and Spanish first in odeyoh)."
                .to_owned(),
            archive_url: "https://blob.handy.computer/parakeet-v3-int8.tar.gz".to_owned(),
            archive_sha256: "43d37191602727524a7d8c6da0eef11c4ba24320f5b4730f1a2497befc2efa77"
                .to_owned(),
            archive_size: 478_517_071,
            license: "CC-BY-4.0".to_owned(),
            source_url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3".to_owned(),
            layout: ModelLayout::Archive,
            files: vec![
                ModelFile {
                    path: "encoder-model.int8.onnx".to_owned(),
                    sha256: "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09"
                        .to_owned(),
                    size: 652_183_999,
                },
                ModelFile {
                    path: "decoder_joint-model.int8.onnx".to_owned(),
                    sha256: "eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70"
                        .to_owned(),
                    size: 18_202_004,
                },
                ModelFile {
                    path: "nemo128.onnx".to_owned(),
                    sha256: "a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f"
                        .to_owned(),
                    size: 139_764,
                },
                ModelFile {
                    path: "vocab.txt".to_owned(),
                    sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"
                        .to_owned(),
                    size: 93_939,
                },
                ModelFile {
                    path: "config.json".to_owned(),
                    sha256: "666903c76b9798caf2c210afd4f6cd60b08a8dbf9800ec8d7a3bc0d2148ac466"
                        .to_owned(),
                    size: 97,
                },
            ],
        }
    }

    /// Whisper large-v3-turbo q5_0 GGML model for the optional `whisper` engine.
    pub fn whisper_v3_turbo_q5_0() -> Self {
        let file = "ggml-large-v3-turbo-q5_0.bin".to_owned();
        Self {
            id: WHISPER_V3_TURBO_Q5_0_ID.to_owned(),
            name: "Whisper large-v3-turbo (q5_0 GGML)".to_owned(),
            description: "Multilingual Whisper turbo model for the optional feature-gated whisper engine."
                .to_owned(),
            archive_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin"
                .to_owned(),
            archive_sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2"
                .to_owned(),
            archive_size: 574_041_195,
            license: "MIT".to_owned(),
            source_url: "https://huggingface.co/ggerganov/whisper.cpp".to_owned(),
            layout: ModelLayout::SingleFile { file: file.clone() },
            files: vec![ModelFile {
                path: file,
                sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2"
                    .to_owned(),
                size: 574_041_195,
            }],
        }
    }
}

/// All curated models.
pub fn catalog() -> Vec<ModelSpec> {
    vec![
        ModelSpec::parakeet_v3_int8(),
        ModelSpec::whisper_v3_turbo_q5_0(),
    ]
}

/// Find a model by full id or short alias (`parakeet`, `whisper`).
pub fn find_model(id: &str) -> Result<ModelSpec, ModelError> {
    let wanted = match id {
        PARAKEET_ALIAS => PARAKEET_V3_INT8_ID,
        WHISPER_ALIAS => WHISPER_V3_TURBO_Q5_0_ID,
        other => other,
    };
    catalog()
        .into_iter()
        .find(|spec| spec.id == wanted)
        .ok_or_else(|| ModelError::UnknownModel(id.to_owned()))
}

/// Phase reported by [`ModelStore::install`] and
/// [`ModelStore::install_from_reader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallPhase {
    AlreadyInstalled,
    Downloading,
    VerifyingArchive,
    Extracting,
    VerifyingFiles,
}

/// Progress callback payload during installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallProgress {
    pub phase: InstallPhase,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Cache directory that holds one subdirectory per model id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelStore {
    root: PathBuf,
}

impl ModelStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resolve the cache root from the environment:
    /// `ODEYOH_MODEL_CACHE`, then `$XDG_CACHE_HOME/odeyoh/models`, then
    /// `$HOME/.cache/odeyoh/models`.
    pub fn default_root() -> Result<PathBuf, ModelError> {
        Self::root_from(|key| env::var_os(key))
    }

    /// Construct a store from the environment cache root.
    pub fn from_env() -> Result<Self, ModelError> {
        Ok(Self::new(Self::default_root()?))
    }

    fn root_from<F>(lookup: F) -> Result<PathBuf, ModelError>
    where
        F: Fn(&str) -> Option<OsString>,
    {
        if let Some(cache) = lookup("ODEYOH_MODEL_CACHE").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(cache));
        }
        if let Some(xdg) = lookup("XDG_CACHE_HOME").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(xdg).join("odeyoh").join("models"));
        }
        let home = lookup("HOME")
            .filter(|value| !value.is_empty())
            .ok_or(ModelError::NoCacheDir)?;
        Ok(PathBuf::from(home)
            .join(".cache")
            .join("odeyoh")
            .join("models"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Target directory for a model, whether or not it is installed.
    pub fn model_dir(&self, spec: &ModelSpec) -> PathBuf {
        self.root.join(&spec.id)
    }

    /// Fast presence check: every expected file exists. Use [`Self::verify`]
    /// to validate sizes and checksums.
    pub fn installed_model_dir(&self, spec: &ModelSpec) -> Option<PathBuf> {
        let dir = self.model_dir(spec);
        if spec.files.iter().all(|file| dir.join(&file.path).is_file()) {
            Some(dir)
        } else {
            None
        }
    }

    /// Verify presence, size and SHA-256 of every model file.
    pub fn verify(&self, spec: &ModelSpec) -> Result<(), ModelError> {
        verify_dir(&self.model_dir(spec), spec)
    }

    /// Download, verify and atomically install a model. If it is already
    /// installed and verified, no network request is made.
    pub fn install(
        &self,
        spec: &ModelSpec,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<PathBuf, ModelError> {
        if self.verify(spec).is_ok() {
            progress(InstallProgress {
                phase: InstallPhase::AlreadyInstalled,
                bytes_done: spec.archive_size,
                bytes_total: spec.archive_size,
            });
            return Ok(self.model_dir(spec));
        }

        fs::create_dir_all(&self.root)?;
        let mut temp = Builder::new()
            .prefix(".download-")
            .tempfile_in(&self.root)?;

        let mut response =
            ureq::get(&spec.archive_url)
                .call()
                .map_err(|error| ModelError::Download {
                    url: spec.archive_url.clone(),
                    message: error.to_string(),
                })?;
        let mut reader = response.body_mut().as_reader();

        progress(InstallProgress {
            phase: InstallPhase::Downloading,
            bytes_done: 0,
            bytes_total: spec.archive_size,
        });
        let (actual_sha, bytes) = copy_and_hash(&mut reader, temp.as_file_mut(), |done| {
            progress(InstallProgress {
                phase: InstallPhase::Downloading,
                bytes_done: done,
                bytes_total: spec.archive_size,
            });
        })?;

        progress(InstallProgress {
            phase: InstallPhase::VerifyingArchive,
            bytes_done: bytes,
            bytes_total: bytes,
        });
        if !actual_sha.eq_ignore_ascii_case(&spec.archive_sha256) {
            return Err(ModelError::ArchiveChecksumMismatch {
                expected: spec.archive_sha256.clone(),
                actual: actual_sha,
            });
        }

        self.extract_and_install(spec, temp.path(), progress)
    }

    /// Install from an archive already in memory or on disk. Used by local
    /// mirrors, tests and offline installs; the same archive and file
    /// checksums are enforced.
    pub fn install_from_reader<R: Read>(
        &self,
        spec: &ModelSpec,
        mut reader: R,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<PathBuf, ModelError> {
        if self.verify(spec).is_ok() {
            progress(InstallProgress {
                phase: InstallPhase::AlreadyInstalled,
                bytes_done: spec.archive_size,
                bytes_total: spec.archive_size,
            });
            return Ok(self.model_dir(spec));
        }

        fs::create_dir_all(&self.root)?;
        let mut temp = Builder::new().prefix(".archive-").tempfile_in(&self.root)?;

        progress(InstallProgress {
            phase: InstallPhase::VerifyingArchive,
            bytes_done: 0,
            bytes_total: spec.archive_size,
        });
        let (actual_sha, bytes) = copy_and_hash(&mut reader, temp.as_file_mut(), |_| {})?;
        progress(InstallProgress {
            phase: InstallPhase::VerifyingArchive,
            bytes_done: bytes,
            bytes_total: bytes,
        });
        if !actual_sha.eq_ignore_ascii_case(&spec.archive_sha256) {
            return Err(ModelError::ArchiveChecksumMismatch {
                expected: spec.archive_sha256.clone(),
                actual: actual_sha,
            });
        }

        self.extract_and_install(spec, temp.path(), progress)
    }

    fn extract_and_install(
        &self,
        spec: &ModelSpec,
        archive_path: &Path,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<PathBuf, ModelError> {
        progress(InstallProgress {
            phase: InstallPhase::Extracting,
            bytes_done: 0,
            bytes_total: spec.archive_size,
        });

        let staging = Builder::new().prefix(".staging-").tempdir_in(&self.root)?;
        let staged_model = staging.path().join(&spec.id);

        match &spec.layout {
            ModelLayout::Archive => {
                let file = fs::File::open(archive_path)?;
                let decoder = GzDecoder::new(file);
                let mut archive = Archive::new(decoder);

                for entry in archive.entries().map_err(archive_error)? {
                    let mut entry = entry.map_err(archive_error)?;
                    let entry_type = entry.header().entry_type();
                    if !(entry_type.is_file() || entry_type.is_dir()) {
                        return Err(ModelError::UnsafeArchive(format!(
                            "unsupported tar entry type {entry_type:?}"
                        )));
                    }

                    let path = entry.path().map_err(archive_error)?.into_owned();
                    if !is_safe_relative(&path) {
                        return Err(ModelError::UnsafeArchive(format!(
                            "unsafe archive path `{}`",
                            path.display()
                        )));
                    }

                    let destination = staging.path().join(&path);
                    if entry_type.is_dir() {
                        fs::create_dir_all(&destination)?;
                    } else {
                        if let Some(parent) = destination.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        entry.unpack(&destination).map_err(archive_error)?;
                    }
                }
            }
            ModelLayout::SingleFile { file } => {
                let relative = Path::new(file);
                if !is_safe_relative(relative) {
                    return Err(ModelError::UnsafeArchive(format!(
                        "unsafe model file path `{file}`"
                    )));
                }
                fs::create_dir_all(&staged_model)?;
                let destination = staged_model.join(relative);
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)?;
                }
                // The verified download already lives inside the cache root, so
                // a rename into staging is atomic; fall back to a copy if the
                // temporary location is on another filesystem.
                if fs::rename(archive_path, &destination).is_err() {
                    fs::copy(archive_path, &destination)?;
                }
            }
        }
        progress(InstallProgress {
            phase: InstallPhase::VerifyingFiles,
            bytes_done: 0,
            bytes_total: spec.installed_size(),
        });
        verify_dir(&staged_model, spec)?;

        let target = self.model_dir(spec);
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(&staged_model, &target)?;

        progress(InstallProgress {
            phase: InstallPhase::VerifyingFiles,
            bytes_done: spec.installed_size(),
            bytes_total: spec.installed_size(),
        });
        Ok(target)
    }
}

fn copy_and_hash<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    mut on_progress: impl FnMut(u64),
) -> Result<(String, u64), ModelError> {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;

    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        writer.write_all(&buffer[..read])?;
        total += read as u64;
        on_progress(total);
    }
    writer.flush()?;

    Ok((format!("{:x}", hasher.finalize()), total))
}

fn verify_dir(dir: &Path, spec: &ModelSpec) -> Result<(), ModelError> {
    if !dir.is_dir() {
        return Err(ModelError::NotInstalled(dir.to_path_buf()));
    }

    for file in &spec.files {
        let path = dir.join(&file.path);
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ModelError::MissingFile(path));
            }
            Err(error) => return Err(ModelError::Io(error)),
        };
        if !metadata.is_file() {
            return Err(ModelError::MissingFile(path));
        }
        if metadata.len() != file.size {
            return Err(ModelError::SizeMismatch {
                path,
                expected: file.size,
                actual: metadata.len(),
            });
        }
        let actual = sha256_file(&path)?;
        if !actual.eq_ignore_ascii_case(&file.sha256) {
            return Err(ModelError::ChecksumMismatch {
                path,
                expected: file.sha256.clone(),
                actual,
            });
        }
    }

    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, ModelError> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn is_safe_relative(path: &Path) -> bool {
    let mut has_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    has_normal
}

fn archive_error(error: impl std::fmt::Display) -> ModelError {
    ModelError::Archive(error.to_string())
}

/// Errors returned by the model catalog, cache and installer.
#[derive(Debug, Error)]
pub enum ModelError {
    #[error("unknown model `{0}`; available: `parakeet` ({PARAKEET_V3_INT8_ID})")]
    UnknownModel(String),

    #[error(
        "could not determine model cache directory: set ODEYOH_MODEL_CACHE, XDG_CACHE_HOME or HOME"
    )]
    NoCacheDir,

    #[error("model is not installed at `{}`", .0.display())]
    NotInstalled(PathBuf),

    #[error("model file is missing: `{}`", .0.display())]
    MissingFile(PathBuf),

    #[error("size mismatch for `{path}`: expected {expected} bytes, got {actual}", path = .path.display())]
    SizeMismatch {
        path: PathBuf,
        expected: u64,
        actual: u64,
    },

    #[error("checksum mismatch for `{path}`: expected {expected}, got {actual}", path = .path.display())]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        actual: String,
    },

    #[error("archive checksum mismatch: expected {expected}, got {actual}")]
    ArchiveChecksumMismatch { expected: String, actual: String },

    #[error("download failed for `{url}`: {message}")]
    Download { url: String, message: String },

    #[error("invalid model archive: {0}")]
    Archive(String),

    #[error("unsafe model archive: {0}")]
    UnsafeArchive(String),

    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(
        values: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<OsString> {
        move |key| {
            values
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn default_root_prefers_model_cache_then_xdg_then_home() {
        assert_eq!(
            ModelStore::root_from(lookup(&[
                ("ODEYOH_MODEL_CACHE", "/custom/models"),
                ("XDG_CACHE_HOME", "/xdg"),
                ("HOME", "/home/user"),
            ]))
            .unwrap(),
            PathBuf::from("/custom/models")
        );

        assert_eq!(
            ModelStore::root_from(lookup(&[
                ("XDG_CACHE_HOME", "/xdg"),
                ("HOME", "/home/user"),
            ]))
            .unwrap(),
            PathBuf::from("/xdg/odeyoh/models")
        );

        assert_eq!(
            ModelStore::root_from(lookup(&[("HOME", "/home/user")])).unwrap(),
            PathBuf::from("/home/user/.cache/odeyoh/models")
        );

        assert!(matches!(
            ModelStore::root_from(lookup(&[])),
            Err(ModelError::NoCacheDir)
        ));
    }

    #[test]
    fn safe_relative_rejects_parent_and_absolute_paths() {
        assert!(is_safe_relative(Path::new("model/weights.bin")));
        assert!(is_safe_relative(Path::new("./model/weights.bin")));
        assert!(!is_safe_relative(Path::new("../evil.txt")));
        assert!(!is_safe_relative(Path::new("/etc/passwd")));
        assert!(!is_safe_relative(Path::new(".")));
    }

    #[test]
    fn copy_and_hash_writes_all_bytes_and_reports_the_sha256() {
        let mut input = std::io::Cursor::new(b"hello");
        let mut output = Vec::new();
        let mut seen_progress = Vec::new();
        let (sha, bytes) =
            copy_and_hash(&mut input, &mut output, |done| seen_progress.push(done)).unwrap();

        assert_eq!(
            sha,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(bytes, 5);
        assert_eq!(output, b"hello");
        assert_eq!(seen_progress, vec![5]);
    }

    #[test]
    fn sha256_file_hashes_disk_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.bin");
        fs::write(&path, b"hello").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}

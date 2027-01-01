use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use odeyoh_core::Language;
use serde::Deserialize;
use thiserror::Error;

use crate::{Metrics, evaluate, normalize};

/// Supported manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;

/// A checked-in fixture manifest (`fixtures/manifest.toml`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FixtureManifest {
    pub version: u32,
    pub fixtures: Vec<Fixture>,
}

/// One measured WAV fixture with its reference transcript and ceilings.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Fixture {
    pub id: String,
    pub path: String,
    pub language: Language,
    pub transcript: String,
    #[serde(default)]
    pub key_terms: Vec<String>,
    pub max_wer: f64,
    pub max_cer: f64,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub attribution: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// The result of checking one hypothesis against a fixture.
#[derive(Debug, Clone, PartialEq)]
pub struct FixtureVerdict {
    pub metrics: Metrics,
    pub missing_key_terms: Vec<String>,
    pub passed: bool,
}

impl FixtureManifest {
    /// Parse a manifest from TOML text and validate its structural invariants.
    pub fn parse(source: &str) -> Result<Self, ManifestError> {
        let manifest: Self = toml::from_str(source)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Read and parse a manifest file. Paths inside the manifest are relative
    /// to the manifest's parent directory; resolving them is the caller's job.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ManifestError> {
        let path = path.as_ref();
        let source = fs::read_to_string(path).map_err(|source| ManifestError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&source)
    }

    /// Resolve a fixture's WAV path relative to the directory containing the
    /// manifest.
    pub fn resolve_path(
        &self,
        manifest_path: impl AsRef<Path>,
        fixture: &Fixture,
    ) -> std::path::PathBuf {
        manifest_path
            .as_ref()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(&fixture.path)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        if self.version != MANIFEST_VERSION {
            return Err(ManifestError::UnsupportedVersion(self.version));
        }

        let mut seen = HashSet::new();
        for fixture in &self.fixtures {
            if !seen.insert(fixture.id.as_str()) {
                return Err(ManifestError::DuplicateId(fixture.id.clone()));
            }
        }
        Ok(())
    }
}

impl FromStr for FixtureManifest {
    type Err = ManifestError;

    fn from_str(source: &str) -> Result<Self, Self::Err> {
        Self::parse(source)
    }
}

impl Fixture {
    /// Evaluate a hypothesis against the reference transcript, WER/CER
    /// ceilings and required key terms.
    pub fn evaluate(&self, hypothesis: &str) -> FixtureVerdict {
        let metrics = evaluate(&self.transcript, hypothesis);
        let normalized_hypothesis = normalize(hypothesis);
        let hypothesis_words: Vec<&str> = normalized_hypothesis.split_whitespace().collect();

        let missing_key_terms = self
            .key_terms
            .iter()
            .filter(|term| {
                let normalized_term = normalize(term);
                let term_words: Vec<&str> = normalized_term.split_whitespace().collect();
                if term_words.is_empty() {
                    return false;
                }
                !hypothesis_words
                    .windows(term_words.len())
                    .any(|window| window == term_words.as_slice())
            })
            .cloned()
            .collect::<Vec<_>>();

        let passed = missing_key_terms.is_empty()
            && metrics.wer <= self.max_wer
            && metrics.cer <= self.max_cer;

        FixtureVerdict {
            metrics,
            missing_key_terms,
            passed,
        }
    }
}

/// Errors returned while reading or validating a fixture manifest.
#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("failed to read manifest `{path}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid manifest TOML: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("unsupported manifest version {0}; expected {MANIFEST_VERSION}")]
    UnsupportedVersion(u32),

    #[error("duplicate fixture id `{0}`")]
    DuplicateId(String),
}

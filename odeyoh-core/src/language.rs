use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Languages supported by the core in the first milestone.
///
/// The enum is intentionally small. New languages are added only after the
/// English/Spanish pipeline has a baseline and evaluation fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "es")]
    Spanish,
}

impl Language {
    /// The short ISO 639-1 code used in CLI flags, manifests and JSON output.
    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
        }
    }

    /// Parse `en`, `es`, or a region-qualified variant such as `en-US` / `es_419`.
    ///
    /// The region is accepted for user convenience but currently discarded;
    /// locale-specific formatting will be added separately.
    pub fn parse_code(input: &str) -> Result<Self, ParseLanguageError> {
        let primary = input
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();

        match primary.as_str() {
            "en" => Ok(Self::English),
            "es" => Ok(Self::Spanish),
            _ => Err(ParseLanguageError::new(input)),
        }
    }
}

impl FromStr for Language {
    type Err = ParseLanguageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_code(s)
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Error returned when a language code is not one of the supported languages.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unsupported language code `{input}`; expected `en` or `es` (region suffixes allowed)")]
pub struct ParseLanguageError {
    input: String,
}

impl ParseLanguageError {
    fn new(input: &str) -> Self {
        Self {
            input: input.to_owned(),
        }
    }

    /// The rejected input as provided by the caller.
    pub fn input(&self) -> &str {
        &self.input
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_code_trims_and_ignores_region_suffixes() {
        assert_eq!(Language::parse_code("  EN-us  "), Ok(Language::English));
        assert_eq!(Language::parse_code("es_419"), Ok(Language::Spanish));
        assert_eq!(Language::parse_code("ES"), Ok(Language::Spanish));
    }

    #[test]
    fn parse_code_rejects_empty_unknown_and_region_only_inputs() {
        for input in ["", "   ", "-US", "_419", "fr", "english"] {
            assert!(
                matches!(Language::parse_code(input), Err(ParseLanguageError { .. })),
                "expected `{input}` to be rejected"
            );
        }
    }

    #[test]
    fn display_uses_the_short_code() {
        assert_eq!(Language::English.to_string(), "en");
        assert_eq!(Language::Spanish.to_string(), "es");
    }
}

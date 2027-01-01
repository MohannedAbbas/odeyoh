#![forbid(unsafe_code)]
//! Word-error-rate and character-error-rate helpers for evaluating `odeyoh`
//! against checked-in WAV fixtures and real ASR models.
//!
//! Normalization is intentionally simple and deterministic: lowercase, keep
//! letters/digits (including accents), turn all other characters into spaces,
//! and collapse whitespace. Case and punctuation differences therefore do not
//! count as recognition errors, while accents and `ñ` do.
//!
//! ```
//! use odeyoh_eval::{evaluate, word_error_rate};
//!
//! assert_eq!(word_error_rate("Hello, world!", "hello world"), 0.0);
//! assert_eq!(word_error_rate("hola mundo", "hola munda"), 0.5);
//!
//! let metrics = evaluate("uno dos tres", "uno tres");
//! assert_eq!(metrics.reference_words, 3);
//! assert!((metrics.wer - 1.0 / 3.0).abs() < 1e-12);
//! ```

use serde::Serialize;
use unicode_segmentation::UnicodeSegmentation;

mod manifest;

pub use manifest::{Fixture, FixtureManifest, FixtureVerdict, MANIFEST_VERSION, ManifestError};

/// Metrics for one reference/hypothesis pair.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Metrics {
    /// Word error rate: word edit distance / reference word count.
    pub wer: f64,
    /// Character (grapheme) error rate: grapheme edit distance / reference grapheme count.
    pub cer: f64,
    pub reference_words: usize,
    pub hypothesis_words: usize,
    pub reference_characters: usize,
    pub hypothesis_characters: usize,
}

/// Normalize text before computing error rates.
pub fn normalize(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut pending_space = false;

    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if pending_space && !output.is_empty() {
                output.push(' ');
            }
            pending_space = false;
            output.extend(ch.to_lowercase());
        } else {
            pending_space = !output.is_empty();
        }
    }

    output
}

/// Word error rate after normalization.
///
/// Both sides empty returns `0.0`; an empty reference with a non-empty
/// hypothesis (or the reverse) returns `1.0`.
pub fn word_error_rate(reference: &str, hypothesis: &str) -> f64 {
    let reference = normalize(reference);
    let hypothesis = normalize(hypothesis);
    let reference_words: Vec<&str> = reference.split_whitespace().collect();
    let hypothesis_words: Vec<&str> = hypothesis.split_whitespace().collect();

    error_rate(&reference_words, &hypothesis_words)
}

/// Grapheme-level character error rate after normalization.
pub fn character_error_rate(reference: &str, hypothesis: &str) -> f64 {
    let reference = normalize(reference);
    let hypothesis = normalize(hypothesis);
    let reference_chars: Vec<&str> = reference.graphemes(true).collect();
    let hypothesis_chars: Vec<&str> = hypothesis.graphemes(true).collect();

    error_rate(&reference_chars, &hypothesis_chars)
}

/// Compute WER, CER and the underlying counts in one pass.
pub fn evaluate(reference: &str, hypothesis: &str) -> Metrics {
    let normalized_reference = normalize(reference);
    let normalized_hypothesis = normalize(hypothesis);

    let reference_words: Vec<&str> = normalized_reference.split_whitespace().collect();
    let hypothesis_words: Vec<&str> = normalized_hypothesis.split_whitespace().collect();
    let reference_chars: Vec<&str> = normalized_reference.graphemes(true).collect();
    let hypothesis_chars: Vec<&str> = normalized_hypothesis.graphemes(true).collect();

    Metrics {
        wer: error_rate(&reference_words, &hypothesis_words),
        cer: error_rate(&reference_chars, &hypothesis_chars),
        reference_words: reference_words.len(),
        hypothesis_words: hypothesis_words.len(),
        reference_characters: reference_chars.len(),
        hypothesis_characters: hypothesis_chars.len(),
    }
}

fn error_rate<T: PartialEq>(reference: &[T], hypothesis: &[T]) -> f64 {
    if reference.is_empty() {
        return if hypothesis.is_empty() { 0.0 } else { 1.0 };
    }
    levenshtein(reference, hypothesis) as f64 / reference.len() as f64
}

fn levenshtein<T: PartialEq>(reference: &[T], hypothesis: &[T]) -> usize {
    let mut previous: Vec<usize> = (0..=hypothesis.len()).collect();
    let mut current = vec![0; hypothesis.len() + 1];

    for (i, reference_item) in reference.iter().enumerate() {
        current[0] = i + 1;
        for (j, hypothesis_item) in hypothesis.iter().enumerate() {
            let substitution_cost = usize::from(reference_item != hypothesis_item);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + substitution_cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }

    previous[hypothesis.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levenshtein_handles_empty_sides_and_transpositions() {
        assert_eq!(levenshtein::<&str>(&[], &[]), 0);
        assert_eq!(levenshtein(&["a", "b"], &[]), 2);
        assert_eq!(levenshtein(&[], &["a", "b", "c"]), 3);
        assert_eq!(levenshtein(&["a", "b"], &["b", "a"]), 2);
        assert_eq!(levenshtein(&["a", "b", "c"], &["a", "x", "c"]), 1);
    }

    #[test]
    fn error_rate_handles_empty_reference_as_zero_or_total() {
        assert_eq!(error_rate::<&str>(&[], &[]), 0.0);
        assert_eq!(error_rate(&[], &["extra"]), 1.0);
        assert_eq!(error_rate(&["a"], &[]), 1.0);
        assert_eq!(error_rate(&["a", "b"], &["a", "b"]), 0.0);
    }
}

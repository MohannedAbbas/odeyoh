#![forbid(unsafe_code)]
//! Deterministic English and Spanish text processing for `odeyoh`.
//!
//! The first milestone is deliberately conservative: whitespace and spacing
//! cleanup, optional spoken punctuation, Spanish question/exclamation openers,
//! and user-controlled vocabulary replacements. It never calls a language
//! model and never rewrites protected technical tokens behind the caller's back.
//!
//! ```
//! use odeyoh_core::Language;
//! use odeyoh_text::{TextOptions, TextPipeline};
//!
//! let pipeline = TextPipeline::new();
//! let text = pipeline.process(
//!     "hola mundo signo de interrogación",
//!     Language::Spanish,
//!     &TextOptions { spoken_punctuation: true },
//! );
//! assert_eq!(text, "¿hola mundo?");
//! ```

use std::cmp::Reverse;
use std::sync::OnceLock;

use odeyoh_core::Language;
use regex::Regex;

/// Options controlling optional transformations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextOptions {
    /// Convert spoken punctuation commands such as "comma" or "punto" into
    /// punctuation marks. Off by default because words like Spanish "coma"
    /// are also ordinary words.
    pub spoken_punctuation: bool,
}

/// A user-controlled list of canonical terms and their common misrecognitions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vocabulary {
    entries: Vec<VocabularyEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct VocabularyEntry {
    term: String,
    aliases: Vec<String>,
}

impl Vocabulary {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a canonical term and aliases that should be replaced by it.
    pub fn add<I, S>(&mut self, term: impl Into<String>, aliases: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let term = term.into();
        if term.trim().is_empty() {
            return;
        }

        let aliases: Vec<String> = aliases
            .into_iter()
            .map(Into::into)
            .filter(|alias| !alias.trim().is_empty())
            .collect();

        if !aliases.is_empty() {
            self.entries.push(VocabularyEntry { term, aliases });
        }
    }

    /// Apply whole-phrase, case-insensitive replacements.
    pub fn apply(&self, text: &str) -> String {
        let mut aliases: Vec<(&str, &str)> = self
            .entries
            .iter()
            .flat_map(|entry| {
                entry
                    .aliases
                    .iter()
                    .map(move |alias| (alias.trim(), entry.term.as_str()))
            })
            .filter(|(alias, _)| !alias.is_empty())
            .collect();

        // Longest aliases first so "oh day oh" wins over a shorter overlapping alias.
        aliases.sort_by_key(|(alias, _)| Reverse(alias.chars().count()));

        let mut result = text.to_owned();
        for (alias, term) in aliases {
            let pattern = format!(r"(?i)\b{}\b", regex::escape(alias));
            let Ok(regex) = Regex::new(&pattern) else {
                continue;
            };
            result = regex
                .replace_all(&result, |_: &regex::Captures<'_>| term)
                .into_owned();
        }
        result
    }
}

/// The text pipeline shared by the CLI and, later, the daemon.
#[derive(Debug, Clone, Default)]
pub struct TextPipeline {
    vocabulary: Vocabulary,
}

impl TextPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_vocabulary(vocabulary: Vocabulary) -> Self {
        Self { vocabulary }
    }

    pub fn vocabulary(&self) -> &Vocabulary {
        &self.vocabulary
    }

    /// Run the deterministic pipeline for one transcript.
    pub fn process(&self, text: &str, language: Language, options: &TextOptions) -> String {
        let mut output = normalize_whitespace(text);
        if output.is_empty() {
            return output;
        }

        output = self.vocabulary.apply(&output);
        if options.spoken_punctuation {
            output = apply_spoken_punctuation(&output, language);
        }
        output = cleanup_spacing(&output);
        if language == Language::Spanish {
            output = add_spanish_openers(&output);
        }
        output
    }
}

fn normalize_whitespace(text: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

fn apply_spoken_punctuation(text: &str, language: Language) -> String {
    let rules = match language {
        Language::English => english_rules(),
        Language::Spanish => spanish_rules(),
    };

    let mut output = text.to_owned();
    for (regex, replacement) in rules {
        output = regex
            .replace_all(&output, |_: &regex::Captures<'_>| *replacement)
            .into_owned();
    }
    output
}

type PunctuationRules = Vec<(Regex, &'static str)>;

fn compile_rules(rules: &[(&'static str, &'static str)]) -> PunctuationRules {
    let mut sorted: Vec<(&str, &str)> = rules.to_vec();
    sorted.sort_by_key(|(phrase, _)| Reverse(phrase.chars().count()));

    sorted
        .into_iter()
        .filter_map(|(phrase, replacement)| {
            let pattern = format!(r"(?i)\b{}\b", regex::escape(phrase));
            Regex::new(&pattern).ok().map(|regex| (regex, replacement))
        })
        .collect()
}

fn english_rules() -> &'static PunctuationRules {
    static RULES: OnceLock<PunctuationRules> = OnceLock::new();
    RULES.get_or_init(|| {
        compile_rules(&[
            ("new line", "\n"),
            ("newline", "\n"),
            ("exclamation mark", "!"),
            ("exclamation point", "!"),
            ("question mark", "?"),
            ("full stop", "."),
            ("period", "."),
            ("semicolon", ";"),
            ("colon", ":"),
            ("comma", ","),
        ])
    })
}

fn spanish_rules() -> &'static PunctuationRules {
    static RULES: OnceLock<PunctuationRules> = OnceLock::new();
    RULES.get_or_init(|| {
        compile_rules(&[
            ("nueva línea", "\n"),
            ("nueva linea", "\n"),
            ("signo de interrogación", "?"),
            ("signo de interrogacion", "?"),
            ("signo de exclamación", "!"),
            ("signo de exclamacion", "!"),
            ("punto y coma", ";"),
            ("dos puntos", ":"),
            ("punto", "."),
            ("coma", ","),
        ])
    })
}

fn is_closing_punctuation(ch: char) -> bool {
    matches!(ch, '.' | ',' | ';' | ':' | '?' | '!')
}

fn cleanup_spacing(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let mut out = String::with_capacity(line.len());
        let mut pending_space = false;

        for ch in line.chars() {
            if ch.is_whitespace() {
                pending_space = true;
                continue;
            }

            if is_closing_punctuation(ch) {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push(ch);
                pending_space = false;
                continue;
            }

            if pending_space && !out.is_empty() && !out.ends_with('¿') && !out.ends_with('¡') {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        }

        lines.push(out);
    }

    let joined = lines.join("\n");
    joined.trim_matches('\n').to_owned()
}

fn add_spanish_openers(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);

    for (line_index, line) in text.split('\n').enumerate() {
        if line_index > 0 {
            output.push('\n');
        }

        let mut start = 0;
        for (index, ch) in line.char_indices() {
            if matches!(ch, '.' | '?' | '!') {
                let end = index + ch.len_utf8();
                push_spanish_sentence(&mut output, &line[start..end]);
                start = end;
            }
        }
        if start < line.len() {
            push_spanish_sentence(&mut output, &line[start..]);
        }
    }

    output
}

fn push_spanish_sentence(output: &mut String, sentence: &str) {
    let leading_len = sentence.len() - sentence.trim_start().len();
    let (leading, rest) = sentence.split_at(leading_len);
    output.push_str(leading);

    let trimmed_end = rest.trim_end();
    if trimmed_end.ends_with('?') && !rest.starts_with('¿') {
        output.push('¿');
    } else if trimmed_end.ends_with('!') && !rest.starts_with('¡') {
        output.push('¡');
    }
    output.push_str(rest);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_whitespace_collapses_spaces_but_preserves_paragraphs() {
        assert_eq!(
            normalize_whitespace("  hola \t  mundo \n\n  adiós  "),
            "hola mundo\n\nadiós"
        );
        assert_eq!(normalize_whitespace(" \n\t "), "");
    }

    #[test]
    fn cleanup_spacing_handles_openers_punctuation_and_newlines() {
        assert_eq!(
            cleanup_spacing("hola  ,  mundo !\n  ¿  qué   tal ? "),
            "hola, mundo!\n¿qué tal?"
        );
        assert_eq!(cleanup_spacing(" .hola"), ".hola");
    }

    #[test]
    fn spanish_openers_are_added_once_per_sentence() {
        assert_eq!(
            add_spanish_openers("hola? adiós! bien. ¿ya? ¡sí!"),
            "¿hola? ¡adiós! bien. ¿ya? ¡sí!"
        );
        assert_eq!(add_spanish_openers("sin puntuación"), "sin puntuación");
    }

    #[test]
    fn vocabulary_handles_empty_terms_and_aliases() {
        let mut vocabulary = Vocabulary::new();
        vocabulary.add("   ", ["alias"]);
        vocabulary.add("odeyoh", ["   "]);
        vocabulary.add("nginx", ["engine x"]);
        assert_eq!(vocabulary.apply("ENGINE X"), "nginx");
    }
}

use odeyoh_eval::{character_error_rate, evaluate, normalize, word_error_rate};

#[test]
fn normalization_lowercases_and_removes_punctuation_but_keeps_accents() {
    assert_eq!(normalize("  ¡Hola,   MUNDO! 123  "), "hola mundo 123");
    assert_eq!(
        normalize("El niño pidió piña y café."),
        "el niño pidió piña y café"
    );
}

#[test]
fn identical_hypotheses_have_zero_error() {
    assert_eq!(word_error_rate("hola mundo", "hola mundo"), 0.0);
    assert_eq!(character_error_rate("hola mundo", "hola mundo"), 0.0);
    assert_eq!(word_error_rate("", ""), 0.0);
    assert_eq!(character_error_rate("", ""), 0.0);
}

#[test]
fn word_error_rate_counts_substitutions_deletions_and_insertions() {
    // one substitution in two words
    assert_eq!(word_error_rate("hola mundo", "hola munda"), 0.5);
    // one deletion in three words
    assert!((word_error_rate("uno dos tres", "uno tres") - 1.0 / 3.0).abs() < 1e-12);
    // one insertion in four reference words
    assert_eq!(word_error_rate("a b c d", "a b c d e"), 0.25);
    // punctuation and case do not matter
    assert_eq!(word_error_rate("Hello, world!", "hello world"), 0.0);
}

#[test]
fn word_error_rate_handles_an_empty_side() {
    assert_eq!(word_error_rate("hola", ""), 1.0);
    assert_eq!(word_error_rate("", "hola"), 1.0);
    assert_eq!(word_error_rate("hola mundo", ""), 1.0);
}

#[test]
fn character_error_rate_uses_graphemes_after_normalization() {
    // "hola" -> "holla": one insertion over four reference characters
    assert_eq!(character_error_rate("hola", "holla"), 0.25);
    // accents count as characters
    assert!((character_error_rate("canción", "cancion") - 1.0 / 7.0).abs() < 1e-12);
    // punctuation-only differences normalize away
    assert_eq!(character_error_rate("hola!", "hola"), 0.0);
}

#[test]
fn evaluate_returns_metrics_and_counts() {
    let metrics = evaluate("uno dos tres", "uno tres");
    assert!((metrics.wer - 1.0 / 3.0).abs() < 1e-12);
    assert_eq!(metrics.reference_words, 3);
    assert_eq!(metrics.hypothesis_words, 2);
    assert_eq!(metrics.reference_characters, "uno dos tres".chars().count());
    assert_eq!(metrics.hypothesis_characters, "uno tres".chars().count());
    assert!(metrics.cer > 0.0);
}

#[test]
fn empty_hypothesis_against_nonempty_reference_is_total_error() {
    assert_eq!(character_error_rate("hola", ""), 1.0);
}

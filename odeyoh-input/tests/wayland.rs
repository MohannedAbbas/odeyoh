use odeyoh_input::chunk_text;

#[test]
fn chunk_text_handles_empty_and_short_input() {
    assert!(chunk_text("", 10).is_empty());
    assert_eq!(chunk_text("hola", 4_000), vec!["hola"]);
}

#[test]
fn chunk_text_splits_ascii_at_the_byte_limit() {
    assert_eq!(chunk_text("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
}

#[test]
fn chunk_text_never_splits_a_utf8_code_point() {
    let chunks = chunk_text("niño", 2);
    assert_eq!(chunks, vec!["ni", "ñ", "o"]);
    assert!(chunks.iter().all(|chunk| chunk.len() <= 2));
    assert_eq!(chunks.concat(), "niño");

    let accented = "¿Dónde está el niño? ¡Muy bien!";
    let chunks = chunk_text(accented, 5);
    assert!(chunks.iter().all(|chunk| chunk.len() <= 5));
    assert_eq!(chunks.concat(), accented);
}

#[test]
fn chunk_text_with_zero_limit_still_makes_progress() {
    let chunks = chunk_text("ab", 0);
    assert_eq!(chunks, vec!["a", "b"]);
}

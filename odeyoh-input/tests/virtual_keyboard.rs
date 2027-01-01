use odeyoh_input::{InputError, MAX_KEYMAP_CHARS, build_keymap};

#[test]
fn builds_ascii_keymap_with_xkb_headers_and_physical_keycodes() {
    let map = build_keymap(&['h', 'i', ' ', '\n']).unwrap();

    assert!(map.starts_with("xkb_keymap {\n"));
    assert!(map.contains("minimum = 8;\n"));
    assert!(map.contains("maximum = 13;\n"));
    // Printable physical evdev codes (2..=57) are mapped to XKB keycodes +8.
    assert!(map.contains("<K1> = 10;\n"));
    assert!(map.contains("<K2> = 11;\n"));
    assert!(map.contains("<K3> = 12;\n"));
    assert!(map.contains("<K4> = 13;\n"));
    assert!(map.contains("key <K1> { [h] };\n"));
    assert!(map.contains("key <K2> { [i] };\n"));
    assert!(map.contains("key <K3> { [space] };\n"));
    assert!(map.contains("key <K4> { [Return] };\n"));
    assert!(map.contains("xkb_types \"(unnamed)\" { include \"complete\" };\n"));
    assert!(map.contains("xkb_compatibility \"(unnamed)\" { include \"complete\" };\n"));
    assert!(map.ends_with("};\n"));
}

#[test]
fn builds_spanish_latin1_keysym_names() {
    let map = build_keymap(&['¿', 'ñ', 'é', '¡']).unwrap();

    assert!(map.contains("key <K1> { [questiondown] };\n"));
    assert!(map.contains("key <K2> { [ntilde] };\n"));
    assert!(map.contains("key <K3> { [eacute] };\n"));
    assert!(map.contains("key <K4> { [exclamdown] };\n"));
}

#[test]
fn builds_punctuation_and_tab_keysyms() {
    let map = build_keymap(&['!', '.', '"', '\\', '\t']).unwrap();

    assert!(map.contains("key <K1> { [exclam] };\n"));
    assert!(map.contains("key <K2> { [period] };\n"));
    assert!(map.contains("key <K3> { [quotedbl] };\n"));
    assert!(map.contains("key <K4> { [backslash] };\n"));
    assert!(map.contains("key <K5> { [Tab] };\n"));
}

#[test]
fn builds_unicode_keysyms_above_latin1() {
    let map = build_keymap(&['Ω', '😀']).unwrap();

    assert!(map.contains("key <K1> { [U03A9] };\n"));
    assert!(map.contains("key <K2> { [U1F600] };\n"));
}

#[test]
fn rejects_empty_keymaps_and_too_many_characters() {
    assert!(matches!(build_keymap(&[]), Err(InputError::EmptyKeymap)));

    let too_many = vec!['a'; MAX_KEYMAP_CHARS + 1];
    match build_keymap(&too_many).unwrap_err() {
        InputError::TooManyCharacters { count, max } => {
            assert_eq!(count, MAX_KEYMAP_CHARS + 1);
            assert_eq!(max, MAX_KEYMAP_CHARS);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn rejects_control_characters() {
    match build_keymap(&['\u{7}']).unwrap_err() {
        InputError::UnsupportedChar('\u{7}') => {}
        other => panic!("unexpected error: {other:?}"),
    }
}

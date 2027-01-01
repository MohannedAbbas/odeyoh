use odeyoh_core::Language;
use odeyoh_text::{TextOptions, TextPipeline, Vocabulary};

fn spoken() -> TextOptions {
    TextOptions {
        spoken_punctuation: true,
    }
}

#[test]
fn english_spoken_punctuation_is_converted_and_spaced() {
    let pipeline = TextPipeline::new();
    let text = pipeline.process(
        "hello comma world period how are you question mark",
        Language::English,
        &spoken(),
    );
    assert_eq!(text, "hello, world. how are you?");
}

#[test]
fn english_new_line_command_inserts_a_line_break() {
    let pipeline = TextPipeline::new();
    let text = pipeline.process(
        "first line new line second line exclamation mark",
        Language::English,
        &spoken(),
    );
    assert_eq!(text, "first line\nsecond line!");
}

#[test]
fn spanish_spoken_punctuation_and_openers() {
    let pipeline = TextPipeline::new();

    assert_eq!(
        pipeline.process("hola coma mundo punto", Language::Spanish, &spoken()),
        "hola, mundo."
    );
    assert_eq!(
        pipeline.process(
            "hola mundo signo de interrogación",
            Language::Spanish,
            &spoken()
        ),
        "¿hola mundo?"
    );
    assert_eq!(
        pipeline.process(
            "qué bien signo de exclamación",
            Language::Spanish,
            &spoken()
        ),
        "¡qué bien!"
    );
    assert_eq!(
        pipeline.process(
            "uno punto y coma dos coma tres",
            Language::Spanish,
            &spoken()
        ),
        "uno; dos, tres"
    );
}

#[test]
fn spanish_openers_are_added_even_without_spoken_punctuation() {
    let pipeline = TextPipeline::new();
    assert_eq!(
        pipeline.process("hola mundo?", Language::Spanish, &TextOptions::default()),
        "¿hola mundo?"
    );
    assert_eq!(
        pipeline.process(
            "hola mundo! adiós.",
            Language::Spanish,
            &TextOptions::default()
        ),
        "¡hola mundo! adiós."
    );
    assert_eq!(
        pipeline.process(
            "¿Dónde está el niño? ¡Muy bien!",
            Language::Spanish,
            &TextOptions::default()
        ),
        "¿Dónde está el niño? ¡Muy bien!"
    );
}

#[test]
fn spoken_punctuation_is_off_by_default() {
    let pipeline = TextPipeline::new();
    let text = pipeline.process(
        "hola coma mundo",
        Language::Spanish,
        &TextOptions::default(),
    );
    assert_eq!(text, "hola coma mundo");
}

#[test]
fn vocabulary_replaces_aliases_case_insensitively() {
    let mut vocabulary = Vocabulary::new();
    vocabulary.add("odeyoh", ["oh day oh", "o day o"]);
    vocabulary.add("nginx", ["engine x"]);
    let pipeline = TextPipeline::with_vocabulary(vocabulary);

    let text = pipeline.process(
        "OH DAY OH uses ENGINE X",
        Language::English,
        &TextOptions::default(),
    );
    assert_eq!(text, "odeyoh uses nginx");
}

#[test]
fn vocabulary_matches_whole_phrases_only() {
    let mut vocabulary = Vocabulary::new();
    vocabulary.add("cat", ["kat"]);
    let pipeline = TextPipeline::with_vocabulary(vocabulary);

    assert_eq!(
        pipeline.process(
            "kat catalog skat",
            Language::English,
            &TextOptions::default()
        ),
        "cat catalog skat"
    );
}

#[test]
fn whitespace_is_normalized_but_paragraphs_survive() {
    let pipeline = TextPipeline::new();
    assert_eq!(
        pipeline.process(
            "  hola   mundo \n  adiós  ",
            Language::Spanish,
            &TextOptions::default()
        ),
        "hola mundo\nadiós"
    );
}

#[test]
fn spaces_before_punctuation_and_after_openers_are_cleaned_up() {
    let pipeline = TextPipeline::new();
    assert_eq!(
        pipeline.process(
            "hola , mundo ! ¿ qué tal ?",
            Language::Spanish,
            &TextOptions::default()
        ),
        "¡hola, mundo! ¿qué tal?"
    );
}

#[test]
fn accents_and_ene_survive_the_pipeline() {
    let pipeline = TextPipeline::new();
    let text = "El niño pidió piña y café.";
    assert_eq!(
        pipeline.process(text, Language::Spanish, &TextOptions::default()),
        text
    );
}

#[test]
fn empty_input_stays_empty() {
    let pipeline = TextPipeline::new();
    assert_eq!(
        pipeline.process("   \n\t ", Language::English, &spoken()),
        ""
    );
}

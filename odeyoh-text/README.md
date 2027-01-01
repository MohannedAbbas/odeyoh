# odeyoh-text

Deterministic English/Spanish text processing. No language model, no network,
no hidden rewriting of protected technical terms.

```rust
use odeyoh_core::Language;
use odeyoh_text::{TextOptions, TextPipeline, Vocabulary};

let mut vocabulary = Vocabulary::new();
vocabulary.add("odeyoh", ["oh day oh"]);
let pipeline = TextPipeline::with_vocabulary(vocabulary);

let text = pipeline.process(
    "OH DAY OH comma hola mundo signo de interrogación",
    Language::Spanish,
    &TextOptions { spoken_punctuation: true },
);
assert_eq!(text, "odeyoh, ¿hola mundo?");
```

- whitespace and punctuation-spacing cleanup
- optional spoken punctuation (`comma`, `period`, `punto`, `coma`, `signo de interrogación`, ...)
- Spanish `¿` / `¡` openers per sentence
- whole-phrase, case-insensitive vocabulary replacements
- English and Spanish only in the first milestone

```sh
cargo test -p odeyoh-text
```

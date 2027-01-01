# odeyoh-eval

WER and CER helpers for evaluating `odeyoh` against WAV fixtures and real ASR
models. Normalization is deterministic: lowercase, keep letters/digits
(including accents and `ñ`), turn punctuation into spaces, collapse whitespace.

```rust
use odeyoh_eval::{evaluate, word_error_rate};

assert_eq!(word_error_rate("Hello, world!", "hello world"), 0.0);
assert_eq!(word_error_rate("hola mundo", "hola munda"), 0.5);

let metrics = evaluate("uno dos tres", "uno tres");
assert_eq!(metrics.reference_words, 3);
assert!((metrics.wer - 1.0 / 3.0).abs() < 1e-12);
```

It also parses and checks `fixtures/manifest.toml`:

```rust,no_run
use odeyoh_eval::FixtureManifest;

let manifest = FixtureManifest::from_path("fixtures/manifest.toml")?;
for fixture in &manifest.fixtures {
    let verdict = fixture.evaluate("hypothesis text");
    println!("{}: passed={} missing={:?}", fixture.id, verdict.passed, verdict.missing_key_terms);
}
# Ok::<(), odeyoh_eval::ManifestError>(())
```

`Fixture::evaluate` returns normalized WER/CER metrics, missing key terms and a
`passed` flag computed from the fixture's `max_wer`, `max_cer` and `key_terms`.
Manifest version 1 and unique fixture ids are validated on parse.

```sh
cargo test -p odeyoh-eval
```

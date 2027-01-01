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

```sh
cargo test -p odeyoh-eval
```

# odeyoh-core

Core types and contracts shared by all `odeyoh` crates: languages, canonical
mono PCM audio, transcripts, ASR engine and text sink traits. No I/O, no async
runtime and no model dependencies.

```rust
use odeyoh_core::{Language, PcmAudio, Transcript, TranscriptionRequest};

let audio = PcmAudio::new(16_000, vec![0.0; 160]).unwrap();
let request = TranscriptionRequest::new(audio, Language::English);
assert_eq!(request.language(), Language::English);
assert_eq!(Language::Spanish.to_string(), "es");

let transcript = Transcript::new("hola", Some(Language::Spanish));
assert_eq!(transcript.into_text(), "hola");
```

Enable the `test-util` feature for `ScriptedAsrEngine`, a deterministic fake
used by tests in downstream crates.

```sh
cargo test -p odeyoh-core --all-features
```

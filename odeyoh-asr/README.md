# odeyoh-asr

ASR engine adapters for `odeyoh`. Inference is delegated to existing runtimes;
this crate owns the `odeyoh-core` contract, model loading and error mapping.

## Parakeet (default feature)

`ParakeetEngine` loads an int8 ONNX export of NVIDIA Parakeet TDT 0.6B v3 via
[`transcribe-rs`](https://github.com/cjpais/transcribe-rs). The model directory
must contain `encoder-model.int8.onnx`, `decoder_joint-model.int8.onnx`,
`nemo128.onnx` and `vocab.txt`.

```rust,no_run
use odeyoh_asr::ParakeetEngine;
use odeyoh_core::{AsrEngine, Language, PcmAudio, TranscriptionRequest};

let audio = PcmAudio::new(16_000, vec![0.0; 16_000]).unwrap();
let mut engine = ParakeetEngine::load("models/parakeet-tdt-0.6b-v3-int8")?;
let transcript = engine.transcribe(&TranscriptionRequest::new(audio, Language::English))?;
println!("{}", transcript.text());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Build without the ONNX dependency:

```sh
cargo check -p odeyoh-asr --no-default-features
```

The workspace pins `ort = "=2.0.0-rc.12"` because `transcribe-rs 0.3.12` does not
compile against the newer `ort 2.0.0-rc.15` API.

## Whisper (feature `whisper`)

`WhisperEngine` wraps a whisper.cpp GGML model through `whisper-rs`:

```rust,no_run
use odeyoh_asr::WhisperEngine;
use odeyoh_core::{AsrEngine, Language, PcmAudio, TranscriptionRequest};

let audio = PcmAudio::new(16_000, vec![0.0; 16_000]).unwrap();
let mut engine = WhisperEngine::load("ggml-large-v3-turbo-q5_0.bin")?;
let transcript = engine.transcribe(&TranscriptionRequest::new(audio, Language::Spanish))?;
println!("{}", transcript.text());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Build requirements: `whisper-rs-sys` compiles whisper.cpp and runs bindgen, so
`cmake`, a C++ compiler and `libclang-dev` must be installed.

```sh
cargo test -p odeyoh-asr --features whisper --test whisper
ODEYOH_WHISPER_MODEL=/path/to/ggml-large-v3-turbo-q5_0.bin \
  cargo test -p odeyoh-asr --features whisper --test whisper_models -- --ignored --nocapture
```

Whisper is opt-in; `odeyoh models install whisper` installs the pinned
`ggml-large-v3-turbo-q5_0.bin` from the catalog, and the CLI/daemon
auto-discover it when `--engine whisper` is selected. `--engine auto` still
selects Parakeet. The T2 nightly workflow downloads/verifies the pinned model
and runs the gated threshold test.

Real-model tests are ignored by default:

```sh
ODEYOH_MODEL_CACHE=/path/to/models cargo test -p odeyoh-asr -- --ignored
```

The expected model cache layout is
`$ODEYOH_MODEL_CACHE/parakeet-tdt-0.6b-v3-int8/`.

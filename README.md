# odeyoh

Local, Linux-native speech-to-text crates. **Core-first**: reusable Rust
libraries and a thin CLI first; desktop input integration comes later.

Status: early `0.1.0` scaffold. English and Spanish only. APIs are `0.x` and
will change as external consumers appear.

## What works now

- Decode PCM/float WAV files and canonicalize them to 16 kHz mono (`odeyoh-audio`).
- Transcribe with NVIDIA Parakeet TDT 0.6B v3 int8 through ONNX Runtime
  (`odeyoh-asr`, feature `parakeet`), or with a deterministic fake engine for tests.
- Deterministic English/Spanish text processing: spacing cleanup, optional
  spoken punctuation, Spanish `¿`/`¡` openers, user vocabulary (`odeyoh-text`).
- WER/CER evaluation helpers and fixture manifest checking (`odeyoh-eval`).
- Stdout/file-style sinks (`odeyoh-input`); desktop delivery is future work.
- A CLI over all of the above (`odeyoh transcribe <file.wav>`, `odeyoh report`).

Not yet: microphone capture, VAD, daemon, IBus/Fcitx/portal/wlroots adapters,
GTK settings app, model downloader, Whisper adapter, streaming.

## Workspace layout

Each crate lives in its own top-level subfolder:

| Folder | Package | Purpose |
|---|---|---|
| `odeyoh-core/` | `odeyoh-core` | Shared types, traits and contracts. No I/O. |
| `odeyoh-audio/` | `odeyoh-audio` | WAV decode, downmix, resample to 16 kHz mono. |
| `odeyoh-asr/` | `odeyoh-asr` | ASR engine adapters (Parakeet). |
| `odeyoh-text/` | `odeyoh-text` | English/Spanish text pipeline and vocabulary. |
| `odeyoh-eval/` | `odeyoh-eval` | WER/CER metrics. |
| `odeyoh-input/` | `odeyoh-input` | Text sinks; future delivery backends. |
| `odeyoh-cli/` | `odeyoh-cli` | The `odeyoh` binary. |
| `fixtures/` | — | WAV fixtures and `manifest.toml`. |

## Try the CLI

Fast pipeline test (no model needed; fake ASR engine returns the scripted text):

```sh
cargo run -p odeyoh-cli -- transcribe fixtures/audio/en/jfk.wav \
  --lang en --engine fake --fake-transcript "hello comma world" --spoken-punctuation
# hello, world
```

Spanish 48 kHz fixture (resampled to 16 kHz, `¿` added):

```sh
cargo run -p odeyoh-cli -- transcribe fixtures/audio/es/lingualibre_buen_entendedor.wav \
  --lang es --engine fake --fake-transcript "hola mundo signo de interrogación" --spoken-punctuation
# ¿hola mundo?
```

Real local Parakeet transcription (model files are not bundled):

```sh
cargo run -p odeyoh-cli -- transcribe fixtures/audio/en/jfk.wav \
  --lang en --engine parakeet --model /path/to/parakeet-tdt-0.6b-v3-int8 --json
```

Evaluate all fixtures with real Parakeet against the manifest ceilings:

```sh
cargo run -p odeyoh-cli -- report --manifest fixtures/manifest.toml \
  --model /path/to/parakeet-tdt-0.6b-v3-int8
# PASS en_jfk WER=0.0000 CER=0.0000
# PASS es_lingualibre_buen_entendedor WER=0.0000 CER=0.0000
```

Offline evaluation from a predictions JSON object (fixture id → hypothesis):

```sh
echo '{"en_jfk":"And so, my fellow Americans, ask not what your country can do for you. Ask what you can do for your country.","es_lingualibre_buen_entendedor":"A buen entendedor, pocas palabras bastan."}' > /tmp/preds.json
cargo run -p odeyoh-cli -- report --manifest fixtures/manifest.toml --predictions /tmp/preds.json --json
```

Model directory layout expected by `transcribe-rs`:

```text
parakeet-tdt-0.6b-v3-int8/
  encoder-model.int8.onnx
  decoder_joint-model.int8.onnx
  nemo128.onnx
  vocab.txt
```

See [`transcribe-rs` model links](https://github.com/cjpais/transcribe-rs#model-downloads).

## Development

TDD is mandatory here. See [AGENTS.md](AGENTS.md) and [PLAN.md](PLAN.md).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo test --workspace --doc
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
```

Model tests are ignored by default:

```sh
ODEYOH_MODEL_CACHE=/path/to/models cargo test -p odeyoh-asr -- --ignored
```

## License

Code is available under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
Model weights are downloaded separately and keep their own licenses.

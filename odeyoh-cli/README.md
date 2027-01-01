# odeyoh-cli

The `odeyoh` binary: first consumer of the core crates.

```text
odeyoh transcribe <WAV> [--lang en|es] [--engine auto|parakeet|fake]
                  [--model <DIR>] [--fake-transcript <TEXT>]
                  [--spoken-punctuation] [--json]
```

Examples:

```sh
# pipeline test without a model
cargo run -p odeyoh-cli -- transcribe ../fixtures/audio/en/jfk.wav \
  --lang en --engine fake --fake-transcript "hello comma world" --spoken-punctuation

# real Parakeet model
cargo run -p odeyoh-cli -- transcribe ../fixtures/audio/es/lingualibre_buen_entendedor.wav \
  --lang es --engine parakeet --model /path/to/parakeet-tdt-0.6b-v3-int8 --json
```

Evaluate fixtures against the manifest's WER/CER ceilings and key terms:

```text
odeyoh report [--manifest fixtures/manifest.toml] [--predictions <JSON>] [--model <DIR>] [--json]
```

- `--predictions <JSON>` reads a JSON object mapping fixture id → hypothesis text.
- Without `--predictions`, `report` runs the local Parakeet engine using
  `--model` or `ODEYOH_MODEL_DIR`.
- Output is one line per fixture (`PASS id WER=... CER=...` or
  `FAIL id ... reasons=...`) or a JSON object with `--json`.
- Exit code is `1` if any fixture fails a ceiling or misses a key term.

```sh
cargo run -p odeyoh-cli -- report \
  --manifest ../fixtures/manifest.toml \
  --model /path/to/parakeet-tdt-0.6b-v3-int8
```

Exit codes: `0` success, `1` runtime/configuration/evaluation failure, `2` CLI
usage error (for example an unsupported `--lang`).

`--engine fake` and `--fake-transcript` exist for deterministic tests and
pipeline demos; they do not perform speech recognition.

# odeyoh-models

Curated model catalog, checksum verification, cache layout and installer for
`odeyoh`. Model weights are never bundled; they are downloaded once, verified,
then atomically moved into the cache.

## Catalog

| Id | Alias | License | Download | On disk |
|---|---|---|---:|---:|
| `parakeet-tdt-0.6b-v3-int8` | `parakeet` | CC-BY-4.0 | 478,517,071 B | 670,619,803 B |
| `whisper-large-v3-turbo-q5_0` | `whisper` | MIT | 574,041,195 B | 574,041,195 B |

The Parakeet spec pins the archive SHA-256 and the SHA-256 + size of every
model file (`encoder-model.int8.onnx`, `decoder_joint-model.int8.onnx`,
`nemo128.onnx`, `vocab.txt`, `config.json`) and uses the archive layout (tar.gz
with a top-level model directory). Whisper is a single-file model: its pinned
GGML `.bin` is verified and stored as
`<cache>/whisper-large-v3-turbo-q5_0/ggml-large-v3-turbo-q5_0.bin`.

## Cache location

`ModelStore::from_env()` resolves the root in this order:

1. `ODEYOH_MODEL_CACHE`
2. `$XDG_CACHE_HOME/odeyoh/models`
3. `$HOME/.cache/odeyoh/models`

A model is installed at `<root>/<model-id>/`.

## Install and verify

```rust,no_run
use odeyoh_models::{ModelStore, find_model};

let store = ModelStore::from_env()?;
let spec = find_model("parakeet")?;
let dir = store.install(&spec, &mut |progress| {
    eprintln!("{:?}: {} / {}", progress.phase, progress.bytes_done, progress.bytes_total);
})?;
store.verify(&spec)?;
println!("{}", dir.display());
# Ok::<(), Box<dyn std::error::Error>>(())
```

- `install` skips the network when the installed model already verifies.
- The archive is streamed to a temporary file, hashed, and only extracted after
  the archive checksum matches.
- Extraction happens in a staging directory inside the cache; only regular
  files and directories are accepted, and `..`/absolute paths and symlinks are
  rejected as unsafe archives.
- Expected files are size- and SHA-256-verified before the staging directory is
  renamed into place. A failed install leaves no target directory.
- `install_from_reader` accepts an already-local archive/file (for
  mirrors/offline installs) and enforces the same checksums.
- `installed_model_dir` is a fast presence check; `verify` performs full
  hashing. `ModelSpec::artifact_path` returns the model directory for archives
  and the GGML file path for single-file models.

```sh
cargo test -p odeyoh-models
```

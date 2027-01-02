# odeyoh

Local, Linux-native speech-to-text crates. **Core-first**: reusable Rust
libraries and a thin CLI first; desktop input integration comes later.

Status: early `0.3.1` workspace. English and Spanish only. APIs are `0.x` and
will change as external consumers appear.

## What works now

- Decode PCM/float WAV files and canonicalize them to 16 kHz mono (`odeyoh-audio`).
- Capture from the microphone with CPAL, downmix to mono and resample segments
  to 16 kHz; list input devices (`odeyoh-audio`).
- Stream audio through an energy VAD / endpointer with pre-roll and hysteresis
  (`odeyoh-audio::Segmenter`).
- Transcribe with NVIDIA Parakeet TDT 0.6B v3 int8 through ONNX Runtime
  (`odeyoh-asr`, feature `parakeet`), or with a deterministic fake engine for tests.
- Deterministic English/Spanish text processing: spacing cleanup, optional
  spoken punctuation, Spanish `¿`/`¡` openers, user vocabulary (`odeyoh-text`).
- WER/CER evaluation helpers and fixture manifest checking (`odeyoh-eval`).
- Pinned model catalog, cache, checksum verification and installer
  (`odeyoh-models`): Parakeet installs with `odeyoh models install parakeet`;
  optional Whisper installs with `odeyoh models install whisper`. Both are
  auto-discovered by the CLI/daemon when the engine is selected.
- Optional Whisper adapter (`--features whisper`, `whisper-rs`); `--model
  <FILE>` or `ODEYOH_WHISPER_MODEL` still override the cached GGML file.
- Graceful Ctrl-C: continuous `listen` flushes the in-progress utterance before
  exiting.
- **Native Wayland text delivery** (`odeyoh-input`):
  - `WaylandInputMethod` via `zwp_input_method_v2` for IME-capable text inputs
    (browser/GTK/Qt/COSMIC fields);
  - `WaylandVirtualKeyboard` via `zwp_virtual_keyboard_v1` + generated XKB
    keymaps as fallback for terminals and non-IME apps;
  - `WaylandTextDelivery` tries the input method first and falls back to the
    virtual keyboard. `odeyoh deliver` and `odeyoh listen --sink wayland` use
    it.
- **IBus text delivery** (`odeyoh-ibus`, via `zbus`): registers the `odeyoh-stt`
  engine on the session's IBus private bus, switches to it for `CommitText`,
  and restores the previous engine. Use `--method ibus` / `--sink ibus`; `auto`
  falls back to IBus when Wayland delivery is unavailable (GNOME/IBus desktops).
- **Fcitx5 text delivery** (`odeyoh-fcitx` + `contrib/fcitx5` addon): a small
  Fcitx5 addon connects to a per-user odeyoh socket and commits text into the
  focused input context, refusing password/sensitive fields. Use
  `--method fcitx` / `--sink fcitx`; `auto` falls back to Fcitx5 after IBus
  (KDE/Fcitx5 sessions).
- **Portal RemoteDesktop fallback** (`odeyoh-portal`): creates an
  `xdg-desktop-portal` RemoteDesktop session with keyboard access and injects
  each character as an X11/XKB keysym press/release pair via
  `NotifyKeyboardKeysym`. Use `--method portal` / `--sink portal`; `auto` uses
  it last. The first delivery triggers the desktop's remote-desktop permission
  dialog; the session is reused until it fails or the sink is dropped.
- **Resident daemon `odeyohd`** with a JSON-over-Unix-socket control protocol:
  `odeyoh toggle/start/stop/cancel/status/shutdown`, so a COSMIC shortcut can
  call `odeyoh toggle`. `odeyohd` reads its settings from environment variables
  such as `ODEYOH_LANG`, `ODEYOH_ENGINE`, `ODEYOH_SINK` and
  `ODEYOH_SPOKEN_PUNCTUATION` (CLI flags still override them). See
  [docs/DAEMON.md](docs/DAEMON.md).
- **Reference settings app `odeyoh-settings`** (optional GTK4/libadwaita):
  live daemon status indicator, Start/Stop/Cancel controls, model cache
  status, editable `odeyohd.env` settings with `Save & restart odeyohd`,
  copyable hotkey command, and a **panel indicator** (StatusNotifierItem)
  with Show/Toggle/Cancel/Quit actions, hide-to-panel behavior and a dedicated
  green listening icon while dictation is recording. Build it
  with `make install SETTINGS=1` (needs GTK4/libadwaita development packages;
  also installs an **odeyoh Settings** application-menu entry + icon) or
  `cargo run -p odeyoh-settings`; see
  [odeyoh-settings/README.md](odeyoh-settings/README.md).
- Stdout/file-style sinks (`odeyoh-input`).
- A CLI over all of the above: `odeyoh transcribe`, `odeyoh report`,
  `odeyoh listen`, `odeyoh deliver`, `odeyoh devices`, `odeyoh models`, and the
  daemon control commands.

The daemon also ships a systemd user unit (`contrib/systemd/odeyohd.service`)
and guards focus changes for IME-aware Wayland inputs. Not yet:
IBus/Fcitx5/portal focus guards and preedit streaming, real GNOME/KDE desktop
field validation, portal session persistence, focus locking between two
non-IME terminals, tray/status-area indicator integration, true streaming
pre-edit. A live-microphone check passed on 2026-12-31 (48 kHz
stereo, English and Spanish with real Parakeet), and the Wayland input-method-v2
and virtual-keyboard paths were verified live on COSMIC. A T2 nightly workflow
runs real Parakeet and Whisper model tests.

## Workspace layout

Each crate lives in its own top-level subfolder:

| Folder | Package | Purpose |
|---|---|---|
| `odeyoh-core/` | `odeyoh-core` | Shared types, traits and contracts. No I/O. |
| `odeyoh-audio/` | `odeyoh-audio` | WAV decode, downmix, resample to 16 kHz mono. |
| `odeyoh-asr/` | `odeyoh-asr` | ASR engine adapters (Parakeet). |
| `odeyoh-models/` | `odeyoh-models` | Model catalog, cache, checksums and installer. |
| `odeyoh-text/` | `odeyoh-text` | English/Spanish text pipeline and vocabulary. |
| `odeyoh-eval/` | `odeyoh-eval` | WER/CER metrics. |
| `odeyoh-input/` | `odeyoh-input` | Stdout sinks, Wayland IM + virtual keyboard delivery. |
| `odeyoh-ibus/` | `odeyoh-ibus` | IBus D-Bus engine/component registration and `CommitText` delivery. |
| `odeyoh-fcitx/` | `odeyoh-fcitx` | Fcitx5 addon socket server/delivery; addon source in `contrib/fcitx5/`. |
| `odeyoh-portal/` | `odeyoh-portal` | xdg-desktop-portal RemoteDesktop keysym fallback. |
| `odeyohd/` | `odeyohd` | Resident dictation daemon + Unix control socket. |
| `odeyoh-settings/` | `odeyoh-settings` | Optional GTK4/libadwaita reference settings/indicator app. |
| `odeyoh-cli/` | `odeyoh-cli` | The `odeyoh` binary, including daemon control commands. |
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

Install the real Parakeet model once (478 MB download, verified against pinned
SHA-256, cached under `$ODEYOH_MODEL_CACHE` or `~/.cache/odeyoh/models`):

```sh
cargo run -p odeyoh-cli -- models install parakeet
cargo run -p odeyoh-cli -- models list
cargo run -p odeyoh-cli -- models verify parakeet
```

Real local Parakeet transcription (auto-discovers the cached model):

```sh
cargo run -p odeyoh-cli -- transcribe fixtures/audio/en/jfk.wav \
  --lang en --engine parakeet --json
# or with a direct directory:
cargo run -p odeyoh-cli -- transcribe fixtures/audio/en/jfk.wav \
  --lang en --engine parakeet --model /path/to/parakeet-tdt-0.6b-v3-int8
```

Optional Whisper engine (requires `libclang-dev` + `cmake` to build). Install
the 574 MB model once, then it auto-discovers like Parakeet:

```sh
cargo run -p odeyoh-cli -- models install whisper
cargo run -p odeyoh-cli --features whisper -- transcribe fixtures/audio/es/lingualibre_buen_entendedor.wav \
  --lang es --engine whisper
# direct file override still works:
#   --engine whisper --model /path/to/ggml-large-v3-turbo-q5_0.bin
```

Evaluate all fixtures with real Parakeet against the manifest ceilings:

```sh
cargo run -p odeyoh-cli -- report --manifest fixtures/manifest.toml
# PASS en_jfk WER=0.0000 CER=0.0000
# PASS es_lingualibre_buen_entendedor WER=0.0000 CER=0.0000
```

Live dictation from the default microphone (prints one transcript per
finalized utterance; use `--once` to exit after the first, or Ctrl-C to stop):

```sh
# list input devices
cargo run -p odeyoh-cli -- devices

# real Parakeet, stop after one utterance (uses the cached model)
cargo run -p odeyoh-cli -- listen --lang en --once

# pipeline check without a model or real speech (fake engine)
cargo run -p odeyoh-cli -- listen --lang es --engine fake \
  --fake-transcript "hola mundo" --once
```

## Wayland text delivery (COSMIC / wlroots)

Two native paths, chosen automatically by `WaylandTextDelivery`:

1. **`zwp_input_method_v2`** — preferred for IME-capable text inputs
   (browsers, GTK/Qt/COSMIC fields). Commits UTF-8 with
   `commit_string` + `commit` in <=4000-byte chunks; no keys, no clipboard.
2. **`zwp_virtual_keyboard_v1`** — fallback for terminals and clients that do
   not activate the input method. Uploads a small generated XKB keymap per
   batch of up to 51 characters and sends press/release events for printable
   physical keycodes. No external `wtype`/`ydotool`; no clipboard.

Quick tests (`deliver` waits up to 5 s for you to focus the target):

```sh
# auto: input method if the target supports it, otherwise virtual keyboard after the wait
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --wait-ms 5000

# force the virtual keyboard: start this, then click into a terminal/text area within 5 s
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" \
  --method virtual-keyboard --wait-ms 5000

# force input-method-v2 only (fails rather than typing keys if unsupported)
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method input-method --wait-ms 5000
```

Full dictation into the focused field (works for IME fields and, via fallback,
terminals/non-IME apps):

```sh
# install/select a model as above, then:
cargo run -p odeyoh-cli -- listen --lang es --once --sink wayland
# focus the target, speak one utterance, and wait for it to be inserted
```

`listen --sink wayland` gives the input method 300 ms to activate, then types
via the virtual keyboard if needed.

Safe diagnostic (never inserts text; also checks that COSMIC accepts the
generated XKB keymap):

```sh
cargo run -p odeyoh-input --example wayland_probe
```

**Limit:** the input-method path needs a client that supports text-input-v3;
the virtual-keyboard path is keyboard-level input (newline sends Return, so in
a terminal it executes a line). GNOME/IBus delivery is in `odeyoh-ibus`; KDE
Fcitx5/portal remain later slices.

For GNOME/IBus sessions (requires a running `ibus-daemon`):

```sh
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method ibus
# or run the daemon with: odeyohd --lang en --sink ibus
./scripts/tests/ibus-live.sh   # live protocol test against isolated ibus-daemon
```

For KDE/Fcitx5 sessions (requires the odeyoh Fcitx5 addon, see
[contrib/fcitx5/README.md](contrib/fcitx5/README.md)):

```sh
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method fcitx
# or run the daemon with: odeyohd --lang es --sink fcitx
./scripts/tests/fcitx-live.sh  # builds the addon + runs headless fcitx5 live test
```

For the last-resort `xdg-desktop-portal` RemoteDesktop fallback (first delivery
shows the desktop's permission dialog):

```sh
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method portal
./scripts/tests/portal-live.sh  # mock portal protocol check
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

## Daemon and hotkey

Quick local install (builds release binaries, installs the systemd user service,
downloads Parakeet if needed, enables and starts it):

```sh
make install
# or: make install MODEL_CACHE=/tmp/opencode/models ODEYOH_LANG=es

make status
make logs
make uninstall   # keeps models and ~/.config/odeyoh/odeyohd.env
```

Building the optional Whisper engine (`make install WHISPER=1`) also needs
`libclang-dev`, `cmake` and a C++ compiler (`sudo apt install libclang-dev
cmake build-essential` on Debian/Ubuntu/Pop!_OS), or set `LIBCLANG_PATH` to a
directory containing `libclang.so*`.

The optional settings app (`make install SETTINGS=1`) needs GTK4 and
libadwaita development packages (`sudo apt install libgtk-4-dev
libadwaita-1-dev` on Debian/Ubuntu/Pop!_OS) or run it from source with
`cargo run -p odeyoh-settings`. After installing, launch **odeyoh Settings**
from the application menu (or run `~/.local/bin/odeyoh-settings`). See
[odeyoh-settings/README.md](odeyoh-settings/README.md).

Then bind `~/.local/bin/odeyoh toggle` to a COSMIC shortcut (e.g. `Super+Alt+D`).

For foreground development:

```sh
export ODEYOH_MODEL_CACHE=/tmp/opencode/models
cargo run -p odeyohd -- --lang en
cargo run -p odeyoh-cli -- toggle
cargo run -p odeyoh-cli -- status
cargo run -p odeyoh-cli -- shutdown
```

The daemon opens the microphone only while recording and delivers through the
same input-method-v2 / virtual-keyboard fallback as `listen --sink wayland`.
Full instructions, including the COSMIC shortcut steps and install-script
options, are in [docs/DAEMON.md](docs/DAEMON.md).

## Development and releases

TDD is mandatory here. See [AGENTS.md](AGENTS.md), [PLAN.md](PLAN.md),
[docs/PUBLISHING.md](docs/PUBLISHING.md) and the manual sign-off checklist in
[docs/manual-checks.md](docs/manual-checks.md).

Changes go through branches and PRs (`main` is protected). Publishing to
crates.io runs in the CD workflow on GitHub Release publication (or manual
`workflow_dispatch`) using the `crates.io` environment secret
`CRATES_IO_API_TOKEN`.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo test --workspace --doc
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
```

Workspace builds with `--all-features` (and `odeyoh-settings` with default
features) need `libgtk-4-dev` and `libadwaita-1-dev` in addition to the audio,
Wayland and libclang packages listed in `.github/workflows/ci.yml`.

Model tests are ignored by default:

```sh
ODEYOH_MODEL_CACHE=/path/to/models cargo test -p odeyoh-asr -- --ignored
```

## License

Code is available under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
Model weights are downloaded separately and keep their own licenses.

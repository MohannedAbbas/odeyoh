# odeyoh-cli

The `odeyoh` binary: first consumer of the core crates.

```text
odeyoh transcribe <WAV> [--lang en|es] [--engine auto|parakeet|whisper|fake]
                  [--model <PATH>] [--fake-transcript <TEXT>]
                  [--spoken-punctuation] [--json]
```

`--engine whisper` is available in builds with `--features whisper`; after
`odeyoh models install whisper` it auto-discovers the cached GGML `.bin`.
`--model <FILE>` or `ODEYOH_WHISPER_MODEL` still override. `--engine auto`
currently selects Parakeet only.

## Models

```text
odeyoh models list
odeyoh models install [parakeet|whisper]
odeyoh models verify [parakeet|whisper]
odeyoh models path [parakeet|whisper]
```

`models install whisper` downloads the pinned 574 MB GGML file and stores it as
`<cache>/whisper-large-v3-turbo-q5_0/ggml-large-v3-turbo-q5_0.bin`;
`models path whisper` prints that file path.

`models install parakeet` downloads the pinned Parakeet archive (478 MB),
verifies its SHA-256, extracts in a staging directory, verifies each model file
and atomically installs it under the cache root. The cache root is
`ODEYOH_MODEL_CACHE`, else `$XDG_CACHE_HOME/odeyoh/models`, else
`~/.cache/odeyoh/models`.

`transcribe`, `report` and `listen` auto-discover the cached model when
`--engine` is `auto`/`parakeet` and `--model` is omitted. A direct model
directory can still be supplied with `--model <DIR>` or `ODEYOH_MODEL_DIR`; this
takes precedence over the cache. Explicit `--model` directories are not
checksum-verified on load.

```sh
cargo run -p odeyoh-cli -- models install parakeet
cargo run -p odeyoh-cli -- models verify parakeet
cargo run -p odeyoh-cli -- transcribe ../fixtures/audio/en/jfk.wav --lang en --engine parakeet
```

## Daemon control

```text
odeyoh [--socket <PATH>] toggle|start|stop|cancel|status|shutdown
```

These commands talk to a running `odeyohd` over its Unix socket (default
`$XDG_RUNTIME_DIR/odeyoh/odeyohd.sock`). `toggle` is intended to be bound to a
desktop shortcut; `status` prints `idle` or `recording`; a non-ok response from
the daemon is printed as an error and exits 1. See [docs/DAEMON.md](../docs/DAEMON.md).

## Deliver (Wayland / IBus / Fcitx5 / portal)

```text
odeyoh deliver --text <TEXT> [--wait-ms 5000]
               [--method auto|input-method|virtual-keyboard|ibus|fcitx|portal]
```

- `auto` (default): tries Wayland delivery first (input-method-v2, then virtual
  keyboard), then IBus, then the Fcitx5 addon, then the RemoteDesktop portal.
- `input-method`: only `zwp_input_method_v2`; fails if no IME-aware text input
  is focused.
- `virtual-keyboard`: waits `--wait-ms` so you can focus the target (which may
  be a terminal or non-IME app), then types via generated XKB keymaps. No
  external `wtype`/`ydotool` is used.
- `ibus`: registers/switches the `odeyoh-stt` IBus engine on a running IBus
  daemon, emits `CommitText` into the focused input context, and restores the
  previous engine. Covers GNOME/IBus desktops.
- `fcitx`: binds the addon socket and waits up to `--wait-ms` for the odeyoh
  Fcitx5 addon to connect, then commits through the focused Fcitx5 input
  context. Covers KDE/Fcitx5 sessions; see
  [contrib/fcitx5/README.md](../contrib/fcitx5/README.md).
- `portal`: creates/reuses an `xdg-desktop-portal` RemoteDesktop session
  (keyboard access) and injects keysyms. The first delivery shows the desktop's
  permission dialog; see [odeyoh-portal/README.md](../odeyoh-portal/README.md).
  Keysym injection is layout/app-sensitive and is the last-resort fallback.

On success it prints `delivered`; failures exit 1 with the reason. The
virtual-keyboard path is keyboard-level input: newline sends Return, so in a
terminal it executes a line. The input-method path targets compositors exposing
`zwp_input_method_manager_v2` (COSMIC, wlroots-family). IBus requires a running
`ibus-daemon` and is verified against an isolated daemon with
`scripts/tests/ibus-live.sh`; Fcitx5 requires the odeyoh addon and is verified
against headless fcitx5 with `scripts/tests/fcitx-live.sh`. Real GNOME/KDE
desktop field validation is still pending.

```sh
# auto: click into an IME field (or any target) within 5 seconds
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --wait-ms 5000

# force the virtual-keyboard fallback: start this, then focus a terminal/text area
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" \
  --method virtual-keyboard --wait-ms 5000

# GNOME/IBus desktops (requires a running ibus-daemon)
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method ibus

# KDE/Fcitx5 desktops (requires the odeyoh Fcitx5 addon)
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method fcitx

# last-resort portal fallback (first delivery prompts for RemoteDesktop permission)
cargo run -p odeyoh-cli -- deliver --text "hola desde odeyoh" --method portal
```

## Listen and devices

```text
odeyoh devices
odeyoh listen [--lang en|es] [--engine auto|parakeet|whisper|fake] [--model <PATH>]
              [--fake-transcript <TEXT>] [--spoken-punctuation] [--once]
              [--device <ID>] [--sink stdout|wayland|ibus|fcitx|portal]
```

`listen` opens the system default input (or `--device` from `odeyoh devices`),
downmixes to mono, runs the energy VAD/endpointer with 300 ms pre-roll, resamples
each finalized utterance to canonical 16 kHz mono, transcribes it and writes the
processed text to stdout. `--once` exits after the first utterance; otherwise
Ctrl-C triggers a graceful stop: the capture loop breaks, the in-progress
utterance is flushed/transcribed, and the process exits 0. Status and stream
errors go to stderr so stdout stays clean for pipelines. `--sink wayland` sends each finalized transcript through
`odeyoh-input::WaylandTextDelivery` instead of stdout: input-method-v2 is tried
first (300 ms wait for activation), then the virtual-keyboard fallback types
into the focused app. `--sink ibus` sends each transcript through
`odeyoh-ibus::IbusTextDelivery` (requires a running IBus daemon);
`--sink fcitx` sends each transcript through `odeyoh-fcitx::FcitxTextDelivery`
(requires the odeyoh Fcitx5 addon); `--sink portal` uses the RemoteDesktop
portal (permission dialog on first utterance).

The capture + segmentation + transcription loop is covered by fast tests with
synthetic audio and a recording engine. A live microphone check passed on
2026-12-31 with 48 kHz stereo input: English and Spanish were transcribed
accurately by real Parakeet.

```sh
# dictate into the focused Wayland text field
cargo run -p odeyoh-cli -- listen --lang es --once --sink wayland
```

Examples:

```sh
# list input devices (the default is marked with *)
cargo run -p odeyoh-cli -- devices

# live dictation, stop after one utterance (uses the cached model)
cargo run -p odeyoh-cli -- listen --lang es --once
```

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

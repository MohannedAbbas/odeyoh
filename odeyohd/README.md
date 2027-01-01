# odeyohd

Resident dictation daemon for `odeyoh`. It owns the recording session (capture,
VAD, ASR, text processing and Wayland delivery) and exposes a small JSON-over-
Unix-socket control protocol so a desktop shortcut can call `odeyoh toggle`.

```text
odeyohd [--socket <PATH>] [--lang en|es] [--engine auto|parakeet|whisper|fake]
        [--model <PATH>] [--fake-transcript <TEXT>] [--spoken-punctuation]
        [--device <ID>] [--sink wayland|ibus|fcitx|portal|stdout]
```

- Default socket: `$XDG_RUNTIME_DIR/odeyoh/odeyohd.sock`.
- Default engine `auto`: cached Parakeet model (`odeyoh models install parakeet`),
  or `--model <DIR>` / `ODEYOH_MODEL_DIR`.
- `--engine whisper` requires the `whisper` feature and a GGML file; use
  `odeyoh models install whisper` (auto-discovered), or pass `--model <FILE>` /
  `ODEYOH_WHISPER_MODEL`.
- Default sink `wayland`: input-method-v2 with virtual-keyboard fallback.
  `--sink ibus` delivers through a running IBus daemon (GNOME/IBus desktops);
  `--sink fcitx` delivers through the odeyoh Fcitx5 addon (KDE/Fcitx5
  sessions); `--sink portal` uses the RemoteDesktop portal keysym fallback;
  `--sink stdout` is useful for debugging without typing into windows.
- The microphone is opened only while recording. `Stop`/`Toggle` flush the
  in-progress utterance and deliver it; `Cancel` discards it; `Shutdown` exits.
- A `FocusToken` is captured at session start; IME-aware focus changes refuse
  delivery instead of typing into a different window (non-IME terminal-to-terminal
  changes are not detectable yet).
- `contrib/systemd/odeyohd.service` runs it as a systemd user service; see
  [docs/DAEMON.md](../docs/DAEMON.md).

## Library

The crate exposes the pieces other frontends/tests can reuse:

- `Command`, `Response`, `State` — control protocol types (serde JSON, newline
  framed on the socket);
- `send_command(path, &Command)` — client used by `odeyoh toggle/status/...`;
- `DaemonServer::bind(path)` / `run(&mut Daemon)` — single-instance Unix-socket
  server (removes stale sockets, refuses a live second instance, deletes the
  socket on drop);
- `Daemon` + `CaptureBackend`/`CaptureSession`/`DaemonOptions`/`DictationSink` —
  session state machine testable with fake capture/engine/sink; sinks receive
  the session's `FocusToken` at delivery time.

```rust,no_run
use odeyohd::{Command, send_command};

let response = send_command(std::path::Path::new("/run/user/1000/odeyoh/odeyohd.sock"), &Command::Status)?;
println!("{}", response.state);
# Ok::<(), odeyohd::ControlError>(())
```

See [docs/DAEMON.md](../docs/DAEMON.md) for running it and binding a COSMIC
shortcut.

# Running `odeyohd` and binding a hotkey

`odeyohd` is a per-user resident daemon. It listens on a Unix socket (default
`$XDG_RUNTIME_DIR/odeyoh/odeyohd.sock`) and receives JSON commands from the
`odeyoh` CLI. The microphone is opened only while recording.

## Build and run

```sh
cargo build -p odeyohd -p odeyoh-cli

# use the cached Parakeet model
export ODEYOH_MODEL_CACHE=/tmp/opencode/models
./target/debug/odeyohd --lang en
# odeyohd listening on /run/user/1000/odeyoh/odeyohd.sock (lang en); press Ctrl-C to stop
```

Keep that terminal open while testing. In another terminal:

```sh
./target/debug/odeyoh status      # idle
./target/debug/odeyoh toggle      # -> recording
# focus your target, speak...
./target/debug/odeyoh toggle      # flushes the final utterance, delivers it, -> idle
./target/debug/odeyoh stop        # same as toggling off when recording
./target/debug/odeyoh cancel      # discard buffered speech, -> idle
./target/debug/odeyoh shutdown    # ask odeyohd to exit cleanly
```

Global option `--socket <PATH>` works before or after the subcommand when you
do not want the default socket:

```sh
./target/debug/odeyohd --engine fake --fake-transcript "hola" --sink stdout --socket /tmp/odeyohd.sock
./target/debug/odeyoh --socket /tmp/odeyohd.sock toggle
```

`--sink stdout` prints finalized transcripts instead of inserting them, which is
handy for debugging the daemon without a focused text field.

### GNOME / IBus

On GNOME (or any desktop running IBus), start the daemon with the IBus sink:

```sh
./target/debug/odeyohd --lang en --sink ibus
```

This registers the `odeyoh-stt` IBus engine on the session's private IBus bus
and, for each final transcript, switches to it, emits `CommitText`, and restores
your previous input engine. The IBus backend is verified against an isolated
`ibus-daemon` with a synthetic focused input context:

```sh
./scripts/tests/ibus-live.sh
```

Real GNOME/KDE desktop field validation is still pending; `odeyoh deliver
--method ibus --text "hola"` is a quick manual smoke test on a live session.

### KDE / Fcitx5

Fcitx5 has no external D-Bus commit call, so `odeyoh` ships a small Fcitx5
addon (`contrib/fcitx5/`). Build and install it once (see
[contrib/fcitx5/README.md](../contrib/fcitx5/README.md)) and restart fcitx5.
Then start the daemon with the Fcitx5 sink:

```sh
./target/debug/odeyohd --lang es --sink fcitx
```

The daemon listens on `$XDG_RUNTIME_DIR/odeyoh/fcitx5.sock`; the addon retries
that socket and commits text into the currently focused Fcitx5 input context,
refusing password/sensitive fields. Verify the protocol/addon against headless
fcitx5 without a desktop session:

```sh
./scripts/tests/fcitx-live.sh
```

Real KDE desktop field validation is still pending; `odeyoh deliver --method
fcitx --text "hola"` is a quick manual smoke test on a live session.

### Portal fallback (any desktop)

When no input-method backend is available, the daemon can use
`xdg-desktop-portal` RemoteDesktop keyboard injection:

```sh
./target/debug/odeyohd --lang en --sink portal
```

The first transcript creates a RemoteDesktop session and prompts the desktop
for remote-desktop/keyboard permission; later transcripts reuse the session.
Keysym injection is layout/app-sensitive and is the last-resort fallback. The
portal protocol is tested against a mock portal service without a dialog:

```sh
./scripts/tests/portal-live.sh
```

## One-command local install (`make install`)

From the repository root:

```sh
make install
```

This runs `scripts/install-local.sh`, which:

1. builds release `odeyohd` and `odeyoh` (`cargo build --release --locked -p odeyohd -p odeyoh-cli`);
2. installs them into `~/.local/bin` and the unit into `~/.config/systemd/user/odeyohd.service`;
3. updates `~/.config/odeyoh/odeyohd.env`, preserving other keys/comments; `--lang` writes
   `ODEYOH_LANG` and `MODEL_CACHE=/path` writes `ODEYOH_MODEL_CACHE`;
4. checks the configured cache (env file, else `~/.cache/odeyoh/models`) for Parakeet and downloads it (~478 MB) if missing;
5. stops a foreground daemon still holding the socket, reloads systemd, enables and restarts the service, and waits for `odeyoh status` to answer;
6. prints the absolute `odeyoh toggle` path to bind to a desktop shortcut.

The generated unit runs `odeyohd` without hardcoded flags; `odeyohd` reads
configuration from the environment file and CLI flags still override it.

Useful variations:

```sh
make install MODEL_CACHE=/tmp/opencode/models   # persist a custom model cache
make install ODEYOH_LANG=es                     # persist ODEYOH_LANG in the env file
make install SETTINGS=1                         # also build/install odeyoh-settings (GTK4)
make install WHISPER=1 SKIP_MODEL=1             # build optional Whisper feature, do not download
# WHISPER=1 needs libclang for whisper-rs bindgen:
#   Debian/Ubuntu/Pop!_OS: sudo apt install libclang-dev cmake build-essential
#   or: LIBCLANG_PATH=/path/to/libclang make install WHISPER=1
# SETTINGS=1 needs GTK4/libadwaita dev files:
#   Debian/Ubuntu/Pop!_OS: sudo apt install libgtk-4-dev libadwaita-1-dev
make status                                     # systemctl --user status
make logs                                       # journalctl --user -u odeyohd.service -f
make uninstall                                  # stop/disable, remove binaries + unit; keep models + env
```

`scripts/install-local.sh --help` lists the underlying flags (`--prefix`, `--unit-dir`,
`--config-dir`, `--lang`, `--model-cache`, `--whisper`, `--settings`,
`--skip-build`, `--no-start`, `--uninstall`). `make uninstall` keeps
downloaded models and `~/.config/odeyoh/odeyohd.env`.

## Settings app and environment variables

`odeyoh-settings` is an optional GTK4/libadwaita reference front-end. It shows
the live daemon indicator, Start/Stop/Cancel controls, local model status and
editable settings, restarts `odeyohd.service` after saving, and registers a
panel indicator (StatusNotifierItem) so it can be hidden/shown from the panel
and quit from the panel menu. While `odeyohd` is recording, the panel icon
swaps to the dedicated green listening icon and its tooltip says it is
listening:

```sh
make install SETTINGS=1
# then launch "odeyoh Settings" from the application menu, or:
~/.local/bin/odeyoh-settings
# or from the checkout:
cargo run -p odeyoh-settings -- --socket /tmp/odeyohd.sock --config /tmp/odeyohd.env
```

`--settings` installs the desktop entry
`~/.local/share/applications/dev.odeyoh.Settings.desktop` and its app icons
`~/.local/share/icons/hicolor/512x512/apps/dev.odeyoh.Settings.png` and
`dev.odeyoh.Settings-listening.png` (desktop entry in `contrib/desktop/`, icons
in `odeyoh-settings/assets/`) so the app appears with the odeyoh icon in the
desktop application menu; `make uninstall` removes them. Use `--desktop-dir` /
`--icon-dir` to override the target directories. If you installed the app
before these files existed, re-run `make install SETTINGS=1` or
`./scripts/install-local.sh --settings --skip-build`.

`odeyohd` accepts these environment variables (CLI flags take precedence):

| Variable | Meaning |
|---|---|
| `ODEYOH_LANG` | language hint: `en` or `es` |
| `ODEYOH_ENGINE` | `auto`, `parakeet`, `whisper` or dev-only `fake` |
| `ODEYOH_SINK` | `wayland`, `ibus`, `fcitx`, `portal` or `stdout` |
| `ODEYOH_SPOKEN_PUNCTUATION` | `true`/`false` (also `1`/`0`, `yes`/`no`, `on`/`off`) |
| `ODEYOH_MODEL` | explicit Parakeet directory or Whisper GGML file |
| `ODEYOH_DEVICE` | input device id from `odeyoh devices` |
| `ODEYOH_MODEL_CACHE` | model cache directory |
| `ODEYOH_SOCKET` | control socket path |

See [odeyoh-settings/README.md](../odeyoh-settings/README.md) for build
dependencies and details.

## Run as a systemd user service (manual steps)

```sh
cargo build --release -p odeyohd -p odeyoh-cli
install -Dm755 target/release/odeyohd ~/.local/bin/odeyohd
install -Dm755 target/release/odeyoh ~/.local/bin/odeyoh
install -Dm644 contrib/systemd/odeyohd.service ~/.config/systemd/user/odeyohd.service

# optional: point the service at a non-default model cache.
# Use a real absolute path and do not leave the value empty; if you use the
# default ~/.cache/odeyoh/models cache, skip this file.
mkdir -p ~/.config/odeyoh
printf 'ODEYOH_MODEL_CACHE=%s\n' "/tmp/opencode/models" > ~/.config/odeyoh/odeyohd.env

systemctl --user daemon-reload
systemctl --user enable --now odeyohd.service
systemctl --user status odeyohd.service
journalctl --user -u odeyohd.service -f
```

The unit (`contrib/systemd/odeyohd.service`) starts after
`graphical-session.target`, restarts on failure, reads optional environment
variables from `~/.config/odeyoh/odeyohd.env`, and runs
`~/.local/bin/odeyohd` (for example with `ODEYOH_LANG=es` and
`ODEYOH_MODEL_CACHE=/tmp/opencode/models` in the env file). If
`WAYLAND_DISPLAY` is missing from the user manager environment, run
`systemctl --user import-environment WAYLAND_DISPLAY` (or log out/in). Stop it
with `systemctl --user disable --now odeyohd.service`.

## Focus guard

At `Start`/`Toggle` (idle -> recording), the daemon asks the sink for a
`FocusToken` and keeps it for the session:

- For `zwp_input_method_v2`, an active IME-aware text input produces a token
  with the current activation generation. Every `activate`/`deactivate` changes
  state; moving between two text inputs or to a non-IME client changes the
  token.
- For the virtual-keyboard-only path there is no IME activation, so the token is
  `unfocused`.

Before delivery the sink checks the token again. If it changed, delivery is
refused (`focus changed during recording; refusing to insert text into a
different window`), recording stops, and `odeyoh status` reports the error
instead of typing into the wrong window. **Limit:** moving focus between two
non-IME clients (for example, two terminals using the virtual-keyboard fallback)
cannot be detected by this protocol and is not guarded yet.

## COSMIC shortcut

1. Open COSMIC Settings -> Keyboard -> Shortcuts -> Custom Shortcuts.
2. Add a shortcut whose command is the absolute path to the built CLI:
   `/home/mohanned/Work/rust_projects/odeyoh/target/debug/odeyoh toggle`
   (use your own checkout path; `cargo install --path odeyoh-cli` later puts
   `odeyoh` on `PATH`).
3. Choose a key, for example `Super+Alt+D`.

Then: focus the text field or terminal you want to dictate into, press the
shortcut, speak, and press it again. On the second press the daemon stops
capture, flushes the in-progress utterance, transcribes, and delivers through
`WaylandTextDelivery` (input-method-v2 first, virtual-keyboard fallback for
terminals/non-IME apps).

## Behaviour and current limits

- State is `idle` or `recording`; `Status` includes the last error (for example
  no microphone or a focus change) and returns `ok: false` while an error is
  pending.
- `Start` and `Stop` are idempotent; `Toggle` flips state.
- A second `odeyohd` on the same socket is rejected; stale socket files are
  removed on start; the socket is removed on clean exit.
- Focus changes are guarded for IME-aware Wayland inputs (see Focus guard
  above); two non-IME clients (terminals via virtual keyboard) are not
  distinguishable yet.
- The systemd user unit is in `contrib/systemd/odeyohd.service`; terminal
  execution still works for development.
- Fast tests cover the protocol, socket lifecycle, daemon state machine,
  capture failure, stop-flush, cancel, focus-token capture/failure, and binary
  start/status/shutdown with a fake engine. The live COSMIC shortcut check
  passed manually on 2026-12-31, and the systemd user service + shortcut check
  passed on 2027-01-01.

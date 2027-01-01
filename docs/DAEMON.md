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
  no microphone) and returns `ok: false` while an error is pending.
- `Start` and `Stop` are idempotent; `Toggle` flips state.
- A second `odeyohd` on the same socket is rejected; stale socket files are
  removed on start; the socket is removed on clean exit.
- The daemon currently targets Wayland (`--sink wayland` default) and has no
  focus-token lock yet: text goes to whatever is focused at delivery time.
- There is no systemd user unit yet; run it in a terminal or under your
  session's autostart for now.
- Fast tests cover the protocol, socket lifecycle, daemon state machine,
  capture failure, stop-flush, cancel, and binary start/status/shutdown with a
  fake engine. The live COSMIC shortcut check passed manually on 2026-12-31.

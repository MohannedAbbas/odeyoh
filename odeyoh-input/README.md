# odeyoh-input

Text sinks and desktop delivery backends for `odeyoh`.

## Stdout/file-style sinks

```rust
use odeyoh_core::TextSink;
use odeyoh_input::WriterSink;

let mut sink = WriterSink::new(Vec::new());
sink.deliver("hola").unwrap();
assert_eq!(sink.into_inner(), b"hola\n");
```

## Wayland: `zwp_input_method_v2`

`WaylandInputMethod` connects to the Wayland display from the environment,
binds `zwp_input_method_manager_v2` and `wl_seat`, creates an input method, and
commits arbitrary UTF-8 text via `commit_string` + `commit` (serial = number of
received `done` events). Text longer than the protocol's 4000-byte limit is
split on UTF-8 code-point boundaries (`chunk_text`). No clipboard, synthetic
keystrokes or external helper is used.

```rust,no_run
use std::time::Duration;
use odeyoh_input::WaylandInputMethod;

let mut input = WaylandInputMethod::connect()?;
input.commit_text("hola desde odeyoh", Duration::from_secs(5))?;
# Ok::<(), odeyoh_input::InputError>(())
```

`commit_text` waits for a focused Wayland text input to activate the input
method (the compositor sends `activate` + `done`). This works on compositors
exposing `zwp_input_method_manager_v2` (COSMIC, wlroots-family) and clients
supporting the Wayland input-method protocol (text-input-v3).

## Wayland: `zwp_virtual_keyboard_v1` fallback

`WaylandVirtualKeyboard` covers terminals and clients that do not activate the
input method. It generates a bounded XKB keymap for up to 51 characters
(`build_keymap`; ASCII punctuation/letters, Latin-1 names such as `ñ`, `¿`, `é`,
`¡`, and `UXXXX` Unicode keysyms for higher code points), uploads it to the
virtual keyboard, and presses/releases printable physical keycodes. It is the
same in-process approach as `wtype`, with no external helper, clipboard or
synthetic modifier keys.

- `chunk_text` splits long text for input-method commits (<=4000 UTF-8 bytes)
  without splitting a code point.
- `build_keymap` validates length/control characters and is unit-tested.
- `set_keymap` uploads a keymap without pressing keys (used by the probe).
- `wayland_probe` on COSMIC: input-method-v2 connects, virtual-keyboard-v1 is
  available, and the generated keymap (including `ñ`, `¿`, `😀`) is accepted.

`WaylandTextDelivery` combines both: use `zwp_input_method_v2` if it activates,
otherwise type with the virtual keyboard. `TextSink::deliver` gives the input
method a short 300 ms window before falling back.

**Caveat:** keyboard-level input means a newline is Return (it executes a line
in a terminal). GNOME/IBus delivery lives in `odeyoh-ibus`, KDE/Fcitx5 delivery
in `odeyoh-fcitx`, and the RemoteDesktop portal fallback in `odeyoh-portal`.

Diagnostic without typing anything (it does upload a generated keymap):

```sh
cargo run -p odeyoh-input --example wayland_probe
```

```sh
cargo test -p odeyoh-input
```

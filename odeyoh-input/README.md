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
supporting the Wayland input-method protocol (text-input-v3). Terminals/apps
without input-method support and GNOME/KDE are not covered yet; IBus/Fcitx,
portal/libei and virtual-keyboard fallbacks are later slices.

Diagnostic without typing anything:

```sh
cargo run -p odeyoh-input --example wayland_probe
```

```sh
cargo test -p odeyoh-input
```

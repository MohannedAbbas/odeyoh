# odeyoh-input

Text sinks and, later, desktop delivery backends for `odeyoh`. The first
milestone provides deterministic stdout/file-style sinks only; IBus/Fcitx,
portal/libei, wlroots and clipboard backends require the desktop target
decision and arrive in a later phase.

```rust
use odeyoh_core::TextSink;
use odeyoh_input::WriterSink;

let mut sink = WriterSink::new(Vec::new());
sink.deliver("hola").unwrap();
assert_eq!(sink.into_inner(), b"hola\n");
```

```sh
cargo test -p odeyoh-input
```

# odeyoh-fcitx

Fcitx5 text-delivery backend for `odeyoh`.

Fcitx5 has no external D-Bus call that lets another process commit text into
the focused input context, so `odeyoh` ships two halves:

- `odeyoh-fcitx` (this crate): listens on a per-user Unix socket
  (`$XDG_RUNTIME_DIR/odeyoh/fcitx5.sock`), accepts one Fcitx5 addon connection,
  and forwards commit requests;
- [`contrib/fcitx5`](../contrib/fcitx5): a small C++ Fcitx5 addon that connects
  to that socket, commits text into the currently focused Fcitx5 input context
  with `InputContext::commitString`, refuses `Password`/`Sensitive` fields, and
  reports when no input context has focus.

## Protocol

Frames are a little-endian `u32` length (tag + payload), one tag byte and the
payload bytes:

| Direction | Tag | Payload |
|---|---|---|
| addon → daemon | `H` | `u32` LE protocol version (`1`) |
| daemon → addon | `C` | UTF-8 text to commit |
| addon → daemon | `K` | status byte: `0` committed, `1` no focus, `2` secure field |

The addon retries the socket every 250 ms, so it works whether fcitx5 starts
before or after `odeyohd` / a one-shot `odeyoh deliver --method fcitx`.

## Rust API

```rust,no_run
use odeyoh_core::TextSink;
use odeyoh_fcitx::FcitxTextDelivery;

let mut delivery = FcitxTextDelivery::bind()?;
delivery.deliver("hola desde fcitx5")?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

Key methods:

- `FcitxTextDelivery::bind()` / `bind_at(path)` — bind the addon socket and
  start accepting a connection (stale socket files are replaced; regular files
  are refused);
- `wait_for_addon(timeout)` — wait for the Fcitx5 addon to connect;
- `deliver_text(text)` — send a commit and map the reply
  (`FcitxError::SecureField` / `FcitxError::NoFocus`);
- `TextSink::deliver(text)` — adapter used by `odeyohd`/`odeyoh listen`.

## Verified

- Unit tests cover frame encoding/limits/malformed input, listener lifecycle,
  stale socket replacement, multiple deliveries, secure/no-focus replies, and
  addon disconnect handling (scripted fake addon).
- `scripts/tests/fcitx-live.sh` builds the addon and runs the ignored live test
  against a headless fcitx5 (`dbus`, `dbusfrontend`, `keyboard`, `odeyoh`):
  committed text reaches the focused D-Bus input context, `SetCapability`
  password fields are refused, and delivery resumes after leaving the password
  field.

## Current limits

- Real KDE desktop field validation is still pending (the live harness uses a
  headless fcitx5 + D-Bus input context).
- Focus-change epoch guards, preedit streaming, and non-commit operations are
  not wired yet.

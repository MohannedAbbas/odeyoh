# odeyoh-ibus

IBus text-delivery backend for `odeyoh`. It speaks the IBus D-Bus protocol
directly with `zbus` 5.19.3 — no FFI, no libibus, no helper binary.

## How it works

`IbusTextDelivery`:

1. discovers the session's IBus private-bus address (`IBUS_ADDRESS`, then
   `$XDG_CONFIG_HOME/ibus/bus` or `~/.config/ibus/bus`, preferring the file for
   the current Wayland/X display);
2. serves `org.freedesktop.IBus.Factory` and `org.freedesktop.IBus.Engine` on
   that connection and calls `RegisterComponent` with the `odeyoh` component and
   engine descriptors;
3. for each delivery, reads `GetGlobalEngine`, switches to the `odeyoh-stt`
   engine, emits the engine's `CommitText` signal with the `IBusText` payload,
   and restores the user's previous engine (also when the commit fails).

`IbusTextDelivery` implements `odeyoh_core::TextSink`. It is wired into
`odeyoh deliver --method ibus`, `odeyoh listen --sink ibus`, and
`odeyohd --sink ibus`; `--method auto` tries Wayland delivery first and falls
back to IBus.

## Verified

- Unit tests cover address discovery/percent-decoding, `IBusText` /
  `IBusEngineDesc` / `IBusComponent` wire layouts, engine state, and the
  switch → commit → restore flow with a scripted fake bus.
- `scripts/tests/ibus-live.sh` runs the ignored live test against an isolated
  `ibus-daemon`, checks that `CommitText` reaches a focused input context via
  `dbus-monitor`, and verifies the previous engine is restored after two
  consecutive deliveries.

## Current limits

- Real GNOME/KDE desktop field validation is still required (the live harness
  uses an isolated IBus daemon + synthetic input context).
- Focus-change/secure-field protection for the IBus backend and preedit
  streaming are not wired yet; `--engine` GPU variants remain future work.

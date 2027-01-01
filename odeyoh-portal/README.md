# odeyoh-portal

Last-resort text delivery for `odeyoh` through the
`org.freedesktop.portal.RemoteDesktop` D-Bus portal.

It speaks the portal protocol directly with `zbus`:

1. `CreateSession` (predictable `handle_token`/`session_handle_token` request
   and session paths, subscribed to `org.freedesktop.portal.Request.Response`
   before the call);
2. `SelectDevices` with the keyboard device type only;
3. `Start` (the desktop shows its remote-desktop permission dialog on the
   first delivery);
4. for each character in the text, `NotifyKeyboardKeysym` press then release;
5. the session is reused across deliveries, closed on failure, and closed on
   drop.

## Keysym mapping

- printable Latin-1 (`U+0020..U+00FF`, including `ñ`, `¿`, `¡`, `é`) maps to
  its X11 keysym value;
- other Unicode characters map to `0x01000000 | codepoint` (for example `€`,
  emoji);
- `\n`/`\r` → Return, `\t` → Tab, backspace → BackSpace;
- other control characters fail with `PortalError::UnsupportedChar` before any
  D-Bus call, so text is never partially injected for them.

## Verified

- Unit tests cover keysym mapping, session creation/select/start ordering,
  session reuse, cancellation/failure cleanup and retry, notify failure
  recovery, empty text, drop cleanup, and `TextSink` error mapping with a
  scripted fake bus.
- `scripts/tests/portal-live.sh` starts a private `dbus-run-session`, serves a
  mock `org.freedesktop.portal.Desktop` `RemoteDesktop` object, and verifies the
  real zbus path: request handles and `Response` signals, keyboard-only
  `SelectDevices`, a rejected `Start` retry with a fresh session, session reuse,
  and the exact `NotifyKeyboardKeysym` press/release sequence for Spanish text.

## Limits

- The portal injects keysyms, not atomic text commits: receiver layouts,
  active input methods, modifier races and app key handling can still affect
  delivery (unlike the IBus/Fcitx input-method backends).
- The first delivery requires the user to approve the desktop's RemoteDesktop
  permission dialog.
- Session persistence (`restore_token`/`persist_mode`) and focus guards are not
  implemented yet; real GNOME/KDE portal validation is still pending.

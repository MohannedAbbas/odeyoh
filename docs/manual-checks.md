# Manual checks and sign-off

Some behavior cannot be judged by the fast test suite: real microphones,
compositor/desktop field behavior, panel UX and speech quality by ear. This
document records the checklist for those checks and the human sign-off.

Fast/automated evidence lives in CI (T1) and the gated scripts under
`scripts/tests/` (`ibus-live.sh`, `fcitx-live.sh`, `portal-live.sh`) plus the
T2 nightly model tests (`.github/workflows/model-tests.yml`).

## Sign-off log

| Date | Environment | Check | Result | Notes |
|---|---|---|---|---|
| 2026-12-31 | COSMIC Wayland, dev machine | Live microphone capture + real Parakeet, English & Spanish | **Passed** | 48 kHz stereo capture; English and Spanish utterances transcribed accurately; user confirmed. |
| 2026-12-31 | COSMIC Wayland, dev machine | `odeyoh deliver` via `zwp_input_method_v2` | **Passed** | Text inserted into the focused app; user confirmed. |
| 2026-12-31 | COSMIC Wayland, dev machine | `odeyoh deliver --method virtual-keyboard` fallback | **Passed** | Text including `ñ` and `¿` typed into a non-IME target; user confirmed. |
| 2026-12-31 | COSMIC Wayland, dev machine | `odeyohd` resident daemon + COSMIC shortcut (`odeyoh toggle`) | **Passed** | Manual toggle dictation passed; user confirmed. |
| 2027-01-01 | COSMIC Wayland, dev machine | systemd user unit + `odeyohd.env` + shortcut dictation | **Passed** | Service enabled/active; env file fixed to a real model cache; dictation worked; user confirmed. |
| pending | COSMIC Wayland, dev machine | Settings app: app-menu entry/icon, panel indicator, hide-to-panel, green listening icon, Save & restart | **Pending** | Checklist below; desktop entry/icon/panel fixes merged (PRs #22–#25 and #27), needs final human sign-off after 0.4.0 install. |
| pending | GNOME (IBus) | Real desktop IBus commit + previous-engine restore + secure-field behavior | **Pending** | Protocol verified against isolated `ibus-daemon` via `scripts/tests/ibus-live.sh`; real GNOME field validation pending. |
| pending | KDE Plasma (Fcitx5) | Real desktop Fcitx5 addon commit + password-field refusal | **Pending** | Addon/protocol verified against headless fcitx5 via `scripts/tests/fcitx-live.sh`; real KDE field validation pending. |
| pending | Any desktop | Real `xdg-desktop-portal` RemoteDesktop permission dialog + keysym delivery | **Pending** | Protocol verified against mock portal via `scripts/tests/portal-live.sh`; real portal interaction pending. |

## Settings app and panel checklist (COSMIC)

After installing/reinstalling with `make install SETTINGS=1` and restarting
**odeyoh Settings**:

- [ ] **odeyoh Settings** appears in the application menu with the odeyoh icon.
- [ ] Opening the app shows the live daemon status (Ready / Recording / error /
      not running).
- [ ] Start/Stop and Cancel buttons control `odeyohd`.
- [ ] Starting dictation from the desktop shortcut while the app window is
      hidden swaps the panel icon to the green **listening** artwork; stopping
      restores the normal icon.
- [ ] Panel menu has Open settings / Start or stop dictation / Cancel dictation
      / Quit; left-clicking the panel icon shows the window.
- [ ] Closing the window or using **Hide to panel** hides it without quitting;
      **Quit** from the panel menu exits.
- [ ] Launching the app again while hidden focuses the existing window and
      does not create a duplicate panel icon.
- [ ] Changing settings (for example language or spoken punctuation) and
      clicking **Save & restart odeyohd** persists `~/.config/odeyoh/odeyohd.env`
      and restarts the service.
- [ ] Model status rows update after installing/removing Parakeet or Whisper.

## Speech quality / microphone checklist

- [ ] English and Spanish recordings with accents, `ñ`, `¿¡`, numbers, currency
      and technical terms transcribe accurately with the default Parakeet model.
- [ ] Optional Whisper model produces accurate English and Spanish output and
      latency is acceptable.
- [ ] Spoken punctuation and vocabulary replacements behave as configured.
- [ ] First syllable is not clipped (pre-roll) and final speech is flushed on
      stop / Ctrl-C.

## Input-method / fallback checklist

- [ ] Wayland input-method-v2 inserts correct UTF-8 in browser, GTK, Qt and
      COSMIC text fields.
- [ ] Wayland virtual-keyboard fallback works in terminals/non-IME fields.
- [ ] IBus (English/Spanish) commit restores the previous engine and refuses
      password fields where supported.
- [ ] Fcitx5 addon commits into the focused context and refuses
      `Password`/`Sensitive` fields.
- [ ] Portal fallback requests RemoteDesktop keyboard permission once and
      injects text into the focused field.
- [ ] Focus changes during recording are refused instead of typing into the
      wrong window.

## Recording a sign-off

Add a row to the sign-off log with date, environment/desktop, exact build or
version, result (Passed/Failed), and a short note. Failures should reference the
PR/issue that fixes them before marking the check passed.

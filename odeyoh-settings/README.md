# odeyoh-settings

Optional GTK4/libadwaita reference settings and indicator app for `odeyoh`.

It is a small desktop surface over the same `odeyohd` control socket used by
the `odeyoh` CLI:

- live daemon indicator (Ready / Recording / Dictation error / not running);
- Start/Stop, Cancel and Refresh controls;
- Parakeet and Whisper model status and cache directory;
- edit `odeyohd` settings in `$XDG_CONFIG_HOME/odeyoh/odeyohd.env` and restart
  `odeyohd.service`;
- panel indicator (StatusNotifierItem / system tray) with Open, Start/stop,
  Cancel and Quit actions, plus **Hide to panel** / close-to-panel behavior;
- copy the desktop-shortcut command (`odeyoh toggle`).

The GUI is not required for dictation; the CLI, daemon, IBus/Fcitx5 engines
and portal fallback work on their own.

## Panel indicator / minimize to panel

While the app is running it registers a StatusNotifierItem icon in the
desktop's status area/panel using the odeyoh icon:

- while `odeyohd` is recording (started from the app, the panel menu or the
  desktop shortcut), the panel icon swaps to the dedicated listening artwork
  (`dev.odeyoh.Settings-listening`, green background), the title becomes
  `odeyoh (recording)`, and the tooltip says it is listening; it turns back to
  the normal icon when recording stops;
- left-click the panel icon to show/focus the settings window;
- launching the app again while it is hidden in the panel shows the existing
  window instead of creating a second indicator;
- menu: **Open settings**, **Start / stop dictation**, **Cancel dictation**,
  **Quit**;
- the header-bar minimize-to-panel button hides the window without quitting;
- closing the window while the panel icon is active also hides it instead of
  quitting — use **Quit** in the panel menu to exit;
- if the desktop has no `org.kde.StatusNotifierWatcher` (COSMIC/KDE normally
  provide one; GNOME needs an AppIndicator extension), the app still works but
  closing the window exits normally and the panel icon is unavailable
  (a warning is printed to stderr).

## Build and run

Building needs GTK4 and libadwaita development files:

```sh
# Debian/Ubuntu/Pop!_OS
sudo apt install libgtk-4-dev libadwaita-1-dev
# Fedora
sudo dnf install gtk4-devel libadwaita-devel
# Arch
sudo pacman -S gtk4 libadwaita

cargo run -p odeyoh-settings
```

If `odeyohd` runs with a non-default socket or you want to edit another env
file, pass `--socket` / `--config`:

```sh
cargo run -p odeyoh-settings -- \
  --socket /tmp/odeyohd.sock \
  --config /tmp/odeyohd.env
```

Install it with the local install script (optional; the default install stays
CLI/daemon-only):

```sh
make install SETTINGS=1
make install SETTINGS=1 SKIP_MODEL=1
```

`scripts/install-local.sh --settings` builds and installs
`~/.local/bin/odeyoh-settings`, the application-menu entry
`~/.local/share/applications/dev.odeyoh.Settings.desktop`, and both app icons
`~/.local/share/icons/hicolor/512x512/apps/dev.odeyoh.Settings.png` and
`dev.odeyoh.Settings-listening.png` (from `odeyoh-settings/assets/`); launch
**odeyoh Settings** from the application menu and `make uninstall` removes all
of them. The script preflights `pkg-config --exists gtk4 libadwaita-1` and
prints distro hints if the development packages are missing.

## Settings written to `odeyohd.env`

The app writes the same systemd `EnvironmentFile` read by
`odeyohd.service`. Known keys:

| Key | Values |
|---|---|
| `ODEYOH_LANG` | `en`, `es` |
| `ODEYOH_ENGINE` | `auto`, `parakeet`, `whisper` |
| `ODEYOH_SINK` | `wayland`, `ibus`, `fcitx`, `portal`, `stdout` |
| `ODEYOH_SPOKEN_PUNCTUATION` | `true`, `false` |
| `ODEYOH_MODEL` | optional Parakeet directory or Whisper GGML file |
| `ODEYOH_DEVICE` | optional input device id from `odeyoh devices` |
| `ODEYOH_MODEL_CACHE` | optional model cache directory |

Comments and unknown keys in the file are preserved. `Save & restart odeyohd`
runs `systemctl --user restart odeyohd.service`; if the restart fails the file
is still saved and the UI shows the error toast.

## Tests

The GTK widget code is a thin boundary layer; behavior lives in testable
modules:

```sh
cargo test -p odeyoh-settings --lib
cargo clippy -p odeyoh-settings --all-targets --all-features -- -D warnings
```

Unit tests cover env-file parsing/rendering (including quoting, comments,
unknown keys, duplicate keys and invalid values), settings application with a
fake service controller, daemon response/error mapping, socket client round
trip, model status summaries, tray menu/activate actions, recording/idle tray
state switching, ARGB icon pixmap conversion, idle/listening artwork decoding
and tray metadata. A live GUI check against a running `odeyohd` is a manual
check (see `PLAN.md`).

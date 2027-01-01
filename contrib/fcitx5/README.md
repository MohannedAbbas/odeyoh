# odeyoh Fcitx5 addon

Small Fcitx5 addon that lets `odeyohd` / `odeyoh listen --sink fcitx` /
`odeyoh deliver --method fcitx` commit transcripts into the focused Fcitx5
input context.

The addon connects to `$XDG_RUNTIME_DIR/odeyoh/fcitx5.sock` (retrying every
250 ms), handles commit requests, refuses `Password`/`Sensitive` fields, and
uses the standard Fcitx5 `InputContext::commitString` API. It depends only on
`Fcitx5Core` (no DBus module dependency).

## Build and install

On Debian/Ubuntu/Pop!_OS:

```sh
sudo apt install cmake g++ libfcitx5core-dev fcitx5
cmake -S contrib/fcitx5 -B build/fcitx5 -DCMAKE_BUILD_TYPE=Release
cmake --build build/fcitx5
sudo cmake --install build/fcitx5
```

Restart fcitx5 after installing (or log out/in) so it loads the addon:

```sh
fcitx5-remote -r    # or: killall fcitx5 && fcitx5 -d
```

Then start the daemon with `odeyohd --sink fcitx` or smoke-test with:

```sh
odeyoh deliver --method fcitx --text "hola desde fcitx5"
```

## Live test (no system install required)

```sh
./scripts/tests/fcitx-live.sh
```

The script builds the addon into a temporary directory, starts a headless
`fcitx5` with the addon in a private `dbus-run-session`, runs the ignored live
test (`CommitString` delivery + password-field refusal), and cleans up. If
fcitx5 is not installed system-wide but unpacked elsewhere, point
`FCITX5_ROOT=/path/to/usr` at the prefix containing `bin/fcitx5`, `include/`
and `lib/`.

# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) with the
usual `0.x` caveat: APIs may change between minor versions until 1.0.

## [Unreleased]

### Added

- Package and docs.rs metadata for all 13 workspace crates: explicit
  `readme = "README.md"`, `keywords`, `categories`, existing
  `repository.workspace = true`, and `[package.metadata.docs.rs]
  all-features = true`; enforced by
  `odeyoh_cli/tests/publish_order.rs` (`every_workspace_crate_has_docs_and_package_metadata`).
- Publish dry-run gate: new `scripts/publish-dry-run.sh` (`make publish-dry-run`)
  runs `cargo publish --dry-run --locked` for every crate in publish order
  (enforced by `publish_dry_run_script_covers_the_publish_order`) and runs in
  CD release verification. Verified locally for all 13 crates.
- Moved `odeyoh-settings` icon assets from `contrib/desktop/` into
  `odeyoh-settings/assets/` so they are included in the published crate
  tarball (`include_bytes!` paths stay inside the package); the dry-run caught
  and verified this fix.

- `odeyoh-settings` recording indicator: while `odeyohd` is recording (toggled
  from the shortcut, app, or panel menu), the StatusNotifierItem swaps to the
  dedicated listening icon (`odeyoh-settings/assets/dev.odeyoh.Settings-listening.png`,
  bright green background, installed as `dev.odeyoh.Settings-listening`) and
  switches its title to `odeyoh (recording)` with a "Recording — listening for
  dictation" tooltip; it returns to the normal icon when recording stops.
  Both `IconName` and the 64/32px `IconPixmap` swap so COSMIC and other tray
  hosts render the listening artwork. Daemon status polling is now 500 ms so
  shortcut toggles update the panel promptly. Also fixed single-instance
  activation to present the existing window instead of opening another
  window/tray indicator.
- `odeyoh-settings` panel indicator: registers a StatusNotifierItem icon
  (`ksni` 0.3.9, blocking/async-io, no tokio) with the odeyoh icon, left-click
  to show the window, and menu actions **Open settings**, **Start / stop
  dictation**, **Cancel dictation**, **Quit**. A header-bar hide-to-panel
  button and close-to-panel behavior keep the app running while the indicator
  is registered; without a StatusNotifierWatcher the app falls back to normal
  close-to-quit behavior.
- New `odeyoh-settings` crate: optional GTK4/libadwaita reference settings and
  indicator app (`odeyoh-settings` binary). Shows daemon Ready/Recording/error
  status over the existing control socket, Start/Stop/Cancel/Refresh controls,
  Parakeet/Whisper model cache status, a copyable hotkey command, and editable
  `odeyohd.env` settings (language, engine, sink, spoken punctuation, model,
  device, model cache) with `Save & restart odeyohd`. GTK UI code is a thin
  boundary; config/daemon/model logic is unit-tested.
- `odeyohd` now reads settings from environment variables (`ODEYOH_LANG`,
  `ODEYOH_ENGINE`, `ODEYOH_SINK`, `ODEYOH_SPOKEN_PUNCTUATION`,
  `ODEYOH_MODEL`, `ODEYOH_DEVICE`, `ODEYOH_SOCKET`) with CLI flags taking
  precedence. `scripts/install-local.sh` writes `--lang`/`--model-cache` into
  `odeyohd.env` while preserving other keys/comments, the systemd unit no
  longer hardcodes `--lang en`, and `--settings`/`make install SETTINGS=1`
  optionally builds/installs the settings app. Added shell regression test
  `scripts/tests/install-local-env.sh`.
- Publish order/CI/CD/package-manifest lists now include the 13th crate
  `odeyoh-settings`; CI/CD install GTK4/libadwaita development packages for
  `--all-features` builds; coverage excludes the GTK UI boundary; semver
  excludes the unpublished `odeyoh-settings` until its first release.

### Changed

- Faster CI tests/coverage: unit and integration tests now run once under
  `cargo-llvm-cov` in the renamed `Tests + coverage` job instead of separate
  `cargo test --lib --bins` / `--test '*'` steps plus two coverage runs.
  `scripts/coverage.sh` writes `target/llvm-cov/coverage.lcov` and
  `coverage-summary.json`; `scripts/coverage_summary.py` evaluates pure >= 90%
  and workspace >= 80% thresholds from the single JSON report (thresholds
  unchanged); pull requests additionally enforce >= 80% changed-lines coverage
  with `diff-coverage` (`cargo install diff-coverage --locked`). Added
  `scripts/tests/coverage-summary.sh`; doc tests stay in `T0/T1 fast checks`.
- Semver checks now cover every workspace crate, including the newly published
  `odeyoh-ibus`, `odeyoh-fcitx` and `odeyoh-portal` packages.

### Fixed

- Install the `odeyoh Settings` desktop entry and its icons
  (`contrib/desktop/dev.odeyoh.Settings.desktop` +
  `odeyoh-settings/assets/dev.odeyoh.Settings.png` +
  `odeyoh-settings/assets/dev.odeyoh.Settings-listening.png` →
  `~/.local/share/applications/` and
  `~/.local/share/icons/hicolor/512x512/apps/`) with
  `make install SETTINGS=1` / `install-local.sh --settings`, so the settings
  app appears with the odeyoh icon in the application menu and can show the
  green listening icon in the panel; uninstall removes them too. Added
  `--icon-dir` and updated the install-script regression test.

## [0.3.1] - 2027-01-02

### Added

- 0.3.1 release: publishes all twelve workspace crates, including the first
  crates.io releases of `odeyoh-ibus`, `odeyoh-fcitx` and `odeyoh-portal`; adds
  IBus/Fcitx5/RemoteDesktop delivery backends and the CI coverage/semver gates.
  (The earlier `v0.3.0` tag/release was created before the version bump and
  failed verification without publishing; GitHub's immutable-release rule
  prevents reusing that tag name.)
- New `odeyoh-ibus` crate: pure-Rust `zbus` 5.19.3 IBus backend (IBus private-bus
  address discovery with display preference and percent-decoded sockets;
  `IBusComponent`/`IBusEngineDesc`/`IBusText` GVariant encoding;
  `Factory`/`Engine` objects with focus and content-type state). `IbusTextDelivery`
  registers the `odeyoh-stt` engine, switches global engine per delivery, emits
  `CommitText`, and restores the previous engine (including after commit
  failure) while tracking the last known user engine.
- CLI/daemon integration: `odeyoh deliver --method ibus` (also `auto` fallback
  when Wayland is unavailable), `odeyoh listen --sink ibus`, and
  `odeyohd --sink ibus`; publish order includes `odeyoh-ibus` before `odeyohd`
  and `odeyoh-cli`, CI/CD package-manifest loops and docs updated.
- Live IBus verification harness `scripts/tests/ibus-live.sh` + ignored
  `odeyoh-ibus/tests/live_ibus.rs`: against an isolated `ibus-daemon`, registers
  the component/engine, delivers `CommitText` to a focused input context
  (observed with `dbus-monitor`), and restores the previous engine across two
  consecutive deliveries. Real GNOME/KDE desktop field validation remains
  pending.
- Workspace MSRV raised from Rust 1.85 to 1.87 for the patched `zbus` 5.19.3
  line (fixes the recent `zbus`/`zvariant` denial-of-service advisories).
- New `odeyoh-fcitx` crate + `contrib/fcitx5` Fcitx5 addon: clean-room
  length-prefixed Unix-socket protocol (hello/commit/reply), `FcitxTextDelivery`
  listener/delivery (`bind`, `wait_for_addon`, `deliver_text`,
  `deliver_text_wait`, `TextSink`), and a C++ addon that reconnects to
  `$XDG_RUNTIME_DIR/odeyoh/fcitx5.sock`, commits via
  `InputContext::commitString`, refuses `Password`/`Sensitive` fields, and
  reports no focused field. Wired into `odeyoh deliver --method fcitx` (and
  `auto` fallback chain Wayland → IBus → Fcitx), `listen --sink fcitx`, and
  `odeyohd --sink fcitx`; `odeyoh-ibus` rejects Fcitx5's IBus bus marker so
  auto selection moves to the Fcitx backend. Publish order/CI/CD/doc lists
  updated.
- Live Fcitx5 verification: `scripts/tests/fcitx-live.sh` builds the addon,
  starts headless fcitx5 (`dbus`, `dbusfrontend`, `keyboard`, `odeyoh`) in an
  isolated `dbus-run-session`, delivers `CommitString` to a focused input
  context, checks password-field refusal and resumed delivery, and cleans up.
  Real KDE desktop field validation remains pending.
- New `odeyoh-portal` crate: last-resort `xdg-desktop-portal` RemoteDesktop
  backend over `zbus` (`CreateSession` → `SelectDevices(keyboard)` → `Start`,
  lazy session creation/reuse, `NotifyKeyboardKeysym` press/release injection
  for ASCII/Latin-1/Unicode/special keys with unsupported-control pre-check,
  session close on failure/drop). Wired into `odeyoh deliver --method portal`
  (`auto`: Wayland → IBus → Fcitx → portal), `listen --sink portal`, and
  `odeyohd --sink portal`; publish order/CI/CD/doc lists updated.
- Mock RemoteDesktop portal live test (`scripts/tests/portal-live.sh`): runs on
  a private session bus, verifies predictable request handles and `Response`
  signals, keyboard-only device selection, cancelled `Start` retry with a fresh
  session, session reuse across deliveries, and the keysym press/release
  sequence. Real desktop portal permission/field validation remains pending.
- CI quality gates: added `Coverage` and `Semver checks` jobs.
  `scripts/coverage.sh` (`make coverage`) enforces >= 90% lines for
  `odeyoh-core` + `odeyoh-text` and >= 80% workspace lines with documented
  Wayland/CPAL/model-adapter boundary exclusions (measured 96.9% pure / 82.3%
  workspace). Added targeted unit tests for IBus engine callbacks/error
  classification, portal result/error helpers, and `odeyohd` engine/sink
  selection. Semver job runs `cargo-semver-checks` 0.52.0 against the
  published 0.2.0 crates.io baseline (excluding the three not-yet-published
  delivery backend crates). The RustSec audit job now requests `checks: write`
  so its check-run publication works on `main` pushes.

## [0.2.0] - 2027-01-01

### Added

- 0.2.0 release: publishes all nine workspace crates, including `odeyohd` for
  the first time; builds remain CPU-only (Parakeet default, optional Whisper).
- Initial workspace scaffold, each crate in its own top-level subfolder.
- `odeyoh-core`: languages, canonical `PcmAudio`, transcripts, `AsrEngine`,
  `TextSink`, and `ScriptedAsrEngine` behind `test-util`.
- `odeyoh-audio`: WAV decode (PCM16/24/32, float32), stereo downmix, sinc
  resampling to canonical 16 kHz mono.
- `odeyoh-audio::Segmenter`: energy VAD/endpointer with pre-roll, hysteresis,
  minimum speech duration, trailing-silence finalization, max-length splitting
  and flush-at-end-of-stream.
- `odeyoh-audio` capture: CPAL input enumeration (`list_input_devices`) and
  default/named input capture (`start_input`) with downmix callback,
  `downmix_interleaved`, and `CaptureHandle`/`CaptureFormat`.
- `odeyoh-models`: curated catalog (`find_model("parakeet")`), pinned archive
  and per-file SHA-256/size verification, cache resolution
  (`ODEYOH_MODEL_CACHE` → `XDG_CACHE_HOME` → `HOME`), streaming download with
  progress, safe tar.gz extraction (rejects symlinks and traversal), atomic
  staging install, idempotent reinstall, and `ModelStore::verify`.
- CLI `odeyoh models list|install|verify|path`; `transcribe`, `report` and
  `listen` auto-discover the cached Parakeet model, with `--model` /
  `ODEYOH_MODEL_DIR` still overriding.
- Graceful Ctrl-C in continuous `odeyoh listen`: the capture loop checks an
  interrupt flag on 50 ms receive timeouts, flushes the in-progress utterance
  and exits 0; covered by unit tests with a scripted capture loop.
- Optional `whisper` feature in `odeyoh-asr` / `odeyoh-cli`: `WhisperEngine`
  wrapping whisper.cpp GGML models (`whisper-rs`), `--engine whisper` with
  `--model <FILE>` or `ODEYOH_WHISPER_MODEL`, gated real-model threshold tests.
- T2 nightly GitHub Actions workflow for real Parakeet and Whisper tests, with
  model caching and pinned Whisper checksum.
- Unit-test modules for previously only integration-tested internals:
  language parsing, audio RMS/ms conversion and mono downmix, text
  whitespace/spacing/openers/vocabulary edge cases, WER edit distance/error-rate
  edges, and model archive hashing/file hashing.
- CD pipeline (`.github/workflows/cd.yml`): on GitHub Release publication (or
  manual dispatch) it verifies the release tag against the workspace version,
  runs format/clippy/all-features tests/doctests/docs and package-manifest
  checks, then publishes crates in dependency order from the `crates.io`
  environment using `CRATES_IO_API_TOKEN`. Added `scripts/publish-crates.sh`
  (skips already-published versions, retries registry propagation) and
  `docs/PUBLISHING.md`; CI also runs `cargo package --list --locked` checks.
- Package metadata: repository URL corrected to
  `https://github.com/MohannedAbbas/odeyoh`.
- Fixed crates.io publish order: `odeyoh-eval` now precedes `odeyoh-asr`
  because `odeyoh-asr` has dev-dependencies on `odeyoh-eval` and
  `odeyoh-audio`. Added `odeyoh-cli/tests/publish_order.rs`, which validates
  that the publish script covers all workspace members and places every
  normal/dev/build workspace dependency before its dependent.
- Publish script now retries crates.io `429 Too Many Requests` rate limits
  (60 s default, configurable for tests) in addition to index-propagation
  retries. Added `scripts/tests/publish-crates-rate-limit.sh` fake-cargo
  regression test, run in CI and CD verification.
- New `odeyohd` crate: resident dictation daemon with `Daemon` session state
  machine, injectable `CaptureBackend`, JSON-over-Unix-socket `Command`/
  `Response` protocol, `DaemonServer` (single instance, stale-socket cleanup,
  socket removal on exit), CPAL capture backend, Parakeet/Whisper/fake engine
  selection and Wayland/stdout sinks.
- CLI control commands `odeyoh toggle|start|stop|cancel|status|shutdown` with
  global `--socket <PATH>`; documented COSMIC shortcut workflow in
  `docs/DAEMON.md`. All 8 crates at 0.1.0 were published to crates.io via CD.
- Manual daemon/hotkey check (user-confirmed, 2026-12-31, COSMIC): resident
  `odeyohd` with a COSMIC shortcut bound to `odeyoh toggle` passed the manual
  dictation test.
- Focus guard: `odeyoh-input::FocusToken` tracks `zwp_input_method_v2`
  activation generation; `WaylandTextDelivery::commit_text_if_focused` refuses
  delivery with `FocusChanged` if focus moved; `odeyohd::DictationSink` passes
  the token captured at recording start to delivery. Daemon tests cover token
  capture at start and focus-failure stop/report; non-IME terminal-to-terminal
  focus changes remain unguarded.
- Systemd user unit `contrib/systemd/odeyohd.service` plus install/run
  instructions in `docs/DAEMON.md` (graphical-session target, restart on
  failure, optional `~/.config/odeyoh/odeyohd.env`).
- Manual systemd user service check (user-confirmed, 2027-01-01, COSMIC):
  `odeyohd.service` enabled/running; COSMIC shortcut dictation worked
  perfectly after pointing `ODEYOH_MODEL_CACHE` at the real model cache.
- Whisper model catalog entry: `whisper-large-v3-turbo-q5_0` (alias `whisper`,
  MIT, 574,041,195 B, pinned SHA-256) with single-file layout support in
  `odeyoh-models`; `odeyoh models install/path/verify whisper`, auto-discovery
  in `transcribe`/`listen`/`odeyohd` when `--engine whisper` is selected.
  Verified fresh install, checksum verification, and real Whisper
  transcription without `--model`.
- CI: explicit `Unit tests` (`cargo test --workspace --all-features --lib
  --bins`) and `Integration tests` (`--test '*'`) steps, plus a Trivy
  filesystem security scan job (`aquasecurity/trivy-action@v0.36.0`, Trivy
  v0.77.0) covering vulnerabilities, misconfigurations and secrets at
  HIGH/CRITICAL with unfixed findings ignored.
- Local one-command install: `Makefile` targets `install`, `uninstall`,
  `status`, `logs` wrapping `scripts/install-local.sh`. `--whisper` now
  preflights libclang (auto-detects common `/usr/lib/llvm-*/lib` paths) and
  prints distro-specific install hints instead of failing inside bindgen. `make install` builds
  release binaries, installs `odeyohd`/`odeyoh` to `~/.local/bin`, installs the
  systemd user unit, preserves or writes the model-cache env file, downloads
  Parakeet when missing, stops a foreground daemon holding the socket, enables
  and restarts the service, and waits for `odeyoh status`. Verified end-to-end
  with `make install` on COSMIC; isolated install/uninstall paths tested with
  `--skip-build --skip-model --no-start`.
- Wayland text delivery backend in `odeyoh-input`: `WaylandInputMethod` using
  `zwp_input_method_v2` (`commit_string` + `commit`, serial from `done`
  events), UTF-8-safe 4000-byte chunking, activation wait with timeout, and
  `TextSink` implementation (2 s wait). Tested chunking + error paths; probe
  connects to COSMIC and binds `zwp_input_method_manager_v2`.
- CLI `odeyoh deliver --text <TEXT> [--wait-ms N]` and
  `odeyoh listen --sink stdout|wayland`. `listen --sink wayland` builds the sink
  before opening the microphone so unsupported Wayland sessions fail early.
- Native Wayland virtual-keyboard fallback in `odeyoh-input`:
  `WaylandVirtualKeyboard` over `zwp_virtual_keyboard_v1` with generated XKB
  keymaps (`build_keymap`, up to 51 chars: ASCII names, Latin-1 names incl.
  `ñ/¿/é/¡`, `UXXXX` Unicode keysyms), printable physical evdev codes and
  press/release events; no external `wtype`/`ydotool`, no clipboard.
- `WaylandTextDelivery`: prefers `zwp_input_method_v2`, falls back to the
  virtual keyboard when no IME text input activates (300 ms window for sinks,
  configurable wait for `deliver`). `--method auto|input-method|virtual-keyboard`
  on `odeyoh deliver`. Safe `wayland_probe` example uploads a keymap without
  pressing keys; COSMIC accepts it.
- `odeyoh-asr`: `ParakeetEngine` adapter (int8 ONNX via `transcribe-rs`) with
  model/threshold tests and a real-model test gated by `ODEYOH_MODEL_CACHE`.
- `odeyoh-text`: English/Spanish deterministic pipeline, spoken punctuation,
  Spanish `¿`/`¡` openers, vocabulary replacements.
- `odeyoh-eval`: normalized WER/CER metrics, `FixtureManifest` TOML parsing
  and `Fixture::evaluate` (thresholds + key-term checks).
- `odeyoh-input`: `WriterSink`/stdout sinks; desktop delivery backends pending.
- `odeyoh-cli`: `odeyoh transcribe <wav>` with fake and Parakeet engines,
  plain/JSON output, English/Spanish language parsing.
- `odeyoh report`: evaluates all manifest fixtures with `--predictions <JSON>`
  or real Parakeet (`--model`), prints PASS/FAIL lines or JSON, and exits 1 on
  any threshold/key-term failure.
- `odeyoh listen`: captures the microphone, segments speech with pre-roll/VAD,
  resamples each utterance to 16 kHz mono, transcribes and prints processed
  text; `--once` stops after one utterance. `odeyoh devices` lists input
  devices. Loop tested with synthetic chunks + recording engine.
- WAV fixtures with provenance in `fixtures/manifest.toml`: English JFK clip
  (public domain) and Spanish Lingua Libre clip (CC0-1.0, 48 kHz resample case).
- TDD-style SDLC in `AGENTS.md` and `PLAN.md`; T0/T1 CI workflow and audit job.

### Verified

- Fast suite passes without models, network, microphone or sleeps.
- Real Parakeet TDT 0.6B v3 int8 run on 2026-12-31: WER 0.0 / CER 0.0 on both
  fixtures; ~241–268 ms (English) and ~112–116 ms (Spanish) inference on the dev
  machine.
- Fresh `odeyoh models install parakeet` download on 2026-12-31: archive and all
  files verified, followed by successful auto-discovered transcription.
- Manual live microphone check (user-confirmed, 2026-12-31): 48 kHz stereo
  capture, English and Spanish dictated with real Parakeet, both accurate.
- Real Whisper `ggml-large-v3-turbo-q5_0.bin` threshold test on 2026-12-31:
  WER 0.0 / CER 0.0 on both fixtures (~6 s per clip on CPU).
- Manual Wayland delivery check (user-confirmed, 2026-12-31, COSMIC):
  `odeyoh deliver --text "hola desde odeyoh"` succeeded, and three
  `odeyoh listen --lang en|es --once --sink wayland` runs delivered transcripts
  into focused text fields.
- Manual virtual-keyboard check (user-confirmed, 2026-12-31, COSMIC):
  `odeyoh deliver --text "hola desde virtual keyboard, con ñ y ¿qué tal?" --method virtual-keyboard --wait-ms 5000`
  typed the text, including `ñ` and `¿`, into a focused terminal/non-IME target.

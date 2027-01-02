# odeyoh — project plan

Research snapshot: 2026-12-31. Working name: `odeyoh`.

## 1. Bottom line

The generic "offline push-to-talk dictation app for Linux" is already a crowded market. Handy has ~44.5k GitHub stars, Hex ~12.7k, and I found 20+ active projects in the space, including several Rust-native ones. Offline ASR, Wayland fallbacks, model pickers, custom vocabulary, meeting modes, and LLM cleanup are all commoditized.

The durable gap is not another transcript box. It is **reliable text delivery and desktop integration**:

- getting text into the right app, at the right cursor, on GNOME, KDE, wlroots and X11;
- without `wtype`/`ydotool`/`xdotool` setup, clipboard races, focus theft, dropped characters, or silent failures;
- without demanding keylogging-level permissions from the app;
- and in a form other projects and distros can reuse.

**Recommendation:** build `odeyoh` as a **Linux speech-input layer**, not just an app:

1. `odeyoh-input` — a reusable Rust crate and delivery contract for Linux text insertion, with capability probing, verified delivery, focus locking and honest fallbacks.
2. `odeyohd` + `odeyoh` CLI — local audio capture, local ASR, utterance state, and the daemon other apps/frontends talk to.
3. A small **reference dictation app** built on the layer, so the project is tangible to users and forces the layer to be good.
4. If we want a user-facing wedge from day one, pick one vertical (for example Arabic/English code-switching) and make it excellent on top of the same layer.

The layer is the moat. The app is the proof.

### Locked decisions (2026-12-31)

1. **Core first.** Build reusable crates and libraries before the desktop app; publish early so other people can build on them.
2. **English and Spanish first.** Scope ASR and text handling to `en` + `es` until the core is solid.
3. **Solo developer + AI collaborator.** No team; scope, review and testing discipline must compensate.
4. **Desktop targets deferred.** Choose GNOME/KDE/wlroots/X11 priorities later; keep the core independent of that choice.

Consequence: **v0.1 of the project is a set of crates plus a thin CLI, not a GUI.** The desktop input layer remains the long-term differentiator, but the first milestone proves audio → ASR → text on English and Spanish.

### Repository layout (locked)

The workspace root is this folder. Each crate lives in its **own top-level subfolder** (not under a `crates/` directory):

```text
odeyoh/
  Cargo.toml                 # workspace
  AGENTS.md                  # TDD working agreement
  PLAN.md
  fixtures/                  # WAV fixtures + manifest.toml
  odeyoh-core/               # types, traits, contracts (no I/O)
  odeyoh-audio/              # WAV decode, canonical 16 kHz mono, resampling
  odeyoh-asr/                # engine facade + feature-gated Parakeet
  odeyoh-models/             # catalog, cache, checksums, downloader/installer
  odeyoh-text/               # English/Spanish text pipeline, vocabularies
  odeyoh-eval/               # WER/CER + evaluation helpers
  odeyoh-input/              # sinks + Wayland IM / virtual-keyboard delivery
  odeyoh-ibus/               # IBus D-Bus engine/component delivery backend
  odeyoh-fcitx/              # Fcitx5 addon socket server/delivery (addon in contrib/fcitx5)
  odeyoh-portal/             # xdg-desktop-portal RemoteDesktop keysym fallback
  odeyohd/                   # resident daemon + Unix control socket
  odeyoh-settings/           # optional GTK4/libadwaita settings/indicator app
  odeyoh-cli/                # `odeyoh` binary + daemon control client
  .github/workflows/ci.yml   # T0/T1 checks
```

Later crates (`odeyohd`, `odeyoh-ibus`, `odeyoh-fcitx`, `odeyoh-settings`) follow the same pattern.

### Implementation status (2026-12-31)

- [x] Workspace, per-crate subfolders, license files, CI workflow, TDD working agreement.
- [x] `odeyoh-core`: language parsing, canonical `PcmAudio`, transcript/request types, `AsrEngine`, `TextSink`, feature-gated `ScriptedAsrEngine`.
- [x] `odeyoh-audio`: WAV decode, stereo downmix, sinc resampling, 16 kHz mono canonicalization, real 16 kHz and 48 kHz fixtures.
- [x] `odeyoh-asr`: `ParakeetEngine` (int8 ONNX via `transcribe-rs`), unit tests plus gated real-model threshold test.
- [x] `odeyoh-text`: English/Spanish deterministic pipeline, spoken punctuation, `¿`/`¡` openers, vocabulary.
- [x] `odeyoh-eval`: normalized WER/CER, manifest parsing and fixture threshold/key-term checks.
- [x] `odeyoh-input`: `WriterSink`/stdout sinks.
- [x] `odeyoh-cli`: `transcribe` with fake and Parakeet engines, plain/JSON output.
- [x] `odeyoh report`: PASS/FAIL report over `fixtures/manifest.toml` from predictions JSON or real Parakeet; JSON output and exit code 1 on failure.
- [x] Real Parakeet baseline (2026-12-31): WER 0.0 / CER 0.0 on both checked-in fixtures; English 241–268 ms, Spanish 112–116 ms inference on the dev machine.
- [x] Pre-roll, VAD/endpointing and max-length segmentation (`odeyoh_audio::Segmenter`), tested with synthetic bursts, hysteresis, chunked streaming and flush.
- [x] Microphone capture via CPAL (`list_input_devices`, `start_input`, `CaptureHandle`) and `odeyoh listen` / `odeyoh devices`; loop covered by synthetic-audio tests + recording engine.
- [x] Manual live-microphone check (2026-12-31, user): 48 kHz stereo capture; English ("Checking, checking, one two...") and Spanish ("Buenos días..." / "Uno, dos, tres") transcribed accurately by real Parakeet; user confirmed results.
- [x] `odeyoh-models`: curated Parakeet catalog, pinned archive/file SHA-256 + sizes, safe tar.gz extraction, atomic staging, cache resolution (`ODEYOH_MODEL_CACHE` → `XDG_CACHE_HOME` → `HOME`), download progress, idempotent install, verify; fresh real download tested.
- [x] CLI `odeyoh models list|install|verify|path`; auto-discovery of the cached Parakeet model in `transcribe`, `report`, `listen`; `--model` / `ODEYOH_MODEL_DIR` overrides.
- [x] Graceful Ctrl-C for continuous `odeyoh listen`: interrupt flag checked on 50 ms receive timeouts, in-progress utterance flushed/transcribed, exit 0; tested via scripted capture-loop unit tests (manual live Ctrl-C check still useful).
- [x] Optional `whisper` feature: `WhisperEngine` over whisper.cpp GGML via `whisper-rs`; CLI `--engine whisper --model <FILE>` / `ODEYOH_WHISPER_MODEL`; missing-model and feature-disabled errors tested; real `ggml-large-v3-turbo-q5_0.bin` test passed WER/CER 0.0 on both fixtures on 2026-12-31 (~6 s/clip CPU).
- [x] T2 nightly workflow `.github/workflows/model-tests.yml`: caches/verifies Parakeet + Whisper models and runs gated threshold tests and fixture report; CI T1 now installs `libclang-dev`/`cmake` for `--all-features`.
- [x] Wayland text delivery backend (`odeyoh-input::WaylandInputMethod`) via `zwp_input_method_v2`: connection/registry binding, seat input method, activation wait, `commit_string` + `commit` with serial from `done` events, UTF-8-safe 4000-byte chunking, `TextSink` impl. `wayland_probe` connects on COSMIC and binds `zwp_input_method_manager_v2`.
- [x] CLI `odeyoh deliver --text <TEXT> [--wait-ms N]` and `odeyoh listen --sink stdout|wayland`; error paths tested; `listen` fails before opening the mic if Wayland is unavailable.
- [x] Manual local-Wayland check (2026-12-31, user, COSMIC): `odeyoh deliver --text "hola desde odeyoh"` printed `delivered` and inserted into the focused app; `odeyoh listen --lang en|es --once --sink wayland` ran three times (English and Spanish) and delivered transcripts into the focused text field.
- [x] Virtual-keyboard fallback (`WaylandVirtualKeyboard`): `zwp_virtual_keyboard_v1`, generated XKB keymaps (unit-tested ASCII/Latin-1/Unicode/control/limits), printable physical keycodes, 51-char batches, no external helper. `WaylandTextDelivery` prefers input-method-v2 then falls back; `deliver --method auto|input-method|virtual-keyboard`; `listen --sink wayland` auto-falls back. `wayland_probe` confirms COSMIC accepts a generated keymap (including `ñ`, `¿`, `😀`) without pressing keys.
- [x] Manual virtual-keyboard check (2026-12-31, user, COSMIC): `odeyoh deliver --text "hola desde virtual keyboard, con ñ y ¿qué tal?" --method virtual-keyboard --wait-ms 5000` typed the text (including `ñ` and `¿`) into the focused terminal/non-IME target; user confirmed "it worked".
- [x] Unit-test modules added across `odeyoh-core` (language parsing), `odeyoh-audio` (RMS/ms conversion/mono downmix), `odeyoh-text` (whitespace/spacing/openers/vocabulary), `odeyoh-eval` (edit distance/error-rate edges), `odeyoh-models` (archive/file hashing).
- [x] CD pipeline (`.github/workflows/cd.yml`): release verification (tag/version check, fmt, clippy, all-features tests, doctests, docs, package manifests) then crates.io publish job in `environment: crates.io` with `CARGO_REGISTRY_TOKEN: ${{ secrets.CRATES_IO_API_TOKEN }}`; `scripts/publish-crates.sh` publishes in dependency order with idempotent re-run and retry; `docs/PUBLISHING.md` documents release flow; CI verifies `cargo package --list --locked`.
- [x] CD/unit-test PR merged; release `v0.1.0` started publishing: `odeyoh-core`, `odeyoh-models`, `odeyoh-audio` reached crates.io.
- [x] Fixed publish order failure: `odeyoh-asr` dev-depends on `odeyoh-eval` (and `odeyoh-audio`), so `odeyoh-eval` now publishes before `odeyoh-asr`; added `publish_order.rs` test that checks all normal/dev/build workspace dependencies and workspace membership.
- [x] Order-fix PR #4 merged; re-run CD published `odeyoh-eval`, `odeyoh-text`, `odeyoh-asr`, `odeyoh-input`; `odeyoh-cli` hit crates.io `429 Too Many Requests` ("published too many new crates") after the burst of 7 new crates.
- [x] Publish script now retries `429` rate limits (60 s default, configurable for tests); added `scripts/tests/publish-crates-rate-limit.sh` fake-cargo regression test and wired it into CI/CD verification.
- [x] Rate-limit PR #5 merged; CD re-run succeeded; all 8 crates at 0.1.0 are on crates.io (including `odeyoh-cli`).
- [x] Daemon slice: new `odeyohd` crate with `Daemon` session state machine, injectable `CaptureBackend`, JSON Unix-socket protocol, `DaemonServer` single-instance/stale-socket cleanup, CPAL capture backend, Parakeet/Whisper/fake engines, Wayland/stdout sinks; CLI `toggle|start|stop|cancel|status|shutdown` with `--socket`; unit/integration tests with fake audio/engine/sink plus binary start/status/shutdown test.
- [x] Publish order includes `odeyohd` before `odeyoh-cli`; `publish_order.rs` now validates 9 members; CI/CD package-list loops updated.
- [x] Manual daemon/hotkey check (2026-12-31, user, COSMIC): PR #6 merged; resident `odeyohd` + COSMIC shortcut bound to `odeyoh toggle` passed manual dictation test; user confirmed "manual test passed".
- [x] Systemd user unit `contrib/systemd/odeyohd.service` + `docs/DAEMON.md` install/run instructions (graphical-session target, Restart=on-failure, optional env file).
- [x] Focus guard: `odeyoh-input::FocusToken` (IME activation generation), `commit_text_if_focused` refuses delivery on focus change, `odeyohd::DictationSink` passes the token captured at Start to delivery; daemon tests cover capture-at-start and focus-failure stop/report. Non-IME terminal-to-terminal focus remains unguarded.
- [x] Manual systemd user service check (2027-01-01, user, COSMIC): service enabled/active, COSMIC shortcut dictation worked perfectly after fixing the env file (`ODEYOH_MODEL_CACHE` had been written empty; now points at a real cache).
- [x] Whisper catalog + installer: `whisper-large-v3-turbo-q5_0` (alias `whisper`, MIT, pinned URL/SHA-256), `ModelLayout::SingleFile` for direct GGML files, `artifact_path`/alias metadata, CLI/daemon auto-discovery for `--engine whisper` (explicit `--model`/`ODEYOH_WHISPER_MODEL` still override); fresh 574 MB install + verification + real Whisper transcription without `--model` tested.
- [x] Local install tooling: `Makefile` (`install`, `uninstall`, `status`, `logs`) + `scripts/install-local.sh`; one-go release build, binary/unit install, model-cache handling, optional Parakeet download, foreground-daemon shutdown, service enable/restart and readiness check. Verified with isolated install/uninstall and a real `make install` on COSMIC. `WHISPER=1` preflights libclang (auto-detects standard LLVM paths, otherwise prints distro hints).
- [x] CI hardening: split fast tests into explicit unit (`--lib --bins`) and integration (`--test '*'`) steps; added Trivy filesystem scan job (`vuln,misconfig,secret`, HIGH/CRITICAL, ignore-unfixed, exit 1 on findings) alongside RustSec audit.
- [x] Version bump to 0.2.0 across `[workspace.package]` and `[workspace.dependencies]`; added `workspace_dependency_versions_match_the_workspace_version` in `odeyoh-cli/tests/publish_order.rs`, release notes/CHANGELOG and README/PUBLISHING docs updated.
- [x] v0.2.0 tagged and released; CD published all nine crates including `odeyohd` at 0.2.0.
- [x] IBus backend (`odeyoh-ibus`, pure Rust `zbus`, clean-room protocol): IBus private-bus address discovery (env/XDG config, display preference, percent-decoded sockets), `IBusComponent`/`IBusEngineDesc`/`IBusText` GVariant encoding, `Factory`/`Engine` objects with focus and content-type state, connect/register, per-delivery switch → `CommitText` → previous-engine restore (also on commit failure). Wired into `odeyoh deliver --method ibus|auto`, `listen --sink ibus`, `odeyohd --sink ibus`; publish order/docs/CI package lists include `odeyoh-ibus`. Verified with isolated `ibus-daemon` + synthetic focused input context (`scripts/tests/ibus-live.sh`): component/engine accepted, real `CommitText` forwarded to the focused context, previous engine restored after two consecutive deliveries. Real GNOME/KDE desktop field validation and IBus focus/secure-field guards remain pending.
- [x] Fcitx5 backend (`odeyoh-fcitx` + `contrib/fcitx5` addon): clean-room length-prefixed socket protocol (hello/commit/reply), listener thread with single addon connection, `FcitxTextDelivery` (`bind`/`bind_at`, `wait_for_addon`, `deliver_text`, `deliver_text_wait`, `TextSink`), C++ Fcitx5 addon that reconnects to `$XDG_RUNTIME_DIR/odeyoh/fcitx5.sock`, commits via `InputContext::commitString`, refuses `Password`/`Sensitive` fields, and reports no-focus. Wired into `odeyoh deliver --method fcitx|auto`, `listen --sink fcitx`, `odeyohd --sink fcitx`; IBus address discovery rejects Fcitx5's `fcitx_random_string` bus marker; publish order/docs/CI package lists include `odeyoh-fcitx`. Verified end-to-end with headless fcitx5 5.1.7 + `scripts/tests/fcitx-live.sh`: addon loaded/connected, `CommitString` delivered to a focused D-Bus input context, password field refused, normal delivery resumed after leaving it. Real KDE desktop field validation remains pending.
- [x] Portal/RemoteDesktop fallback (`odeyoh-portal`): creates a `RemoteDesktop` session (`CreateSession` → `SelectDevices(keyboard)` → `Start`), reuses it across deliveries, closes it on failure/drop, and injects each character as a keysym press/release (`NotifyKeyboardKeysym`) with Unicode/Latin-1/special-key mapping and control-character pre-validation. Wired into `odeyoh deliver --method portal|auto`, `listen --sink portal`, `odeyohd --sink portal`; publish order/docs/CI package lists include `odeyoh-portal`. Verified against a mock RemoteDesktop portal on a private session bus (`scripts/tests/portal-live.sh`): request handles/Response signals, keyboard-only SelectDevices, Start cancellation retry, session reuse, keysym press/release sequence. Real desktop portal permission/field validation remains pending.
- [x] Quality gates in CI: new `Coverage` job (`scripts/coverage.sh` / `make coverage`) enforcing >= 90% lines for pure crates `odeyoh-core` + `odeyoh-text` and >= 80% workspace lines (desktop/runtime boundaries—Wayland/virtual-keyboard, CPAL capture, Parakeet/Whisper adapters—excluded from the fast-suite gate because they are covered by live scripts/gated model tests). Measured 96.9% pure and 82.3% workspace with 4439 covered lines after adding targeted tests for IBus engine callbacks, error classification and daemon engine/sink selection.
- [x] Semver gate in CI: `cargo-semver-checks` job (0.52.0) compares published crates against the 0.2.0 crates.io baseline; not-yet-published backends (`odeyoh-ibus`, `odeyoh-fcitx`, `odeyoh-portal`) are excluded until their first release. Verified locally: workspace check passes (208 checks per published crate) with and without `--all-features`.
- [x] Version bump to 0.3.0 merged; fixed `Security audit` job permission (`checks: write`) so the action can publish its check run on `main` pushes. The earlier manual `v0.3.0` GitHub Release/tag failed verification because Cargo.toml was still 0.2.0 and no crates were published; GitHub's immutable-release rule now rejects reusing `v0.3.0` even after deleting the failed release/tag, so the release is re-cut as `0.3.1` (same content).
- [x] Version bump to 0.3.1 across `[workspace.package]`, `[workspace.dependencies]`, Cargo.lock, CHANGELOG, README, PUBLISHING, fcitx addon default and PLAN.
- [x] `v0.3.1` tagged/released (GitHub release 2027-01-02); CD run `53223670948` succeeded and published all 12 crates at `0.3.1`, including the first crates.io releases of `odeyoh-ibus`, `odeyoh-fcitx` and `odeyoh-portal`. Removed the three semver excludes now that they have a published baseline.
- [x] Reference settings/indicator app (`odeyoh-settings`): optional GTK4/libadwaita window on top of the `odeyohd` control socket with live status indicator, Start/Stop/Cancel controls, model cache status, copyable hotkey command, editable `odeyohd.env` settings with service restart, and a StatusNotifierItem panel indicator (show/focus on click, start/stop/cancel/quit menu, hide-to-panel/close-to-panel, swaps to the dedicated green listening icon while `odeyohd` is recording with 500 ms status polling). Supporting daemon/install work: `odeyohd` honors `ODEYOH_LANG`/`ODEYOH_ENGINE`/`ODEYOH_SINK`/`ODEYOH_SPOKEN_PUNCTUATION`/`ODEYOH_MODEL`/`ODEYOH_DEVICE`/`ODEYOH_SOCKET` env vars (CLI flags win), the systemd unit runs `odeyohd` without hardcoded flags, and `make install SETTINGS=1` installs the app plus the `odeyoh Settings` desktop entry (`~/.local/share/applications/dev.odeyoh.Settings.desktop`) and 512×512 app icon (`~/.local/share/icons/hicolor/512x512/apps/dev.odeyoh.Settings.png`). Unit tests cover config env-file parse/render/apply, daemon status mapping, socket round-trip, model summaries and daemon env resolution; shell test covers install env-file preservation, desktop entry and uninstall; GTK UI boundary excluded from coverage. New crate `odeyoh-settings` added to publish order/CI/CD and temporarily excluded from semver until its first release.
- [x] Docs.rs metadata + publish dry-run: all 13 crates declare explicit `readme = "README.md"`, `keywords`, `categories`, inherited `repository`, and `[package.metadata.docs.rs] all-features = true`; metadata enforced by `odeyoh-cli/tests/publish_order.rs`. Added `scripts/publish-dry-run.sh` (`make publish-dry-run`) in publish order (enforced by test and wired into CD verification); local dry-run passed for all 13 crates. Dry-run caught that `odeyoh-settings` icon `include_bytes!` paths escaped the package root; moved icons to `odeyoh-settings/assets/` and re-verified packaging.
- [x] Faster CI tests + coverage: unit/integration tests now run once under `cargo-llvm-cov` in the `Tests + coverage` job instead of separate `cargo test` steps plus two coverage runs; `scripts/coverage.sh` writes `target/llvm-cov/coverage.lcov` and `coverage-summary.json`, and `scripts/coverage_summary.py` checks pure >= 90% / workspace >= 80% from one run (thresholds unchanged). PRs additionally run `diff-coverage` >= 80% changed-lines coverage (`cargo install diff-coverage --locked`); added `scripts/tests/coverage-summary.sh`; doc tests remain in `T0/T1 fast checks`. Local verification: 265 non-doc tests passed under cargo-llvm-cov + 11 doc tests, pure 96.90%, workspace 84.58%.
- [ ] Next: T2 nightly workflow polish; manual GUI check against a running `odeyohd` on COSMIC (screenshot/UX sign-off pending).

---

## 2. Landscape

Traction is GitHub stars on 2026-12-31; it measures attention, not quality or reliability.

| Project | License / stack | Traction | Strength | Opening / limit |
|---|---|---:|---|---|
| **Handy** | MIT; Rust + Tauri/React | ~44.5k | Huge community, cross-platform, forkable, broad model catalog via `transcribe.cpp` | Linux is explicitly "limited"; relies on `wtype`/`dotool`/`ydotool`; overlay disabled by default on Linux; shortcuts configured in the desktop. [README](https://github.com/cjpais/Handy) |
| **Hex** | MIT; Rust; cross-platform | ~12.7k | Very polished; many models, streaming default for English, vocabulary, per-app output, meetings, CLI, local API, MCP; portal-based Linux support | Does not take pull requests; live typing is lab/experimental and wlroots-only; GNOME/KDE fall back to paste; diarization and OpenAI-compatible endpoints are open requests. [Linux docs](https://github.com/anomalyco/hex/blob/dev/docs/linux.md) |
| **Voxtype** | MIT; Rust; Linux-first | ~2.0k | Single binary, native GGUF engine lineup, meeting mode, active development, compositor-friendly CLI | Still an app that shells out to an injection chain (`wtype` → `dotool` → `ydotool` → clipboard); optional cloud upsell. [README](https://github.com/peteonrails/voxtype) |
| **Myna** | AGPL-3.0; Rust client + Python inference server; snaps | ~308 | Canonical-backed; uses IBus/Fcitx input-method commit rather than key injection; strict confinement; Ubuntu tech preview | Ubuntu/Xubuntu/Kubuntu-centric; AGPL; snap-first; still a technology preview. [README](https://github.com/canonical/myna) |
| **Speech Note** | MPL-2.0; C++/Qt | ~1.75k | Long-lived, Flathub, notes + STT/TTS/translation, many engines | Note-taking app first; active-window typing on Wayland needs `ydotool`; heavy. [README](https://github.com/mkiol/dsnote) |
| **Vocalinux** | AGPL-3.0; Python/GTK | ~1.1k | Broad packaging, IBus + RemoteDesktop portal + injection fallbacks, active | Python runtime; still depends on multiple helper paths; live streaming is weak/open. [README](https://github.com/VocaHQ/vocalinux) |
| **hyprwhspr** | MIT; Python | ~1.3k | Linux-first, fast feature cadence, audio ducking, modes, hooks | Python; helper-based insertion; more app than infrastructure. [README](https://github.com/goodroot/hyprwhspr) |
| **Dettivo** | GPL-3.0; Rust daemon + Qt/QML | new/small | Strong architecture: daemon + typed contracts, local cleanup tagger, meetings, MCP; Linux-first | No Flatpak/Snap in v1 by design because the sandbox fights virtual keyboards/uinput/sockets; Omarchy/Hyprland-first; does not take code contributions. [STRATEGY](https://github.com/gmickel/dettivo-linux/blob/main/STRATEGY.md) |

Long tail: Vinput (~716 stars, Fcitx/IBus), VocoType (~326, Chinese IBus/Fcitx), Whisrs (~193, Rust), Dabri (~138, Go, Flathub), plus Utter, Speed of Sound, Sorime, whisper-ime, voiceio, Fono, Voxkey and many weekend-sized daemons. Several already implement streaming pre-edit, code-aware formatting, diarization, MCP/REST, or Flatpak portals.

**Implication:** "open-source, Linux-native, Rust, offline, local models, Wayland" is table stakes, not a differentiator. Shipping the 30th dictation app would be a feature race we do not need to enter.

---

## 3. What is already commoditized

- Local ASR with Whisper, Parakeet, Canary, Cohere, Qwen3-ASR, etc.
- Push-to-talk and toggle hotkeys.
- Per-desktop fallback chains (`wtype`, `ydotool`, `dotool`, `xdotool`, clipboard).
- Model downloaders and GPU/CPU selection.
- Custom words, simple replacements, spoken punctuation.
- Meeting transcription, timestamps, exports, basic diarization.
- Optional LLM cleanup.
- A tray icon, settings window, and a GNOME Shell extension.

Do not compete on these in v1.

---

## 4. The real gaps, ranked

### Gap 1 — Text delivery is still the product (highest priority)

Every app has the same horror stories. Handy's tracker has reports of:

- GNOME/KDE Wayland silently receiving nothing while the log says success ([#2275](https://github.com/cjpais/Handy/issues/2275), [#2723](https://github.com/cjpais/Handy/issues/2723));
- the wrong backend being offered on the wrong desktop ([#2006](https://github.com/cjpais/Handy/issues/2006));
- overlays stealing focus so the paste lands in the wrong place ([#2739](https://github.com/cjpais/Handy/issues/2739));
- dropped capitals or wrong characters with direct typing ([#1661](https://github.com/cjpais/Handy/issues/1661));
- socket-path and daemon mismatches for `ydotool` ([#2079](https://github.com/cjpais/Handy/issues/2079)).

Why it is hard:

- `wtype` works only where the compositor exposes the virtual-keyboard protocol (wlroots family, niri, COSMIC); GNOME/Mutter and KDE/KWin do not.
- GNOME/KDE need the RemoteDesktop/GlobalShortcuts portals or `ydotool`/`dotool` through `/dev/uinput`; portals are keymap-oriented and not a universal arbitrary-Unicode path.
- IBus/Fcitx input-method commit is the most correct route for arbitrary Unicode and streaming pre-edit, but it has to coexist with the user's input method, restore state, and handle apps that do not use the framework.
- Clipboard paste is the universal last resort, but it touches the clipboard, has per-app chords, races, and focus timing.
- `/dev/uinput` is effectively keylogging-level access and should not be the default.

No shared, conformance-tested, vendor-neutral layer owns this. Each app reimplements its own fallback chain and mostly tests helper exit codes rather than actual delivery.

### Gap 2 — No neutral, distro-grade, sandbox-friendly input service

- Canonical's Myna shows the IBus/Fcitx approach works, but it is Ubuntu-centric and a tech preview.
- Dettivo explicitly defers Flatpak/Snap because the sandbox fights virtual keyboards, uinput and Unix sockets.
- Canonical's own Flatpak research found IBus inside a sandbox is possible, but the grants needed expose the whole IBus bus (which sees every IM client's text) plus the PipeWire socket; there is no microphone portal.
- GNOME/KDE portals make a sandboxed app possible on those desktops, but wlroots portals are not equivalent, and `uinput` is not portal-mediated.

A permissively licensed, vendor-neutral daemon + crate that distros can ship and other apps can embed is still missing.

### Gap 3 — Streaming, finality and editability are fragmented

Streaming pre-edit exists (Myna, VocoType, Sorime, whisper-ime, Utter, voiceio, voice-typing-linux, Hex Labs), but it is not a solved cross-desktop contract:

- many apps still transcribe only after release;
- Hex's live typing is wlroots-only and not verified on a real compositor;
- IBus/Fcitx pre-edit works on GNOME/KDE but only when the input method is in the middle;
- focus loss, stale partials, revision ordering, final full-utterance decode, undo, and "replace my last insertion" are handled inconsistently.

A clear utterance/revision/focus contract that works with IBus/Fcitx and fallbacks would be genuinely useful.

### Gap 4 — Vertical language and terminology gaps

- Arabic↔English and other code-switched speech now has strong open models (QwenCleo, Jais-ASR, fine-tuned Whisper variants), but general dictation apps are English/European-first and treat language as a single setting.
- Mixed-script text needs bidi-aware pre-edit/commit, dialect selection, and technical-term preservation. Model support exists; product-level support is thin.
- Technical vocabulary, names, and code identifiers remain weak across the board. "Custom vocabulary" is usually an initial prompt or post-hoc replacement.
- LLM polish is common but can change meaning; deterministic, protected-token cleanup (as Dettivo is doing with its local tagger) is the safer direction.

This is the strongest candidate for a user-facing wedge, but it is a different bet from the infrastructure play.

### Gap 5 — Shared measurement

"Works on Wayland" usually means "a helper was installed", not "text was verified to arrive in the target app". A public conformance and benchmark suite for delivery, latency and accuracy would be valuable to the whole ecosystem and would make our claims credible.

---

## 5. Strategic options

| Option | What it is | Assessment |
|---|---|---|
| **A. Speech-input layer + reference app** | Reusable Rust crate/daemon for capture → ASR → verified delivery; thin dictation client on top | **Recommended.** Attacks the structural gap; every other app is a potential consumer; fits permissive open source; differentiates on reliability, not model count. Hard systems work. |
| **B. Vertical dictation app** | e.g. local Arabic/English code-switching dictation on Linux, with bidi-safe input and domain vocabulary | Good if we have a personal/community tie to the language pair. Clear user pain and measurable quality. Risk: Handy/Hex can add the feature; smaller market. Best combined with A. |
| **C. Developer voice input** | Code-aware dictation for editors/terminals/agents | Crowded already: Hex per-app output/scripts, Fono, voiceio, Whisptastic, code-dictator, and more. Weak differentiation. |
| **D. Meetings / captions / notes** | Meeting capture, diarization, summaries, search | Crowded: Hex, Dettivo, Voxtype, Speech Note, YazSes. High compute and integration cost. Avoid in v1. |

**Chosen direction: A, executed core-first.** Publish the reusable speech core (audio → ASR → text) first, then add the delivery layer and a reference app. B is deferred until the layer works; with English and Spanish as the first languages, a later code-switching vertical remains possible. If we only build B without A, we are a feature; if we build A without a real consumer, we risk invisible infrastructure. The CLI and eval harness are the first consumers.

Pitch:

> `odeyoh` is the Linux speech-input layer: a local daemon and reusable Rust crate that capture speech, run local ASR, and deliver text through the desktop's native input methods — safely, verifiably, on GNOME, KDE, wlroots and X11. The reference app is a dictation client; other apps embed the layer.

---

## 6. End-state product definition (what the core is building toward)

Core-first v0.1 is a set of libraries plus a CLI. The following is the desktop product those libraries must eventually make possible; it is not the first release.

### End-state user promise

- Hold or toggle a key, speak, and text appears in the focused app.
- No `wtype`, `ydotool`, `xdotool` or `dotool` to install.
- No clipboard race; no stuck modifiers; no text in the wrong window.
- Works in browsers, Electron apps, GTK/Qt apps, LibreOffice, VS Code and common terminals.
- Text streams as an underlined pre-edit while speaking; a full-utterance decode commits the final text.
- Local by default; no telemetry; no cloud upsell; no network after model download.
- Honest failure: if delivery cannot be verified, `odeyoh` says so and offers copy-to-clipboard rather than claiming success.

### End-state surfaces

- `odeyohd`: user daemon, systemd user unit, D-Bus + Unix socket control API.
- `odeyoh`: CLI (`dictate`, `status`, `doctor`, `transcribe`, `models`, `vocab`).
- IBus engine + Fcitx5 addon: commit and pre-edit through the input-method stack.
- Optional GTK4/libadwaita settings app (not required to dictate).
- Optional non-focus-stealing overlay later; sound cues and notifications are enough for the first app release.

### Explicit non-goals (core v0.1 and beyond)

- Meetings, diarization, summaries.
- TTS, translation, read-aloud.
- Cloud ASR or LLM rewriting.
- A 70-model catalog. Curate 2–3 model families and do them well.
- Our own inference runtime/kernels.
- Mobile or non-Linux platforms.
- A custom hotkey daemon; use compositor bindings and portals.

---

## 7. Architecture

```text
 microphone / PipeWire
          │
          ▼
 ┌──────────────────┐    ┌──────────────────┐    ┌──────────────────┐
 │ odeyoh-audio     │───▶│ odeyoh-asr       │───▶│ odeyoh-text      │
 │ capture, pre-roll│    │ isolated workers │    │ vocab, profiles  │
 │ VAD, resample    │    │ model lifecycle  │    │ safe cleanup     │
 └──────────────────┘    └──────────────────┘    └────────┬─────────┘
                                                          │ utterance / revisions /
                                                          │ focus token
                                                          ▼
 ┌────────────────────────────────────────────────────────────────────┐
 │ odeyohd: session state machine, D-Bus + Unix socket, cancellation  │
 └───────────────────────────────┬────────────────────────────────────┘
                                 │
                                 ▼
 ┌────────────────────────────────────────────────────────────────────┐
 │ odeyoh-input: probe → choose route → deliver → verify → fallback   │
 │  IBus/Fcitx commit · RemoteDesktop/libei · input-method-v2 /      │
 │  virtual-keyboard · XTEST · optional opt-in uinput · clipboard     │
 └────────────────────────────────────────────────────────────────────┘
                                 │
                                 ▼
                          focused application

 CLI · settings app · other apps · IBus/Fcitx engines · overlays
                         all talk to odeyohd
```

### Core-first build order

Each crate must be publishable and useful on its own, with its own README, example and tests. Keep the dependency graph acyclic and shallow.

| Order | Crate | What it does now | Depends on |
|---:|---|---|---|
| 0 | `odeyoh-core` | Shared types and contracts: utterance, segment, partial/final with revisions, language, focus token, sink/delivery traits, error model. No I/O, no async runtime. | — |
| 1 | `odeyoh-audio` | WAV decode, mono/16 kHz conversion, resampling, mic capture (CPAL first, native PipeWire later), pre-roll, VAD/endpointing. | `odeyoh-core` |
| 2 | `odeyoh-asr` | Opinionated facade over existing engines (`transcribe-rs` for Parakeet/Whisper, feature-gated), model manifest/checksums, `en`/`es` presets, worker lifecycle. **Do not rebuild an inference runtime or a generic engine zoo; `transcribe-rs` and `voxora-*` already exist.** | `odeyoh-core` |
| 3 | `odeyoh-text` | Language profiles for English and Spanish: punctuation, accents/ñ/¿¡, numbers/currency, spoken punctuation, vocabulary, protected terms, deterministic transforms. | `odeyoh-core` |
| 4 | `odeyoh` facade + `odeyoh-cli` | First consumer: `transcribe <file> --lang en|es`, `listen`, `models`, `devices`, JSON output. Forces the libraries to be usable. | 1–3 |
| 5 | `odeyoh-eval` | Fixtures, WER/CER, latency and resource reports. Can start dev-only; publish once stable. | 1–3 |
| 6 | `odeyoh-input` | Delivery contract plus simple sinks (stdout/file/clipboard) first; desktop adapters later. | `odeyoh-core` |
| 7 | `odeyohd`, IM engines, settings, overlay | Daemon and desktop surfaces. | all |

### Crates / components

| Component | Responsibility |
|---|---|
| `odeyoh-input` | Text-delivery API, capability probing, focus token, verified delivery, fallback policy, backend adapters. Usable as a library without the daemon. **Build after the speech core, but define its trait in `odeyoh-core` from day one.** |
| `odeyoh-core` | Utterance state machine, revisioned partial/final events, cancellation, error model, language/sink contracts. No I/O. |
| `odeyoh-audio` | PipeWire-native capture (CPAL/ALSA fallback), device hotplug, pre-roll ring buffer, resampling, VAD/endpointing. |
| `odeyoh-asr` | Engine trait + process-isolated workers. Integrate existing runtimes (`transcribe-rs`/`transcribe.cpp`, `whisper-rs`, `sherpa-rs`); do not write a runtime from scratch. Pin model hashes and licenses. |
| `odeyoh-text` | Deterministic formatting, protected tokens, vocabulary/hotwords, per-app profiles (terminal vs prose), optional local-only rewrite off by default. |
| `odeyohd` | Resident daemon, systemd user unit, single instance, model manager, D-Bus and Unix-socket API. |
| `odeyoh-settings` | Optional GTK4/libadwaita reference settings/indicator app over the Unix control socket; no webview runtime. |
| `odeyoh-ibus` | Passive IBus engine in pure Rust via `zbus`: `CommitText`, `UpdatePreeditText`, focus/content-type handling; never logs keys; restores the previous engine. |
| `odeyoh-fcitx` | Small Fcitx5 addon sharing the daemon socket; coexists with the user's current input method. |
| `odeyoh` CLI | Scriptable control and diagnostics (`doctor` prints a capability matrix). |
| `odeyoh-settings` | Optional GTK4/libadwaita app; no webview runtime. |

### Delivery policy

Choose the route by **live capability probe + text content + focus state**, never by a static list of installed binaries:

1. **IBus/Fcitx input-method commit** — preferred for arbitrary Unicode, RTL/bidi, streaming pre-edit, and no clipboard/modifier risk. Engines forward all keys and are active only during an utterance.
2. **RemoteDesktop portal + libei** — GNOME/KDE, sandbox-friendly, one-time consent; best for keymap-representable input and when input methods are unavailable.
3. **wlroots `input-method-v2` / virtual keyboard** — Sway, Hyprland, niri, River, COSMIC; in-process, no external `wtype`.
4. **XTEST** — X11 sessions and XWayland targets.
5. **Optional `uinput`** — explicit opt-in, never default, with XKB layout handling; clearly documented as device-level access.
6. **Clipboard + paste chord** — recovery path only, with correct per-app chord, `--sensitive` where supported, and no silent restore race.
7. **Manual copy-to-clipboard** — last resort when delivery cannot be verified.

Every call returns a `DeliveryReport`:

```text
backend, target, status (delivered | unsupported | denied | focus_lost | failed | unknown),
latency, fallback_reason
```

Rules:

- Exit code is never proof of delivery.
- Capture the target/focus token before recording; if focus moved, refuse or use clipboard with an explicit warning.
- Never leave modifiers held.
- Never retry blindly in a way that can duplicate text.
- Prefer "unknown" over false success.

### ASR starting set

- **Parakeet TDT 0.6B v3** — fast CPU baseline, 25 European languages including English and Spanish, automatic language detection.
- **Whisper large-v3-turbo (quantized)** — broad multilingual fallback and accuracy cross-check.
- Streaming comes after the batch core. When we add it, evaluate one streaming model at a time; do not block the first release on it.
- Curated, checksum-pinned downloads; show model license and size before install; lazy load/unload; Vulkan optional with CPU fallback.

Do not chase every new model in v0.1. English and Spanish only.

---

## 8. TDD-style SDLC

Tests are written **before** implementation for every production change, including small refactors that alter behavior, bug fixes and prototype code that survives a spike. The test suite is the executable specification of each crate.

### 8.1 The cycle

For every vertical slice:

1. **Specify** — write down the behavior, public API sketch, error cases and acceptance criteria. Pick the lowest test level that expresses the behavior.
2. **Red** — add a failing test (or failing doc example / compile test for a new API). Run it and confirm it fails for the expected reason, not because of a typo or missing import.
3. **Green** — write the smallest implementation that makes the test pass.
4. **Refactor** — remove duplication, improve names, tighten types and docs. All tests stay green.
5. **Integrate** — `fmt`, `clippy`, unit + integration + doc tests, docs, changelog. Review the diff.
6. **Release** — run the release gates (Tier 3 below), publish in dependency order.

Rules:

- No implementation without a test that failed before it.
- Every bug fix starts with a regression test that reproduces the bug.
- No public API without a caller; tests and examples are callers.
- If a test is hard to write, fix the design: introduce a seam, inject a clock/engine/sink, shrink the function. Do not skip the test.
- Fast tests must be deterministic: no network, no sleeps, no real microphone, no time-of-day dependence. Inject clocks, use fake engines/sinks, synthetic PCM.
- Tests are never weakened, ignored or deleted to make a change pass without explicit agreement.

Spikes are allowed when exploring an unknown (for example, whether an engine crate handles Spanish correctly), but a spike is timeboxed, lives outside `main` or behind a feature flag, and any behavior we keep is rebuilt test-first.

### 8.2 Test levels

| Level | What it covers | Examples | When it runs |
|---|---|---|---|
| **Unit** | Pure logic, no I/O | Utterance/revision state, text profiles, number/currency formatting, VAD segmenter on synthetic PCM, resampling length invariants, error mapping | Every change; fast suite |
| **Contract / API** | Public crate surface and compatibility | Rustdoc examples as doctests, compile tests for feature combinations, serde schema tests, error semantics, `#[non_exhaustive]` behavior, `cargo-semver-checks` | Every PR (docs/features); releases (semver) |
| **Integration (in-process)** | Real components wired together without a model | WAV → audio → fake ASR → text → fake sink, CLI via `assert_cmd`, JSON output snapshots, cancellation, model-missing errors | Every PR; fast suite |
| **Model / end-to-end** | Real ASR engines and fixtures | Parakeet/Whisper on English and Spanish WAVs, WER/CER thresholds, latency, key technical terms, noisy/clipped audio | Nightly and release; model cache mounted |
| **Benchmarks** | Performance-sensitive paths | Resampling, VAD, text normalization, ASR wrapper overhead, end-to-end latency | Nightly / release; regression report |
| **Delivery (later)** | Real desktops and target apps | QEMU VMs, target probe app, exact received text, focus loss, clipboard preservation, 99.5% delivery gate | Release candidate / privileged CI or self-hosted runner |

**Model tests are separate.** They are marked `#[ignore = "requires model"]` (or live in a dedicated test binary) and run with a populated `ODEYOH_MODEL_CACHE`. The default `cargo test` must pass with no models, no network and no audio device.

### 8.3 WAV fixtures are the transcription test inputs

`.wav` files are the primary TDD input for the transcription path. We do not need a microphone to test the core.

- **Canonical fixture format:** 16 kHz mono PCM16 WAV. Deliberate variants cover 48 kHz, stereo, quiet/clipped audio, leading silence and long utterances for resampling, downmix and VAD tests.
- **Fixture layout:**
  ```text
  fixtures/
    audio/
      en/*.wav
      es/*.wav
      variants/*.wav
    manifest.toml       # id, path, language, transcript, key_terms, max_wer, max_cer, license, source
  ```
- **Fast tests (no model):** feed real WAV bytes through `odeyoh-audio` into a scripted fake ASR engine. Assert decoded PCM is 16 kHz mono, resampled length is within tolerance, chunk sizes are correct, and the transcript/text pipeline/sink receives exactly the expected text. This exercises real file I/O and audio processing deterministically, without downloading a model.
- **CLI tests:** `odeyoh transcribe fixtures/audio/es/<clip>.wav --lang es --json` runs against a fake engine in the fast suite; with a real engine it becomes a gated model/E2E test.
- **Model tests:** real Parakeet/Whisper run on the same WAV files. Compare normalized text against the checked-in transcript using `max_wer`/`max_cer` and require `key_terms`; report actual WER, CER and latency. Baselines change only with an explanation.
- **Synthetic WAVs** (silence, tones, noise, DC offset, malformed headers) are generated in-test and not checked in.
- **Fixtures are owned/CC0/public-domain with provenance, contain no personal data, and include both short utterances (2–10 s) and at least one long clip (~30 s).** Cover English and Spanish accents, `ñ`, `¿¡`, numbers, currency, names and technical terms.

### 8.4 Test design rules

- **Fake adapters first.** `odeyoh-core` defines `AsrEngine`, `Sink` and clock seams; tests use scripted fakes that can emit partials, delay, fail, cancel or return malformed output. That is how we test revision ordering, timeout and fallback behavior deterministically.
- **ASR assertions are tolerant, not exact.** Use normalized WER/CER thresholds plus required key terms (names, numbers, commands). Store baselines in-repo; a PR that changes a baseline must explain why. Text transforms, by contrast, use exact golden tests.
- **Fixtures are small, owned and licensed.** Synthetic tones/noise for audio mechanics; short English and Spanish speech clips with checked-in transcripts for ASR. No personal data. Cover accents, `ñ`, `¿¡`, numbers, currency, silence, background noise, clipped starts and long utterances.
- **Property tests where invariants matter:** resampling output length bounds, no panic on arbitrary bytes, text normalization idempotence, revision monotonicity, cancellation never emits a final, and UTF-8 safety.
- **CLI tests assert behavior, not implementation:** exit codes, stdout vs stderr, JSON shape with `insta` snapshots, helpful error messages.
- **No test-only public APIs.** Use `#[cfg(test)]`, a dev-only test-support crate, or feature-gated test helpers.
- **No flaky retries.** If a test is flaky, fix the determinism problem or quarantine it with an issue; do not add retries to hide it.

### 8.5 CI tiers

| Tier | Trigger | Contents | Budget |
|---|---|---|---|
| **T0 local / pre-commit** | Developer | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, unit tests for touched crates | < 1–2 min |
| **T1 PR / main** | Every push | Unit + integration tests run once under `cargo-llvm-cov` (`scripts/coverage.sh`) with pure `>= 90%` and workspace `>= 80%` line thresholds (documented boundary exclusions including the GTK settings UI); PRs also enforce `diff-coverage >= 80%` changed lines; doc tests; `cargo doc --no-deps` with warnings denied; feature-gated `cargo check`s; RustSec audit + Trivy; `cargo-semver-checks` against the published baseline. `cargo-deny` remains optional. | < 8 min |
| **T2 nightly** | Schedule | Download pinned Parakeet/Whisper models; run model/E2E tests and WER/latency report; benchmarks; optional aarch64 cross-build. Workflow pending; the ignored model test already reads `fixtures/manifest.toml` and `ODEYOH_MODEL_CACHE`. | < 30 min |
| **T3 release** | Release PR/tag | `cargo semver-checks`, `cargo publish --dry-run` in dependency order, package contents check, docs.rs build check, benchmark report, changelog, signed tag, manual publish | On demand |

- T0 + T1 are required on every change. T2 is required before a release; failures block the release, not unrelated PRs.
- Use `cargo-nextest` locally if installed; CI currently uses `cargo test`. Cache models outside the repo.
- Before 0.1 publish, add `cargo-llvm-cov` to CI: target **≥ 90% lines for pure crates (`odeyoh-core`, `odeyoh-text`) and ≥ 80% workspace**, with no untested public behavior. Do not game coverage with trivial tests; FFI boundary code is judged by model/E2E tests instead.
- Run `cargo-mutants` periodically on `odeyoh-core` and `odeyoh-text`; surviving mutants become tests or documented exceptions.

### 8.6 Definition of Ready

Before coding a slice:

- behavior and acceptance criteria are clear;
- public API, error types and non-goals are sketched;
- the test level(s) and fixtures are identified;
- seams/fakes exist or are part of the slice;
- performance or privacy constraints are stated if relevant.

### 8.7 Definition of Done

A change is done only when:

- a test failed first for the right reason, then passed;
- unit + integration/contract tests cover the new behavior and edge cases (cancellation, empty/silent input, missing model, malformed input where relevant);
- public items have rustdoc and the crate README/example still compiles;
- `fmt`, `clippy -D warnings`, T1 suite and docs build pass;
- benchmarks are updated if a hot path changed, with no unexplained regression;
- changelog and any ADR are updated;
- manual checks (real microphone, listening to Spanish output, later desktop UX) are listed and signed off by the human when automation cannot judge quality.

### 8.8 AI collaboration protocol

- I begin each task with a short test plan and the failing tests, and show the red output before writing implementation.
- Commits/changes are small and vertical: one behavior, its tests, docs and CI in the same change.
- I do not lower thresholds, delete failing tests or skip model tests to get green; those decisions need explicit approval.
- Anything that cannot be automated (speech quality by ear, microphone/desktop behavior) gets a written manual checklist in `docs/manual-checks.md` and your sign-off.
- The short version of these rules lives in `AGENTS.md` so every future session follows them.

---

## 9. Core-first roadmap and go/no-go gates

Assume one developer + AI collaborator. Timelines are rough; gates matter more than dates.

| Phase | Target window | Work | Gate to continue |
|---|---|---|---|
| **0. Foundation** | week 1 | Cargo workspace, MIT/Apache license, T0/T1 CI, ADRs, fixture format, `odeyoh-core` types/contracts with fake ASR/sink/clock, `AGENTS.md`, empty crate skeletons; prove the workflow with one deliberate red → green → refactor slice. | `cargo test --workspace` and `cargo doc` pass; the sample test was seen failing before implementation; core example compiles; no I/O or async runtime in `odeyoh-core`. |
| **1. Thin transcription slice** | weeks 2–4 | Test-first: CLI/output tests with a fake engine, then `odeyoh-audio` WAV decode + resample and `odeyoh-asr` facade over `transcribe-rs` (Parakeet TDT v3 default, Whisper turbo feature-gated); model manifest/checksums; `odeyoh transcribe file.wav --lang en|es`. | Fast suite passes without models; model tests transcribe English and Spanish through both engines; download is checksum-verified and works offline afterward; latency and WER are recorded. |
| **2. Microphone, VAD, eval** | weeks 5–7 | Mic capture via CPAL first (native PipeWire later), pre-roll ring buffer, VAD/endpointing, `odeyoh listen` to stdout/JSON; `odeyoh-eval` with WER/CER + latency; Spanish fixtures for accents, `¿¡`, numbers and regional speech. | Real microphone dictation to stdout works; p95 stop-to-text < 1.5 s for a 5 s utterance on a 4-core CPU with the default model; eval report runs locally and in CI; first syllable is not lost. |
| **3. Text layer for en/es** | weeks 8–9 | `odeyoh-text`: language profiles for English and Spanish, spoken punctuation, number/currency formatting, accents/ñ/¿¡, vocabulary, protected terms, deterministic cleanup; simple library API (no per-app profiles yet). | Unit tests cover both languages; eval shows no regressions; a user can pass a vocabulary list through the CLI. |
| **4. Publish core 0.1** | weeks 10–12 | Rustdoc + README + examples per crate, semver policy, benchmarks, `cargo semver-checks`, publish dry-run then crates.io publish in dependency order, `odeyoh` CLI release; define `odeyoh-input` contract and simple stdout/file sinks. | All core crates are published and docs build; an external example uses `odeyoh-asr` alone with a fake sink; 3–5 external testers try the CLI and report issues. |
| **5. Delivery adapters** | after desktop decision | `odeyoh-input` backends in priority order: IBus/Fcitx engine, RemoteDesktop/libei, wlroots input-method-v2/virtual-keyboard, XTEST, optional uinput, clipboard recovery; probe + verification harness. | Delivery matrix gates from the earlier plan: verified insertion on chosen desktops, zero silent failures. |
| **6. Daemon, app, packaging** | after 0.1 | `odeyohd`, D-Bus/socket API, IBus/Fcitx integrations, settings, onboarding, packages, public benchmark report. | First dictation in < 5 minutes on a clean supported system; package installs on clean VMs. |
| **7. Ecosystem / vertical** | later | Publish `odeyoh-input` for other apps; integration PRs/issues; optional vertical (e.g. code-switching) once the English/Spanish core is solid. | At least 2 external consumers; external contributors; a vertical has measurable advantage. |

### Test rig (grow it with each phase)

This is part of the product, not a chore:

- **Now (core):** fixed WAV fixtures in English and Spanish, expected transcripts, unit/integration tests, WER/CER and latency reports. Fixtures should cover short commands, long dictation, accents, `ñ`, `¿¡`, numbers, currency, silence, background noise and clipped starts.
- **Later (delivery):** QEMU desktop VMs for GNOME Wayland, KDE Plasma Wayland, Hyprland/Sway and X11; a target probe app per toolkit (GTK, Qt, Electron, terminal) reporting exact received text and focus state; PipeWire virtual microphone; insertion success, focus-loss rate, fallback rate and clipboard preservation.

---

## 10. Success metrics

**Core 0.1 (now):**

- **Publishable:** each core crate builds, documents and publishes independently; examples compile; no accidental dependency on the daemon or desktop.
- **Accuracy:** published WER/CER for English and Spanish, comparing Parakeet TDT v3 and Whisper turbo on the same fixtures; Spanish covers accents, `ñ`, `¿¡`, numbers and regional speech.
- **Latency:** p95 stop-to-text < 1.5 s for a 5 s utterance on a 4-core CPU with the default 0.6B model; report per engine.
- **Robustness:** no panic on silent, clipped, noisy, long or malformed audio; cancellation and engine/model failure have defined errors.
- **Privacy:** no network after model download; zero telemetry; no audio persisted by default.
- **Adoption:** 3–5 external testers and at least one external example using a core crate without the CLI.

**Delivery phase (later):**

- **Delivery success:** ≥ 99.5% on the supported desktop/app/layout matrix; zero silent failures.
- **Setup:** first dictation in < 5 minutes on a clean supported system; no helper binaries to install.
- **Privacy:** no keystroke logging; `/dev/uinput` not required by default.
- **Adoption:** 2 external consumers or distro packages, and a few external contributors, within 3 months of the first app release.

---

## 11. Risks and mitigations

| Risk | Mitigation |
|---|---|
| **Library-first becomes abstraction without a consumer** | The CLI and eval harness are mandatory consumers from Phase 1; every crate ships an example; no API without a real call site. |
| **We defer the real differentiator (delivery) too long** | Timebox the speech core to ~10–12 weeks; keep the `odeyoh-input` contract and focus token in `odeyoh-core` from day one; start adapters as soon as the core CLI works. |
| **Solo bandwidth / burnout** | Ruthless scope: English + Spanish, 2 engines, no GUI, no meetings; fixed phases; publish small increments; avoid gold-plating. |
| **We rebuild what already exists** | Use `transcribe-rs`/`whisper-rs` for inference, CPAL for capture, established resamplers/VAD; our value is orchestration, language quality, evaluation and later delivery. |
| **Premature API stability** | 0.x semver, `#[non_exhaustive]` on public enums/structs, feature flags, rustdoc examples; freeze only after external consumers. |
| Wayland/IBus/Fcitx/portals move under us | Capability probes, conformance matrix, upstream bug reports/patches, pin CI images. |
| Input-method conflicts with existing input methods | Passive engines, activate only during utterance, restore prior engine, Fcitx addon, portal fallback. |
| Portal/libei not available or not Unicode-safe on wlroots | Input-method route where available; virtual-keyboard/input-method-v2 for wlroots; clipboard recovery; document limits honestly. |
| Model size/licensing/performance | Curated 2–3 model starting set, checksum pinning, license display, lazy unload, CPU-first, Vulkan optional. |
| Scope creep (meetings, TTS, cloud, 70 models, extra languages) | Hard v0.1 non-goals; plugins later; feature gate every request against "does this improve reliable English/Spanish speech input?" |
| Competition from Handy/Hex/Myna | Compete on the shared layer, permissive license, open contributions, distro neutrality and measured reliability — not on model count or meeting features. |
| Sustainability | MIT/Apache licensing, clean crate API, docs, good-first-issues, benchmark visibility; seek open-source infrastructure funding if useful. |

---

## 12. Open decisions

Locked: core crates first; English + Spanish; solo developer + AI; desktop targets deferred.

1. **License:** MIT OR Apache-2.0 for maximum reuse? (Recommended; model weights keep their own licenses.)
2. **Spanish locale:** generic `es` first, or explicit `es-ES` / `es-MX` formatting profiles from day one? Regional number/currency formatting differs.
3. **Hardware baseline:** what CPU/RAM should the default model target, and do we require Vulkan to be optional only?
4. **Target desktops for the delivery phase:** GNOME + KDE first, or COSMIC/wlroots first? Decide when we get there.
5. **First app UI:** none for 0.1; GTK4/libadwaita settings later? (Recommended.)

---

## 13. Primary sources

- Handy: <https://github.com/cjpais/Handy> · Linux issues: [#2006](https://github.com/cjpais/Handy/issues/2006), [#2275](https://github.com/cjpais/Handy/issues/2275), [#2723](https://github.com/cjpais/Handy/issues/2723), [#2739](https://github.com/cjpais/Handy/issues/2739), [#1661](https://github.com/cjpais/Handy/issues/1661), [#2079](https://github.com/cjpais/Handy/issues/2079)
- Hex: <https://github.com/anomalyco/hex> · Linux docs: <https://github.com/anomalyco/hex/blob/dev/docs/linux.md> · diarization request: [#1045](https://github.com/anomalyco/hex/issues/1045)
- Voxtype: <https://github.com/peteonrails/voxtype>
- Myna: <https://github.com/canonical/myna> · Flatpak research: <https://github.com/canonical/myna/blob/main/.kb/packaging-flatpak.md> · architecture: <https://github.com/canonical/myna/blob/main/.kb/system-architecture.md>
- Speech Note: <https://github.com/mkiol/dsnote>
- Vocalinux: <https://github.com/VocaHQ/vocalinux>
- hyprwhspr: <https://github.com/goodroot/hyprwhspr>
- Dettivo: <https://github.com/gmickel/dettivo-linux> · strategy: <https://github.com/gmickel/dettivo-linux/blob/main/STRATEGY.md>
- Long tail examples: Vinput <https://github.com/vinput-universe/vinput>, VocoType <https://github.com/LeonardNJU/VocoType-linux>, Whisrs <https://github.com/y0sif/whisrs>, Dabri <https://github.com/AshBuk/dabri>, Utter <https://github.com/JayDoubleu/Utter>

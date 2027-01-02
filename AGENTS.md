# odeyoh — working agreement

Read [PLAN.md](PLAN.md) before starting work. The current direction is **core crates first**, English + Spanish, solo developer + AI, TDD by default.

## TDD is mandatory

For every behavior change:

1. Write or update a failing test first.
2. Run it and confirm it fails for the expected reason (the **red** step). Show the failing output.
3. Write the smallest implementation that makes it pass (**green**).
4. Refactor while keeping tests green.
5. Run the full fast checks before finishing.

No implementation without a failing test. Bug fixes start with a regression test. Do not weaken, delete or ignore tests, coverage thresholds or WER/latency baselines to get green without explicit approval.

Spikes are allowed for unknowns, but they stay timeboxed/outside `main` and any kept behavior is rebuilt test-first.

## Test rules

- Default `cargo test` must pass with **no models, no network, no microphone and no sleeps**.
- **WAV fixtures are the primary transcription test input.** Feed real `.wav` bytes through `odeyoh-audio` into a scripted fake ASR engine for fast tests; run real Parakeet/Whisper on the same files in gated model tests. Canonical fixture: 16 kHz mono PCM16; include 48 kHz/stereo/quiet/clipped variants.
- Measured audio fixtures live under `fixtures/audio/{en,es}/` with a `fixtures/manifest.toml` entry: language, transcript, `key_terms`, `max_wer`/`max_cer`, license and source. No personal data; synthetic WAVs (silence/tones/noise/malformed) are generated in-test.
- Use scripted fakes for `AsrEngine`, `Sink` and clocks (partials, delays, failures, cancellation).
- ASR/model tests are separate and marked `#[ignore = "requires model"]`; run with `ODEYOH_MODEL_CACHE` populated (Tier 2 nightly/release).
- ASR assertions use normalized WER/CER thresholds plus required key terms; text transforms use exact golden tests.
- Property-test invariants where relevant (resampling length, no panic on arbitrary bytes, text idempotence, revision monotonicity, cancellation never emits a final).
- Fixtures are small, owned, license-clean and contain no personal data.
- No flaky retries; fix determinism instead.

## Definition of Done

- Red → green → refactor evidence.
- Unit + integration/contract tests cover new behavior and edge cases.
- Public items documented; README/example compiles.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, T1 suite and docs build pass.
- Benchmarks updated for hot paths; changelog/ADR updated when relevant.
- Manual checks (real mic, listening to Spanish output, later desktop UX) recorded and signed off by the human.

## Commands

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features          # fast suite, no models/network/mic
cargo test --workspace --doc --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
cargo check -p odeyoh-asr --no-default-features

# real-model Parakeet tests (ignored by default)
ODEYOH_MODEL_CACHE=/path/to/models cargo test -p odeyoh-asr --test parakeet_models -- --ignored --nocapture

# optional Whisper feature (needs libclang-dev + cmake); model tests ignored by default
cargo test -p odeyoh-asr --features whisper --test whisper
ODEYOH_WHISPER_MODEL=/path/to/ggml-large-v3-turbo-q5_0.bin \
  cargo test -p odeyoh-asr --features whisper --test whisper_models -- --ignored --nocapture
```

CI runs unit and integration tests once under `cargo-llvm-cov` in the
`Tests + coverage` job (`./scripts/coverage.sh`): it writes
`target/llvm-cov/coverage.lcov` and `coverage-summary.json`, enforces >= 90%
lines for `odeyoh-core` + `odeyoh-text` and >= 80% workspace (desktop/runtime
boundaries—including the GTK settings UI—excluded), and pull requests also
enforce >= 80% changed-lines coverage with `diff-coverage`. Doc tests remain in
`T0/T1 fast checks`, and cargo-semver-checks runs against the last published
crates.io release. CD release verification runs `./scripts/publish-dry-run.sh`
(`make publish-dry-run`) to package and verify every crate in dependency order.
Workspace `--all-features` builds need `libgtk-4-dev` and `libadwaita-1-dev`.
`cargo-deny`, `cargo-audit`, `cargo-llvm-cov`, `diff-coverage` and
`cargo-semver-checks` remain optional local tools; install the coverage tools
with `cargo install cargo-llvm-cov --locked` and
`cargo install diff-coverage --locked`, run the coverage gate locally with
`make coverage`, and run the changed-lines check with
`diff-coverage target/llvm-cov/coverage.lcov --compare-branch origin/main --fail-under 80`.

## Git and PR workflow

`main` is protected. Never commit directly to `main` and never push to `main`.

For every change:

1. Start from an up-to-date `main`:
   ```sh
   git switch main
   git pull --ff-only
   git switch -c <type>/<short-name>   # feat/, fix/, docs/, chore/, refactor/, test/
   ```
2. Do the work on the branch, staging only files that belong to the task. Never
   use `git add -A` when untracked user files (for example `public.key`), local
   caches or secrets may be present.
3. Run the fast checks from `## Commands`.
4. Commit, push the branch, and open a PR:
   ```sh
   git push -u origin <branch>
   gh pr create --base main --head <branch> --fill
   ```
   The PR body should include a short summary, the tests/checks run, and any
   `PLAN.md` update.
5. Wait for CI and human review. Do not merge unless the user asks.
6. After merge, sync `main` and delete the branch (local and remote).

One coherent slice per PR. If a task grows, split it into separate branches/PRs.

## Working style

- Small vertical slices: one behavior, tests, docs and CI in the same change.
- No public API without a real caller; the CLI and eval harness are the first callers.
- Keep `odeyoh-core` free of I/O and async runtimes.
- Do not rebuild inference runtimes; wrap `transcribe-rs`/`whisper-rs` behind `odeyoh-asr`.
- Ask before changing scope, license, language coverage or public API direction.

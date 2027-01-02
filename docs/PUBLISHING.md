# Publishing

Crate publishing runs in the **CD** pipeline (`.github/workflows/cd.yml`). There
is no separate manual publish workflow.

## Trigger

- **GitHub Release published** (`release: types: [published]`): verifies that
  the tag matches the workspace version (`v0.3.1` -> `0.3.1`), runs the full
  fast suite, then publishes every crate.
- **Manual `workflow_dispatch`** from `main`: useful for a first publish or a
  re-run; skips the release-tag check.

## Jobs

1. **Verify release** — format, strict clippy, `cargo test --workspace
   --all-features`, doctests, docs with `-D warnings`,
   `cargo package --list --locked` for every crate, and
   `./scripts/publish-dry-run.sh` (`make publish-dry-run`) to package and
   verify every crate in dependency order without uploading.
   CI separately runs coverage gates (`./scripts/coverage.sh`) and
   `cargo-semver-checks` against the published crates.io baseline for every
   workspace crate. When adding a brand-new crate, exclude it from the semver
   job only until its first crates.io release, then remove the exclude.
2. **Publish crates to crates.io** — runs in the GitHub environment
   **`crates.io`** and exposes the environment secret **`CRATES_IO_API_TOKEN`**
   to Cargo as `CARGO_REGISTRY_TOKEN`:
   ```yaml
   environment: crates.io
   env:
     CARGO_REGISTRY_TOKEN: ${{ secrets.CRATES_IO_API_TOKEN }}
   ```
   It runs [`scripts/publish-crates.sh`](../scripts/publish-crates.sh).

The token never lives in the repository. Make sure the `crates.io` environment
has `CRATES_IO_API_TOKEN` set (and, ideally, required reviewers) and that the
token has publish permission on crates.io.

## Publish order

The script publishes in dependency order:

1. `odeyoh-core`
2. `odeyoh-models`
3. `odeyoh-audio`
4. `odeyoh-eval`
5. `odeyoh-text`
6. `odeyoh-asr` (its dev-dependencies include `odeyoh-audio` and `odeyoh-eval`)
7. `odeyoh-input`
8. `odeyoh-ibus` (depends on `odeyoh-core`)
9. `odeyoh-fcitx` (depends on `odeyoh-core`)
10. `odeyoh-portal` (depends on `odeyoh-core`)
11. `odeyohd` (depends on core, models, audio, asr, text, input, ibus, fcitx and portal)
12. `odeyoh-settings` (GTK4/libadwaita reference app; depends on core, models and `odeyohd`)
13. `odeyoh-cli` (depends on `odeyohd` for the control protocol, `odeyoh-ibus`, `odeyoh-fcitx` and `odeyoh-portal`)

Every workspace dependency (normal, dev and build) must be published before its
dependent; `odeyoh-cli/tests/publish_order.rs` parses this script and fails the
fast suite if the order is wrong. It is safe to re-run: already-published
versions are skipped, failures caused by crates.io index propagation are
retried with backoff, and crates.io `429 Too Many Requests` rate limits are
retried after 60 seconds (configurable with `PUBLISH_RATE_LIMIT_RETRY_SECONDS`
for tests). `scripts/tests/publish-crates-rate-limit.sh` exercises the
rate-limit retry with a fake `cargo` and runs in CI and CD verification.

## Cutting a release

After the release PR is merged and `main` is green:

```sh
git switch main
git pull --ff-only
git tag -a v0.3.1 -m "odeyoh v0.3.1"
git push origin v0.3.1
gh release create v0.3.1 --generate-notes
```

The release triggers CD. Version bumps happen in `[workspace.package] version`
in `Cargo.toml`; every crate inherits it via `version.workspace = true`.

For a re-run or first publish without a release, run the workflow on `main`:

```sh
gh workflow run cd.yml --ref main
```

## Local packaging checks

`cargo package --list` works before dependencies are on crates.io:

```sh
for crate in odeyoh-core odeyoh-models odeyoh-audio odeyoh-eval \
             odeyoh-text odeyoh-asr odeyoh-input odeyoh-ibus odeyoh-fcitx \
             odeyoh-portal odeyohd odeyoh-settings odeyoh-cli; do
  cargo package --list --locked -p "$crate" > /dev/null
done
```

A full `cargo package` verification of a downstream crate needs its workspace
dependencies published first (or `--no-verify` for a file-only check). The CD
publish job handles that ordering.

To verify the full publish path locally without uploading:

```sh
./scripts/publish-dry-run.sh
# or: make publish-dry-run
```

Each crate declares `readme`, `keywords`, `categories`,
`repository.workspace = true`, and `[package.metadata.docs.rs]
all-features = true`; `odeyoh-cli/tests/publish_order.rs` enforces this metadata
and keeps the dry-run crate list in sync with `scripts/publish-crates.sh`.
Docs.rs builds with all features (whisper-rs and ort skip native linking when
`DOCS_RS` is set; GTK4/libadwaita development libraries are needed for
`odeyoh-settings`).

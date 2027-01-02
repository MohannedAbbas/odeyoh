#!/usr/bin/env bash
# Package and verify every workspace crate with `cargo publish --dry-run`
# without uploading anything. The order matches scripts/publish-crates.sh;
# odeyoh-cli/tests/publish_order.rs enforces that the lists stay in sync.

set -euo pipefail

CRATES=(
  odeyoh-core
  odeyoh-models
  odeyoh-audio
  odeyoh-eval
  odeyoh-text
  odeyoh-asr
  odeyoh-input
  odeyoh-ibus
  odeyoh-fcitx
  odeyoh-portal
  odeyohd
  odeyoh-settings
  odeyoh-cli
)

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

for crate in "${CRATES[@]}"; do
  echo "== Dry-run publish ${crate} =="
  cargo publish --dry-run --locked -p "${crate}"
done

echo "Publish dry-run passed for all ${#CRATES[@]} crates."

#!/usr/bin/env bash
# Test + coverage gate using cargo-llvm-cov / llvm-tools-preview.
#
# Runs the workspace unit and integration tests once under cargo-llvm-cov,
# writes target/llvm-cov/coverage.lcov (used by diff-coverage on pull requests)
# and target/llvm-cov/coverage-summary.json, and enforces:
# - pure crates odeyoh-core + odeyoh-text: >= 90% lines
# - workspace: >= 80% lines, excluding desktop/runtime boundary files that are
#   exercised by the live Wayland/IBus/Fcitx/portal scripts, the gated
#   real-model tests and the GTK reference app instead of the default fast
#   suite.
#
# Doc tests are run separately by `cargo test --workspace --doc --all-features`
# because cargo-llvm-cov does not include doctests by default.

set -euo pipefail

if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
  echo "error: cargo-llvm-cov is required (cargo install cargo-llvm-cov --locked; rustup component add llvm-tools-preview)" >&2
  exit 1
fi

if ! command -v python3 >/dev/null 2>&1; then
  echo "error: python3 is required to evaluate coverage thresholds" >&2
  exit 1
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [[ -z "${LIBCLANG_PATH:-}" ]]; then
  for candidate in /usr/lib/llvm-*/lib /usr/lib/x86_64-linux-gnu /usr/lib64; do
    if compgen -G "${candidate}/libclang.so*" >/dev/null ||
      compgen -G "${candidate}/libclang-[0-9]*.so*" >/dev/null; then
      export LIBCLANG_PATH="${candidate}"
      break
    fi
  done
fi

boundary_exclude='odeyoh-input/src/(wayland|virtual_keyboard)\.rs|odeyoh-audio/src/capture\.rs|odeyoh-asr/src/(parakeet|whisper)\.rs|odeyoh-settings/src/(ui|main)\.rs'

report_dir="target/llvm-cov"
mkdir -p "$report_dir"
lcov_path="$report_dir/coverage.lcov"
json_path="$report_dir/coverage-summary.json"

echo "== Running workspace tests under cargo-llvm-cov (unit + integration) =="
cargo llvm-cov --locked --workspace --all-features \
  --lcov --output-path "$lcov_path" \
  --ignore-filename-regex "${boundary_exclude}"

echo "== Coverage report (boundaries excluded) =="
cargo llvm-cov report --summary-only \
  --ignore-filename-regex "${boundary_exclude}"

cargo llvm-cov report --json --summary-only \
  --ignore-filename-regex "${boundary_exclude}" \
  --output-path "$json_path"

echo "== Coverage thresholds =="
python3 "${repo_root}/scripts/coverage_summary.py" "$json_path"

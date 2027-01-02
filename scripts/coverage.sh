#!/usr/bin/env bash
# Coverage gate (cargo-llvm-cov / llvm-tools-preview required).
#
# - pure crates odeyoh-core + odeyoh-text: >= 90% lines
# - workspace: >= 80% lines, excluding desktop/runtime boundary files that are
#   exercised by the live Wayland/IBus/Fcitx/portal scripts, the gated
#   real-model tests and the GTK reference app instead of the default fast
#   suite.

set -euo pipefail

if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
  echo "error: cargo-llvm-cov is required (cargo install cargo-llvm-cov; rustup component add llvm-tools-preview)" >&2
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

echo "== Pure crates (odeyoh-core, odeyoh-text): >= 90% lines =="
cargo llvm-cov --locked -p odeyoh-core -p odeyoh-text --all-features \
  --summary-only --fail-under-lines 90

echo "== Workspace: >= 80% lines (desktop/runtime boundaries excluded) =="
cargo llvm-cov --locked --workspace --all-features \
  --summary-only --fail-under-lines 80 \
  --ignore-filename-regex "${boundary_exclude}"

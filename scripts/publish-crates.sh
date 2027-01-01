#!/usr/bin/env bash
# Publish all workspace crates to crates.io in dependency order.
#
# Requires CARGO_REGISTRY_TOKEN (or CARGO_REGISTRIES_CRATES_IO_TOKEN) in the
# environment. Safe to re-run: already-published versions are skipped, and
# registry propagation failures are retried with backoff.

set -euo pipefail

# Every workspace dependency (normal, dev and build) must appear before the
# crate that depends on it; odeyoh-cli/tests/publish_order.rs enforces this.
CRATES=(
  odeyoh-core
  odeyoh-models
  odeyoh-audio
  odeyoh-eval
  odeyoh-text
  odeyoh-asr
  odeyoh-input
  odeyoh-cli
)

MAX_ATTEMPTS=8

if [[ -z "${CARGO_REGISTRY_TOKEN:-}" && -z "${CARGO_REGISTRIES_CRATES_IO_TOKEN:-}" ]]; then
  echo "error: CARGO_REGISTRY_TOKEN is not set" >&2
  exit 1
fi

for crate in "${CRATES[@]}"; do
  echo "::group::Publish ${crate}"
  attempt=1

  while true; do
    set +e
    output="$(cargo publish --locked -p "${crate}" 2>&1)"
    status=$?
    set -e

    printf '%s\n' "${output}"

    if [[ ${status} -eq 0 ]]; then
      echo "Published ${crate}."
      break
    fi

    if grep -qiE 'already (uploaded|exists)|is already uploaded' <<<"${output}"; then
      echo "${crate} is already published at this version; skipping."
      break
    fi

    if grep -qiE 'no matching package|failed to select a version|could not find|not found in registry|no version of|failed to get.*from registry|registry index' <<<"${output}" && [[ ${attempt} -lt ${MAX_ATTEMPTS} ]]; then
      delay=$(( attempt * 15 ))
      echo "Registry not ready for ${crate}; retrying in ${delay}s (attempt $(( attempt + 1 ))/${MAX_ATTEMPTS})."
      sleep "${delay}"
      attempt=$(( attempt + 1 ))
      continue
    fi

    echo "error: publishing ${crate} failed" >&2
    exit 1
  done

  echo "::endgroup::"
done

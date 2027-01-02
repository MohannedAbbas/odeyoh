#!/usr/bin/env bash
# Regression test for scripts/publish-crates.sh using a fake cargo.
# The first attempt for odeyoh-core returns a crates.io 429; the script must
# retry and then publish every crate once.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

mkdir -p "${tmp}/bin"
cat > "${tmp}/bin/cargo" <<'FAKE_CARGO'
#!/usr/bin/env bash
set -uo pipefail

if [[ "${1:-}" != "publish" ]]; then
  exit 0
fi

crate="${@: -1}"
count_file="${FAKE_CARGO_DIR}/${crate}.count"
count=0
if [[ -f "${count_file}" ]]; then
  count="$(cat "${count_file}")"
fi
count=$(( count + 1 ))
printf '%s\n' "${count}" > "${count_file}"

if [[ "${crate}" == "odeyoh-core" && "${count}" -eq 1 ]]; then
  echo "error: failed to publish odeyoh-core v0.1.0 to registry at https://crates.io" >&2
  echo "Caused by:" >&2
  echo "  the remote server responded with an error (status 429 Too Many Requests): You have published too many new crates in a short period of time. Please try again after Fri, 01 Jan 2027 03:00:41 GMT" >&2
  exit 101
fi

echo "Published ${crate}." >&2
exit 0
FAKE_CARGO
chmod +x "${tmp}/bin/cargo"

export PATH="${tmp}/bin:${PATH}"
export FAKE_CARGO_DIR="${tmp}"
export CARGO_REGISTRY_TOKEN="test-token"
export PUBLISH_RETRY_BASE_SECONDS=0
export PUBLISH_RATE_LIMIT_RETRY_SECONDS=0

(
  cd "${repo_root}"
  ./scripts/publish-crates.sh
) > "${tmp}/output.log" 2>&1

if ! grep -qiE 'rate limit' "${tmp}/output.log"; then
  echo "expected a rate-limit retry in the log" >&2
  cat "${tmp}/output.log" >&2
  exit 1
fi

if [[ "$(cat "${tmp}/odeyoh-core.count")" != "2" ]]; then
  echo "expected odeyoh-core to be attempted twice (429 then success)" >&2
  exit 1
fi

for crate in odeyoh-core odeyoh-models odeyoh-audio odeyoh-eval odeyoh-text odeyoh-asr odeyoh-input odeyoh-ibus odeyoh-fcitx odeyoh-portal odeyohd odeyoh-settings odeyoh-cli; do
  if [[ "$(cat "${tmp}/${crate}.count")" != "1" && "${crate}" != "odeyoh-core" ]]; then
    echo "expected ${crate} to be published exactly once" >&2
    exit 1
  fi
done

echo "publish-crates rate-limit retry test passed"

#!/usr/bin/env bash
# Regression test for scripts/coverage_summary.py threshold evaluation.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

write_report() {
  local path="$1" core_count="$2" core_covered="$3" \
    text_count="$4" text_covered="$5" \
    other_count="$6" other_covered="$7"
  cat > "${path}" <<EOF
{
  "data": [
    {
      "files": [
        {"filename": "/repo/odeyoh-core/src/language.rs", "summary": {"lines": {"count": ${core_count}, "covered": ${core_covered}}}},
        {"filename": "/repo/odeyoh-text/src/lib.rs", "summary": {"lines": {"count": ${text_count}, "covered": ${text_covered}}}},
        {"filename": "/repo/odeyoh-models/src/lib.rs", "summary": {"lines": {"count": ${other_count}, "covered": ${other_covered}}}}
      ],
      "totals": {
        "lines": {
          "count": $((core_count + text_count + other_count)),
          "covered": $((core_covered + text_covered + other_covered))
        }
      }
    }
  ]
}
EOF
}

check() {
  local report="$1"
  local output="${tmp}/out"
  set +e
  python3 "${repo_root}/scripts/coverage_summary.py" "${report}" > "${output}" 2>&1
  local rc=$?
  set -e
  cat "${output}"
  return "${rc}"
}

# Pass: pure 94.00% (>= 90), workspace 82.67% (>= 80).
write_report "${tmp}/pass.json" 100 96 100 92 100 60
check "${tmp}/pass.json" > "${tmp}/pass.out"
grep -q '94.00%' "${tmp}/pass.out"
grep -q '82.67%' "${tmp}/pass.out"

# Fail: pure 70% (below 90) even though workspace is exactly 80%.
write_report "${tmp}/pure-fail.json" 100 50 100 90 100 100
if check "${tmp}/pure-fail.json" > "${tmp}/pure-fail.out"; then
  echo "expected pure coverage threshold failure" >&2
  exit 1
fi
grep -qi 'pure crates' "${tmp}/pure-fail.out"

# Fail: workspace 70% (below 80) even though pure crates are 100%.
write_report "${tmp}/workspace-fail.json" 100 100 100 100 100 10
if check "${tmp}/workspace-fail.json" > "${tmp}/workspace-fail.out"; then
  echo "expected workspace coverage threshold failure" >&2
  exit 1
fi
grep -qi 'workspace' "${tmp}/workspace-fail.out"

echo "coverage-summary threshold test passed"

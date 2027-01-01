#!/usr/bin/env bash
# Live portal protocol check against a mock RemoteDesktop portal service in a
# private dbus-run-session (no real portal or permission dialog needed).

set -euo pipefail

for tool in dbus-run-session cargo; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "skip: $tool is required for the portal protocol test" >&2
    exit 0
  fi
done

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root"

dbus-run-session -- cargo test -p odeyoh-portal --test live_portal -- --ignored --nocapture
echo "Portal live test passed: mock Session/SelectDevices/Start/NotifyKeyboardKeysym protocol verified"

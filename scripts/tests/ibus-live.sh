#!/usr/bin/env bash
# Live IBus integration check in a private dbus-run-session + ibus-daemon.
#
# Verifies component/engine registration, real CommitText delivery to a focused
# input context, and restoration of the previous global engine after delivery.

set -euo pipefail

for tool in dbus-run-session ibus-daemon dbus-monitor; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "skip: $tool is required for the live IBus test" >&2
    exit 0
  fi
done

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
sandbox="$(mktemp -d "${TMPDIR:-/tmp}/odeyoh-ibus-live.XXXXXX")"
trap 'rm -rf "$sandbox"' EXIT
mkdir -p "$sandbox"/{config,cache,run}

export ODEYOH_IBUS_SANDBOX="$sandbox"
export ODEYOH_REPO_ROOT="$repo_root"

dbus-run-session -- bash -s <<'EOF'
set -euo pipefail

sandbox="$ODEYOH_IBUS_SANDBOX"
# HOME is left untouched so cargo/rustup keep working; only the IBus paths are
# isolated from the developer's real session.
export XDG_CONFIG_HOME="$sandbox/config"
export XDG_CACHE_HOME="$sandbox/cache"
export XDG_RUNTIME_DIR="$sandbox/run"

chmod 700 "$XDG_RUNTIME_DIR"
ibus-daemon --daemonize --single --panel=disable --emoji-extension=disable --config=disable \
  >"$sandbox/ibus.log" 2>&1

bus_file=""
for _ in $(seq 1 50); do
  bus_file="$(find "$XDG_CONFIG_HOME/ibus/bus" -type f 2>/dev/null | head -1 || true)"
  [ -n "$bus_file" ] && break
  sleep 0.1
done
if [ -z "$bus_file" ]; then
  echo "error: ibus-daemon did not write an address file" >&2
  cat "$sandbox/ibus.log" >&2 || true
  exit 1
fi

address="$(sed -n 's/^IBUS_ADDRESS=//p' "$bus_file")"
daemon_pid="$(sed -n 's/^IBUS_DAEMON_PID=//p' "$bus_file")"
monitor_pid=""
cleanup() {
  [ -n "$monitor_pid" ] && kill "$monitor_pid" 2>/dev/null || true
  [ -n "$daemon_pid" ] && kill "$daemon_pid" 2>/dev/null || true
}
trap cleanup EXIT

export IBUS_ADDRESS="$address"
dbus-monitor --address "$address" >"$sandbox/monitor.log" 2>&1 &
monitor_pid=$!
sleep 0.2

( cd "$ODEYOH_REPO_ROOT" && cargo test -p odeyoh-ibus --test live_ibus -- --ignored --nocapture )

sleep 0.2
kill "$monitor_pid" 2>/dev/null || true
monitor_pid=""

grep -aq 'member=CommitText' "$sandbox/monitor.log" || {
  echo "error: no CommitText signal observed on the IBus bus" >&2
  exit 1
}
grep -aq 'hola desde ibus' "$sandbox/monitor.log" || {
  echo "error: first committed transcript missing from IBus signals" >&2
  exit 1
}
grep -aq 'segunda entrega' "$sandbox/monitor.log" || {
  echo "error: second committed transcript missing from IBus signals" >&2
  exit 1
}

echo "IBus live test passed: engine registered, CommitText delivered, previous engine restored"
EOF

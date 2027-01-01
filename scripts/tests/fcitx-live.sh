#!/usr/bin/env bash
# Live Fcitx5 addon integration check in a private dbus-run-session.
#
# Builds the Fcitx5 addon, starts a headless fcitx5 with dbus/dbusfrontend and
# the odeyoh addon, then runs the ignored live test: CommitString delivery into
# a focused input context and refusal of password fields.
#
# Uses the system fcitx5 + Fcitx5Core dev packages when installed, or an
# extracted prefix via FCITX5_ROOT=/path/to/usr.

set -euo pipefail

for tool in dbus-run-session gdbus cargo g++; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "skip: $tool is required for the live Fcitx5 test" >&2
    exit 0
  fi
done

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo_root/Cargo.toml" | head -1)"
sandbox="$(mktemp -d "${TMPDIR:-/tmp}/odeyoh-fcitx-live.XXXXXX")"
trap 'rm -rf "$sandbox"' EXIT
mkdir -p "$sandbox"/{config,cache,run,data/addon,datauser,addons}

if [[ -n "${FCITX5_ROOT:-}" ]]; then
  root="${FCITX5_ROOT%/}"
  fcitx5_bin="$root/bin/fcitx5"
  libdir=""
  for candidate in "$root/lib/x86_64-linux-gnu" "$root/lib" "$root/lib64"; do
    if [[ -d "$candidate" ]]; then
      libdir="$candidate"
      break
    fi
  done
  if [[ ! -x "$fcitx5_bin" || -z "$libdir" ]]; then
    echo "error: FCITX5_ROOT=$FCITX5_ROOT does not contain bin/fcitx5 and lib/" >&2
    exit 1
  fi
  g++ -std=c++20 -Wall -Wextra -Werror -fPIC -shared \
    -I"$root/include/Fcitx5/Core" \
    -I"$root/include/Fcitx5/Utils" \
    -I"$root/include/Fcitx5/Config" \
    "$repo_root/contrib/fcitx5/addon.cpp" \
    -L"$libdir" -Wl,-rpath,"$libdir" \
    -lFcitx5Core -lFcitx5Utils -lFcitx5Config \
    -o "$sandbox/addons/libodeyoh.so"
  export LD_LIBRARY_PATH="$libdir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  data_dir="$root/share/fcitx5"
  addon_dir="$libdir/fcitx5"
else
  if ! command -v fcitx5 >/dev/null 2>&1 || ! command -v cmake >/dev/null 2>&1; then
    echo "skip: fcitx5 and Fcitx5Core dev packages are not installed" >&2
    exit 0
  fi
  fcitx5_bin="$(command -v fcitx5)"
  cmake -S "$repo_root/contrib/fcitx5" -B "$sandbox/build" \
    -DCMAKE_BUILD_TYPE=Release \
    -DODEYOH_FCITX5_VERSION="$version" >/dev/null
  cmake --build "$sandbox/build" >/dev/null
  cp "$sandbox/build/libodeyoh.so" "$sandbox/addons/"
  data_dir="/usr/share/fcitx5"
  addon_dir="$(dirname "$(find /usr/lib /usr/lib64 -path '*/fcitx5/libdbus.so' 2>/dev/null | head -1)")"
fi

sed "s/@PROJECT_VERSION@/$version/" \
  "$repo_root/contrib/fcitx5/odeyoh.conf.in" > "$sandbox/data/addon/odeyoh.conf"

export ODE_YOH_SANDBOX="$sandbox"
export ODE_YOH_REPO_ROOT="$repo_root"
export FCITX5_BIN="$fcitx5_bin"
export FCITX_DATA_DIRS="$sandbox/data:$data_dir"
export FCITX_ADDON_DIRS="$sandbox/addons:${addon_dir:-}"

dbus-run-session -- bash -s <<'EOF'
set -euo pipefail

sandbox="$ODE_YOH_SANDBOX"
export XDG_CONFIG_HOME="$sandbox/config"
export XDG_CACHE_HOME="$sandbox/cache"
export XDG_RUNTIME_DIR="$sandbox/run"
export XDG_DATA_HOME="$sandbox/datauser"
chmod 700 "$XDG_RUNTIME_DIR"

"$FCITX5_BIN" --disable=all --enable=odeyoh,dbus,dbusfrontend,keyboard \
  >"$sandbox/fcitx5.log" 2>&1 &
fcitx5_pid=$!
cleanup() {
  kill "$fcitx5_pid" 2>/dev/null || true
  wait "$fcitx5_pid" 2>/dev/null || true
}
trap cleanup EXIT

ready=0
for _ in $(seq 1 50); do
  if gdbus call --session --dest org.freedesktop.DBus \
    --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.NameHasOwner org.fcitx.Fcitx5 2>/dev/null |
    grep -q true; then
    ready=1
    break
  fi
  if ! kill -0 "$fcitx5_pid" 2>/dev/null; then
    echo "error: fcitx5 exited before claiming org.fcitx.Fcitx5" >&2
    cat "$sandbox/fcitx5.log" >&2
    exit 1
  fi
  sleep 0.1
done
if [[ "$ready" -ne 1 ]]; then
  echo "error: fcitx5 did not claim org.fcitx.Fcitx5" >&2
  cat "$sandbox/fcitx5.log" >&2
  exit 1
fi

( cd "$ODE_YOH_REPO_ROOT" && cargo test -p odeyoh-fcitx --test live_fcitx -- --ignored --nocapture )
echo "Fcitx5 live test passed: addon connected, CommitString delivered, password field refused"
EOF

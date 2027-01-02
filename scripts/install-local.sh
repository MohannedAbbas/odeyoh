#!/usr/bin/env bash
# Build, install and start odeyohd as a systemd user service (Linux local install).
#
# Default: release build -> ~/.local/bin/{odeyohd,odeyoh} -> systemd user unit ->
# enable + restart service -> ensure Parakeet model is installed.

set -euo pipefail

usage() {
  cat <<'EOF'
Usage: scripts/install-local.sh [options]

Build, install and start odeyohd as a systemd user service.

Options:
  --prefix DIR        Install binaries under DIR/bin (default: ~/.local)
  --lang en|es        Write ODEYOH_LANG to the env file (default: daemon default en)
  --model-cache DIR   Persist ODEYOH_MODEL_CACHE in ~/.config/odeyoh/odeyohd.env
  --whisper           Build/install the optional Whisper engine feature
  --settings          Build/install the optional GTK4/libadwaita settings app
  --skip-model        Do not download Parakeet if it is missing
  --skip-build        Use existing target/release binaries
  --unit-dir DIR      systemd user unit directory (default: ~/.config/systemd/user)
  --config-dir DIR    odeyoh config directory (default: ~/.config/odeyoh)
  --desktop-dir DIR   application menu directory (default: ~/.local/share/applications)
  --icon-dir DIR      app icon directory (default: ~/.local/share/icons/hicolor/512x512/apps)
  --no-start          Install files only; do not call systemctl
  --uninstall         Stop/disable service, remove unit + binaries + desktop entry + icon (keeps models/env)
  -h, --help          Show this help
EOF
}

prefix="${HOME}/.local"
lang=""
model_cache_arg=""
whisper=0
settings=0
skip_model=0
skip_build=0
no_start=0
uninstall=0
unit_dir="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/odeyoh"
desktop_dir="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icon_dir="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/512x512/apps"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix)
      prefix="${2:?--prefix needs a directory}"
      shift 2
      ;;
    --lang)
      lang="${2:?--lang needs en or es}"
      shift 2
      ;;
    --model-cache)
      model_cache_arg="${2:?--model-cache needs a directory}"
      shift 2
      ;;
    --whisper)
      whisper=1
      shift
      ;;
    --settings)
      settings=1
      shift
      ;;
    --skip-model)
      skip_model=1
      shift
      ;;
    --skip-build)
      skip_build=1
      shift
      ;;
    --unit-dir)
      unit_dir="${2:?--unit-dir needs a directory}"
      shift 2
      ;;
    --config-dir)
      config_dir="${2:?--config-dir needs a directory}"
      shift 2
      ;;
    --desktop-dir)
      desktop_dir="${2:?--desktop-dir needs a directory}"
      shift 2
      ;;
    --icon-dir)
      icon_dir="${2:?--icon-dir needs a directory}"
      shift 2
      ;;
    --no-start)
      no_start=1
      shift
      ;;
    --uninstall)
      uninstall=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "${lang}" in
  ""|en|es) ;;
  *)
    echo "error: --lang must be en or es" >&2
    exit 2
    ;;
esac

set_env_value() {
  local file="$1" key="$2" value="$3"
  mkdir -p "$(dirname "${file}")"
  local tmp
  tmp="$(mktemp "${file}.XXXXXX")"
  if [[ -f "${file}" ]]; then
    awk -v key="${key}" -v value="${value}" '
      BEGIN { found = 0 }
      index($0, key "=") == 1 {
        if (!found) { print key "=" value; found = 1 }
        next
      }
      { print }
      END { if (!found) print key "=" value }
    ' "${file}" > "${tmp}"
  else
    printf '%s=%s\n' "${key}" "${value}" > "${tmp}"
  fi
  mv "${tmp}" "${file}"
  chmod 0600 "${file}"
}

env_file_value() {
  local file="$1" key="$2"
  [[ -f "${file}" ]] || return 0
  sed -n "s/^${key}=//p" "${file}" | tail -n 1 | sed -e 's/^"//' -e 's/"$//' -e "s/^'//" -e "s/'$//"
}

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bin_dir="${prefix}/bin"
unit_path="${unit_dir}/odeyohd.service"
env_path="${config_dir}/odeyohd.env"
desktop_path="${desktop_dir}/dev.odeyoh.Settings.desktop"
icon_path="${icon_dir}/dev.odeyoh.Settings.png"
listening_icon_path="${icon_dir}/dev.odeyoh.Settings-listening.png"
socket_path="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/odeyoh/odeyohd.sock"

if (( uninstall )); then
  if (( ! no_start )); then
    systemctl --user disable --now odeyohd.service >/dev/null 2>&1 || true
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  fi
  rm -f "${unit_path}" "${bin_dir}/odeyohd" "${bin_dir}/odeyoh" "${bin_dir}/odeyoh-settings" "${desktop_path}" "${icon_path}" "${listening_icon_path}"
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${desktop_dir}" >/dev/null 2>&1 || true
  fi
  echo "Removed ${bin_dir}/odeyohd, ${bin_dir}/odeyoh, ${bin_dir}/odeyoh-settings, ${desktop_path}, ${icon_path}, ${listening_icon_path} and ${unit_path} (models and ${env_path} kept)."
  exit 0
fi

if [[ ! -f "${repo_root}/Cargo.toml" ]]; then
  echo "error: run this script from an odeyoh repository checkout" >&2
  exit 1
fi

if (( whisper && ! skip_build )); then
  if [[ -z "${LIBCLANG_PATH:-}" ]]; then
    for candidate in /usr/lib/llvm-*/lib /usr/lib/x86_64-linux-gnu /usr/lib64; do
      if compgen -G "${candidate}/libclang.so*" >/dev/null || compgen -G "${candidate}/libclang-[0-9]*.so*" >/dev/null; then
        export LIBCLANG_PATH="${candidate}"
        break
      fi
    done
  fi
  if [[ -z "${LIBCLANG_PATH:-}" ]] || { ! compgen -G "${LIBCLANG_PATH}/libclang.so*" >/dev/null && ! compgen -G "${LIBCLANG_PATH}/libclang-[0-9]*.so*" >/dev/null; }; then
    echo "error: building --whisper needs libclang (bindgen)." >&2
    echo "  Debian/Ubuntu/Pop!_OS: sudo apt install libclang-dev cmake build-essential" >&2
    echo "  Fedora: sudo dnf install clang-devel cmake gcc-c++" >&2
    echo "  Arch: sudo pacman -S clang cmake base-devel" >&2
    echo "  Or set LIBCLANG_PATH to a directory containing libclang.so* and retry." >&2
    exit 1
  fi
  echo "Using libclang from ${LIBCLANG_PATH}"
fi

if (( settings && ! skip_build )); then
  if ! command -v pkg-config >/dev/null 2>&1 || ! pkg-config --exists gtk4 libadwaita-1; then
    echo "error: building --settings needs GTK4 and libadwaita development files." >&2
    echo "  Debian/Ubuntu/Pop!_OS: sudo apt install libgtk-4-dev libadwaita-1-dev" >&2
    echo "  Fedora: sudo dnf install gtk4-devel libadwaita-devel" >&2
    echo "  Arch: sudo pacman -S gtk4 libadwaita" >&2
    exit 1
  fi
fi

if (( ! skip_build )); then
  command -v cargo >/dev/null || {
    echo "error: cargo not found in PATH" >&2
    exit 1
  }
  echo "Building release binaries..."
  (
    cd "${repo_root}"
    if (( whisper )); then
      cargo build --release --locked -p odeyohd --features whisper
      cargo build --release --locked -p odeyoh-cli --features whisper
    else
      cargo build --release --locked -p odeyohd -p odeyoh-cli
    fi
    if (( settings )); then
      cargo build --release --locked -p odeyoh-settings
    fi
  )
fi

src_bin="${repo_root}/target/release"
if [[ ! -x "${src_bin}/odeyohd" || ! -x "${src_bin}/odeyoh" ]]; then
  echo "error: release binaries missing in ${src_bin}; run without --skip-build" >&2
  exit 1
fi
if (( settings )) && [[ ! -x "${src_bin}/odeyoh-settings" ]]; then
  echo "error: ${src_bin}/odeyoh-settings is missing; run without --skip-build or drop --settings" >&2
  exit 1
fi

mkdir -p "${bin_dir}" "${unit_dir}" "${config_dir}"
install -m 0755 "${src_bin}/odeyohd" "${bin_dir}/odeyohd"
install -m 0755 "${src_bin}/odeyoh" "${bin_dir}/odeyoh"
if (( settings )); then
  desktop_template="${repo_root}/contrib/desktop/dev.odeyoh.Settings.desktop"
  icon_template="${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings.png"
  listening_icon_template="${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings-listening.png"
  if [[ ! -f "${desktop_template}" ]]; then
    echo "error: missing desktop entry template at ${desktop_template}" >&2
    exit 1
  fi
  if [[ ! -f "${icon_template}" ]]; then
    echo "error: missing app icon template at ${icon_template}" >&2
    exit 1
  fi
  if [[ ! -f "${listening_icon_template}" ]]; then
    echo "error: missing listening icon template at ${listening_icon_template}" >&2
    exit 1
  fi
  install -m 0755 "${src_bin}/odeyoh-settings" "${bin_dir}/odeyoh-settings"
  mkdir -p "${desktop_dir}" "${icon_dir}"
  sed "s|^Exec=.*|Exec=${bin_dir}/odeyoh-settings|" "${desktop_template}" > "${desktop_path}"
  chmod 0644 "${desktop_path}"
  install -m 0644 "${icon_template}" "${icon_path}"
  install -m 0644 "${listening_icon_template}" "${listening_icon_path}"
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${desktop_dir}" >/dev/null 2>&1 || true
  fi
  icon_theme_root="${icon_dir%/512x512/apps}"
  if [[ "${icon_theme_root}" != "${icon_dir}" ]] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${icon_theme_root}" >/dev/null 2>&1 || true
  fi
  echo "Installed ${desktop_path}, ${icon_path} and ${listening_icon_path} (launch 'odeyoh Settings' from the application menu)"
fi

if [[ -n "${lang}" ]]; then
  set_env_value "${env_path}" ODEYOH_LANG "${lang}"
fi
if [[ -n "${model_cache_arg}" ]]; then
  model_cache_arg="$(realpath -m -- "${model_cache_arg}")"
  set_env_value "${env_path}" ODEYOH_MODEL_CACHE "${model_cache_arg}"
  echo "Wrote ${env_path} (ODEYOH_MODEL_CACHE=${model_cache_arg})"
fi

# Determine which cache the service will use for the Parakeet check.
model_cache=""
if [[ -n "${model_cache_arg}" ]]; then
  model_cache="${model_cache_arg}"
else
  model_cache="$(env_file_value "${env_path}" ODEYOH_MODEL_CACHE)"
fi
if [[ -z "${model_cache}" ]]; then
  model_cache="${XDG_CACHE_HOME:-${HOME}/.cache}/odeyoh/models"
fi

if [[ ! -f "${model_cache}/parakeet-tdt-0.6b-v3-int8/encoder-model.int8.onnx" ]]; then
  if (( skip_model )); then
    echo "warning: Parakeet model not found in ${model_cache}; run '${bin_dir}/odeyoh models install parakeet' or pass --model-cache." >&2
  else
    echo "Parakeet model not found in ${model_cache}; downloading (~478 MB)..."
    ODEYOH_MODEL_CACHE="${model_cache}" "${bin_dir}/odeyoh" models install parakeet
  fi
fi

if (( whisper )) && [[ ! -f "${model_cache}/whisper-large-v3-turbo-q5_0/ggml-large-v3-turbo-q5_0.bin" ]]; then
  echo "note: optional Whisper model is not installed; run '${bin_dir}/odeyoh models install whisper' to use --engine whisper."
fi

template="${repo_root}/contrib/systemd/odeyohd.service"
if [[ ! -f "${template}" ]]; then
  echo "error: missing systemd unit template at ${template}" >&2
  exit 1
fi
sed "s|^ExecStart=.*|ExecStart=${bin_dir}/odeyohd|" "${template}" > "${unit_path}"
if [[ "${config_dir}" != "${XDG_CONFIG_HOME:-${HOME}/.config}/odeyoh" ]]; then
  sed -i "s|^EnvironmentFile=.*|EnvironmentFile=-${env_path}|" "${unit_path}"
fi
chmod 0644 "${unit_path}"

if (( settings )); then
  echo "Installed ${bin_dir}/odeyohd, ${bin_dir}/odeyoh, ${bin_dir}/odeyoh-settings, ${desktop_path}, ${icon_path}, ${listening_icon_path} and ${unit_path}"
else
  echo "Installed ${bin_dir}/odeyohd, ${bin_dir}/odeyoh and ${unit_path}"
fi

if (( no_start )); then
  echo "Skipping systemctl (--no-start)."
  exit 0
fi

command -v systemctl >/dev/null || {
  echo "error: systemctl not found; the files were installed but the service was not started" >&2
  exit 1
}

# A foreground daemon from before the service existed would hold the socket.
if [[ -S "${socket_path}" ]] && ! systemctl --user is-active --quiet odeyohd.service 2>/dev/null; then
  "${bin_dir}/odeyoh" shutdown >/dev/null 2>&1 || true
  sleep 0.5
fi

systemctl --user daemon-reload
systemctl --user enable odeyohd.service >/dev/null
systemctl --user restart odeyohd.service

for _ in $(seq 1 50); do
  if [[ -S "${socket_path}" ]] && "${bin_dir}/odeyoh" status >/dev/null 2>&1; then
    echo "odeyohd is running; status: $("${bin_dir}/odeyoh" status)"
    echo "Bind a desktop shortcut (e.g. COSMIC Super+Alt+D) to: ${bin_dir}/odeyoh toggle"
    exit 0
  fi
  sleep 0.1
done

echo "error: odeyohd did not become ready; inspect: journalctl --user -u odeyohd.service -n 50" >&2
systemctl --user status odeyohd.service --no-pager -l >&2 || true
exit 1

#!/usr/bin/env bash
# Regression test for scripts/install-local.sh environment-file handling:
# settings live in ~/.config/odeyoh/odeyohd.env, the unit no longer hardcodes
# --lang, existing keys survive updates, and --settings installs the GUI binary.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "${tmp}"' EXIT

fake_repo="${tmp}/repo"
mkdir -p "${fake_repo}/scripts" "${fake_repo}/contrib/systemd" "${fake_repo}/target/release"
test -f "${repo_root}/contrib/desktop/dev.odeyoh.Settings.desktop" || {
  echo "missing desktop entry template contrib/desktop/dev.odeyoh.Settings.desktop" >&2
  exit 1
}
test -f "${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings.png" || {
  echo "missing app icon template odeyoh-settings/assets/dev.odeyoh.Settings.png" >&2
  exit 1
}
test -f "${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings-listening.png" || {
  echo "missing listening icon template odeyoh-settings/assets/dev.odeyoh.Settings-listening.png" >&2
  exit 1
}
cp "${repo_root}/scripts/install-local.sh" "${fake_repo}/scripts/install-local.sh"
chmod +x "${fake_repo}/scripts/install-local.sh"
cp "${repo_root}/contrib/systemd/odeyohd.service" "${fake_repo}/contrib/systemd/odeyohd.service"
mkdir -p "${fake_repo}/contrib/desktop" "${fake_repo}/odeyoh-settings/assets"
cp "${repo_root}/contrib/desktop/dev.odeyoh.Settings.desktop" "${fake_repo}/contrib/desktop/dev.odeyoh.Settings.desktop"
cp "${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings.png" "${fake_repo}/odeyoh-settings/assets/dev.odeyoh.Settings.png"
cp "${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings-listening.png" "${fake_repo}/odeyoh-settings/assets/dev.odeyoh.Settings-listening.png"
: > "${fake_repo}/Cargo.toml"
for binary in odeyohd odeyoh odeyoh-settings; do
  printf '#!/usr/bin/env bash\nexit 0\n' > "${fake_repo}/target/release/${binary}"
  chmod +x "${fake_repo}/target/release/${binary}"
done

prefix="${tmp}/prefix"
unit_dir="${tmp}/systemd-user"
config_dir="${tmp}/config"
desktop_dir="${tmp}/applications"
icon_dir="${tmp}/icons/hicolor/512x512/apps"
models="${tmp}/models"
models2="${tmp}/models-two"

run_install() {
  "${fake_repo}/scripts/install-local.sh" \
    --skip-build --skip-model --no-start \
    --prefix "${prefix}" \
    --unit-dir "${unit_dir}" \
    --config-dir "${config_dir}" \
    --desktop-dir "${desktop_dir}" \
    --icon-dir "${icon_dir}" \
    "$@"
}

run_install --lang es --model-cache "${models}" --settings

unit_path="${unit_dir}/odeyohd.service"
env_path="${config_dir}/odeyohd.env"
desktop_path="${desktop_dir}/dev.odeyoh.Settings.desktop"
icon_path="${icon_dir}/dev.odeyoh.Settings.png"
listening_icon_path="${icon_dir}/dev.odeyoh.Settings-listening.png"

[[ -f "${unit_path}" ]] || { echo "missing unit file ${unit_path}" >&2; exit 1; }
[[ -f "${env_path}" ]] || { echo "missing env file ${env_path}" >&2; exit 1; }
[[ -x "${prefix}/bin/odeyoh-settings" ]] || { echo "settings binary was not installed" >&2; exit 1; }
[[ -f "${desktop_path}" ]] || { echo "missing desktop entry ${desktop_path}" >&2; exit 1; }
[[ -f "${icon_path}" ]] || { echo "missing installed icon ${icon_path}" >&2; exit 1; }
[[ -f "${listening_icon_path}" ]] || {
  echo "missing installed listening icon ${listening_icon_path}" >&2
  exit 1
}
cmp -s "${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings.png" "${icon_path}" || {
  echo "installed icon does not match odeyoh-settings asset" >&2
  exit 1
}
cmp -s "${repo_root}/odeyoh-settings/assets/dev.odeyoh.Settings-listening.png" "${listening_icon_path}" || {
  echo "installed listening icon does not match odeyoh-settings asset" >&2
  exit 1
}
grep -q '^Type=Application$' "${desktop_path}" || {
  echo "desktop entry is not Type=Application" >&2
  cat "${desktop_path}" >&2
  exit 1
}
grep -q '^Name=odeyoh Settings$' "${desktop_path}" || {
  echo "desktop entry missing Name" >&2
  cat "${desktop_path}" >&2
  exit 1
}
grep -q '^Icon=dev.odeyoh.Settings$' "${desktop_path}" || {
  echo "desktop entry does not reference installed icon" >&2
  cat "${desktop_path}" >&2
  exit 1
}
grep -q "^Exec=${prefix}/bin/odeyoh-settings$" "${desktop_path}" || {
  echo "desktop entry Exec does not point at installed binary" >&2
  cat "${desktop_path}" >&2
  exit 1
}

if grep -q -- '--lang' "${unit_path}"; then
  echo "unit must not hardcode --lang; settings come from ODEYOH_LANG" >&2
  cat "${unit_path}" >&2
  exit 1
fi
grep -q "ExecStart=${prefix}/bin/odeyohd$" "${unit_path}" || {
  echo "unexpected ExecStart in unit" >&2
  cat "${unit_path}" >&2
  exit 1
}
grep -q '^ODEYOH_LANG=es$' "${env_path}" || {
  echo "missing ODEYOH_LANG=es" >&2
  cat "${env_path}" >&2
  exit 1
}
grep -q "^ODEYOH_MODEL_CACHE=${models}$" "${env_path}" || {
  echo "missing ODEYOH_MODEL_CACHE=${models}" >&2
  cat "${env_path}" >&2
  exit 1
}

# Updating the model cache without --lang must preserve ODEYOH_LANG.
run_install --model-cache "${models2}"
grep -q '^ODEYOH_LANG=es$' "${env_path}" || {
  echo "ODEYOH_LANG was lost on update" >&2
  cat "${env_path}" >&2
  exit 1
}
grep -q "^ODEYOH_MODEL_CACHE=${models2}$" "${env_path}" || {
  echo "ODEYOH_MODEL_CACHE was not updated" >&2
  cat "${env_path}" >&2
  exit 1
}
[[ "$(grep -c '^ODEYOH_MODEL_CACHE=' "${env_path}")" == "1" ]] || {
  echo "duplicate ODEYOH_MODEL_CACHE entries" >&2
  cat "${env_path}" >&2
  exit 1
}

# Uninstall removes the settings binary, desktop entry and icon, but keeps the env file.
"${fake_repo}/scripts/install-local.sh" --uninstall --no-start \
  --prefix "${prefix}" --unit-dir "${unit_dir}" --config-dir "${config_dir}" \
  --desktop-dir "${desktop_dir}" --icon-dir "${icon_dir}"
[[ ! -e "${prefix}/bin/odeyoh-settings" ]] || {
  echo "odeyoh-settings should be removed on uninstall" >&2
  exit 1
}
[[ ! -e "${desktop_path}" ]] || {
  echo "odeyoh settings desktop entry should be removed on uninstall" >&2
  exit 1
}
[[ ! -e "${icon_path}" ]] || {
  echo "odeyoh settings icon should be removed on uninstall" >&2
  exit 1
}
[[ ! -e "${listening_icon_path}" ]] || {
  echo "odeyoh settings listening icon should be removed on uninstall" >&2
  exit 1
}
[[ -f "${env_path}" ]] || {
  echo "environment file should be kept on uninstall" >&2
  exit 1
}

echo "install-local environment test passed"

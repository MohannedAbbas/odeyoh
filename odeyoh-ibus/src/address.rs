use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use zbus::Address;
use zbus::address::transport::{Transport, Unix, UnixSocket};

use crate::delivery::IbusError;

const FCITX5_MARK: &str = "fcitx_random_string";

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Discover the IBus private-bus address for this session.
pub(crate) fn discover_address() -> Result<Address, IbusError> {
    let raw = discover_address_in(&env_value, &|path| path.exists())?;
    to_zbus_address(&raw)
}

fn candidate_dirs(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for (var, sub) in [
        ("XDG_CONFIG_HOME", "ibus/bus"),
        ("HOME", ".config/ibus/bus"),
    ] {
        if let Some(base) = env(var).filter(|value| !value.is_empty()) {
            let dir = PathBuf::from(base).join(sub);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn want_suffix(env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if let Some(wayland) = env("WAYLAND_DISPLAY").filter(|value| !value.is_empty()) {
        return Some(format!("unix-{wayland}"));
    }
    env("DISPLAY")
        .filter(|value| !value.is_empty())
        .map(|display| format!("unix{}", display.replace(':', "-")))
}

fn parse_address_file(contents: &str) -> Option<String> {
    contents
        .lines()
        .find_map(|line| line.strip_prefix("IBUS_ADDRESS="))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn percent_decode(input: &str) -> PathBuf {
    let raw = input.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' && index + 2 < raw.len() {
            if let Ok(hex) = std::str::from_utf8(&raw[index + 1..index + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    index += 3;
                    continue;
                }
            }
        }
        out.push(raw[index]);
        index += 1;
    }
    PathBuf::from(OsString::from_vec(out))
}

fn unix_socket_path(address: &str) -> Option<PathBuf> {
    let encoded = address.split("path=").nth(1)?.split([',', ';']).next()?;
    (!encoded.is_empty()).then(|| percent_decode(encoded))
}

fn to_zbus_address(raw: &str) -> Result<Address, IbusError> {
    let parsed = Address::try_from(raw)
        .map_err(|error| IbusError::Unavailable(format!("invalid IBus address {raw}: {error}")))?;
    let Transport::Unix(unix) = parsed.transport() else {
        return Ok(parsed);
    };
    let UnixSocket::File(path) = unix.path() else {
        return Ok(parsed);
    };
    let decoded = percent_decode(&path.to_string_lossy());
    if decoded == *path {
        return Ok(parsed);
    }

    let mut rebuilt = Address::new(Transport::Unix(Unix::new(UnixSocket::File(decoded))));
    if let Some(guid) = parsed.guid() {
        rebuilt = rebuilt.set_guid(guid.to_owned()).map_err(|error| {
            IbusError::Unavailable(format!("invalid IBus address GUID: {error}"))
        })?;
    }
    Ok(rebuilt)
}

fn discover_address_in(
    env: &dyn Fn(&str) -> Option<String>,
    socket_exists: &dyn Fn(&Path) -> bool,
) -> Result<String, IbusError> {
    let env_address = env("IBUS_ADDRESS").filter(|value| !value.trim().is_empty());
    if let Some(address) = &env_address {
        if address.contains(FCITX5_MARK) {
            return Err(IbusError::Unavailable(
                "fcitx5 is the session input method; use the fcitx backend/addon instead of IBus"
                    .to_owned(),
            ));
        }
        if unix_socket_path(address).is_some_and(|path| socket_exists(&path)) {
            return Ok(address.clone());
        }
    }

    match discover_address_file(env, socket_exists) {
        Ok(address) => Ok(address),
        Err(error) => match env_address {
            Some(address) => Err(IbusError::Unavailable(format!(
                "IBUS_ADDRESS {address} has no live unix socket and {error}"
            ))),
            None => Err(error),
        },
    }
}

fn discover_address_file(
    env: &dyn Fn(&str) -> Option<String>,
    socket_exists: &dyn Fn(&Path) -> bool,
) -> Result<String, IbusError> {
    let dirs = candidate_dirs(env);
    let mut files = Vec::new();
    for dir in &dirs {
        if let Ok(entries) = fs::read_dir(dir) {
            files.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file()),
            );
        }
    }
    if files.is_empty() {
        let searched = dirs
            .iter()
            .map(|dir| dir.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(IbusError::Unavailable(format!(
            "no IBus address file found in {searched} (is an ibus-daemon running? start IBus or run `ibus-daemon -drx`)"
        )));
    }

    files.sort_by_key(|path| path.metadata().and_then(|meta| meta.modified()).ok());
    let want = want_suffix(env);
    let matches_display = |path: &PathBuf| {
        want.as_deref().is_some_and(|suffix| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(suffix))
        })
    };
    let mut ranked: Vec<PathBuf> = files
        .iter()
        .rev()
        .filter(|path| matches_display(path))
        .cloned()
        .collect();
    ranked.extend(
        files
            .iter()
            .rev()
            .filter(|path| !matches_display(path))
            .cloned(),
    );

    let mut stale_reason = None;
    for path in &ranked {
        let Ok(contents) = fs::read_to_string(path) else {
            continue;
        };
        let Some(address) = parse_address_file(&contents) else {
            continue;
        };
        if address.contains(FCITX5_MARK) {
            return Err(IbusError::Unavailable(
                "fcitx5 is the session input method; use the fcitx backend/addon instead of IBus"
                    .to_owned(),
            ));
        }
        let Some(socket) = unix_socket_path(&address) else {
            stale_reason.get_or_insert_with(|| {
                format!("{} does not name a unix:path= socket", path.display())
            });
            continue;
        };
        if socket_exists(&socket) {
            return Ok(address);
        }
        stale_reason.get_or_insert_with(|| {
            format!(
                "{} names a socket that does not exist: {}",
                path.display(),
                socket.display()
            )
        });
    }

    let detail = stale_reason
        .map(|reason| format!("; best candidate: {reason}"))
        .unwrap_or_default();
    let searched = dirs
        .iter()
        .map(|dir| dir.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(IbusError::Unavailable(format!(
        "no usable IBus address in {searched} (is an ibus-daemon running? start IBus or run `ibus-daemon -drx`){detail}"
    )))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;
    use zbus::address::transport::{Transport, UnixSocket};

    use super::*;

    fn write_bus_file(dir: &Path, name: &str, address: &str) {
        let bus_dir = dir.join("ibus/bus");
        fs::create_dir_all(&bus_dir).unwrap();
        fs::write(
            bus_dir.join(name),
            format!(
                "# This file is created by ibus-daemon\nIBUS_ADDRESS={address}\nIBUS_DAEMON_PID=999999\n"
            ),
        )
        .unwrap();
    }

    fn env_with(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
        let pairs: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        move |name| pairs.get(name).cloned()
    }

    #[test]
    fn env_address_is_used_when_its_unix_socket_exists() {
        let dir = TempDir::new().unwrap();
        let socket = dir.path().join("bus");
        let address = format!("unix:path={},guid=abc", socket.display());
        let xdg = dir.path().join("config");
        let env = env_with(&[
            ("IBUS_ADDRESS", &address),
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ]);

        let found = discover_address_in(&env, &|path| path == socket).unwrap();
        assert_eq!(found, address);
    }

    #[test]
    fn stale_env_address_falls_back_to_bus_file() {
        let dir = TempDir::new().unwrap();
        let xdg = dir.path().join("config");
        let stale = dir.path().join("missing-bus");
        let live = dir.path().join("live-bus");
        let address = format!("unix:path={},guid=abc", live.display());
        write_bus_file(&xdg, "machine-unix-wayland-1", &address);
        let stale_address = format!("unix:path={}", stale.display());
        let env = env_with(&[
            ("IBUS_ADDRESS", &stale_address),
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
            ("WAYLAND_DISPLAY", "wayland-1"),
        ]);

        let found = discover_address_in(&env, &|path| path == live).unwrap();
        assert_eq!(found, address);
    }

    #[test]
    fn bus_file_matching_the_current_wayland_display_is_preferred() {
        let dir = TempDir::new().unwrap();
        let xdg = dir.path().join("config");
        let other_socket = dir.path().join("other-bus");
        let wanted_socket = dir.path().join("wanted-bus");
        let other_address = format!("unix:path={},guid=111", other_socket.display());
        let wanted_address = format!("unix:path={},guid=222", wanted_socket.display());
        write_bus_file(&xdg, "machine-unix-wayland-2", &other_address);
        write_bus_file(&xdg, "machine-unix-wayland-1", &wanted_address);
        let env = env_with(&[
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
            ("WAYLAND_DISPLAY", "wayland-1"),
        ]);

        let found =
            discover_address_in(&env, &|path| path == other_socket || path == wanted_socket)
                .unwrap();
        assert_eq!(found, wanted_address);
    }

    #[test]
    fn bus_file_without_a_display_suffix_still_resolves() {
        let dir = TempDir::new().unwrap();
        let xdg = dir.path().join("config");
        let socket = dir.path().join("bus");
        let address = format!("unix:path={},guid=abc", socket.display());
        write_bus_file(&xdg, "machine-unix-0", &address);
        let env = env_with(&[
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
            ("DISPLAY", ":0"),
        ]);

        let found = discover_address_in(&env, &|path| path == socket).unwrap();
        assert_eq!(found, address);
    }

    #[test]
    fn no_address_sources_is_an_actionable_error() {
        let dir = TempDir::new().unwrap();
        let xdg = dir.path().join("config");
        let env = env_with(&[("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);

        let error = discover_address_in(&env, &|_| true).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("IBus"), "{message}");
        assert!(message.contains("ibus-daemon"), "{message}");
    }

    #[test]
    fn address_file_parser_extracts_address_and_ignores_comments() {
        let parsed = parse_address_file(
            "# comment\nIBUS_ADDRESS=unix:path=/tmp/ibus-bus,guid=abc\nIBUS_DAEMON_PID=42\n",
        );
        assert_eq!(parsed.as_deref(), Some("unix:path=/tmp/ibus-bus,guid=abc"));
        assert_eq!(parse_address_file("nothing useful\n"), None);
    }

    #[test]
    fn fcitx5_ibus_bus_marker_is_rejected() {
        let raw = "unix:path=/tmp/fcitx_random_string/bus,guid=914f0d7d90ee18a0de1284ab6b383169";
        let env = env_with(&[("IBUS_ADDRESS", raw)]);

        let error = discover_address_in(&env, &|_| true).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("fcitx"), "{message}");
    }

    #[test]
    fn percent_encoded_socket_paths_are_decoded_for_existence_and_zbus() {
        let raw = "unix:path=/tmp/a%40b/bus,guid=914f0d7d90ee18a0de1284ab6b383169";
        let decoded = PathBuf::from("/tmp/a@b/bus");
        let env = env_with(&[("IBUS_ADDRESS", raw)]);

        let found = discover_address_in(&env, &|path| path == decoded).unwrap();
        assert_eq!(found, raw);

        let address = to_zbus_address(raw).unwrap();
        let Transport::Unix(unix) = address.transport() else {
            panic!("expected unix transport");
        };
        let UnixSocket::File(path) = unix.path() else {
            panic!("expected a filesystem socket path");
        };
        assert_eq!(path, &decoded);
        assert!(address.guid().is_some());
    }
}

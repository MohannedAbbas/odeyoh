use std::process::{Command, Output};

use tempfile::TempDir;

fn run_without_wayland(args: &[&str]) -> Output {
    let runtime = TempDir::new().unwrap();
    Command::new(env!("CARGO_BIN_EXE_odeyoh"))
        .env_remove("ODEYOH_MODEL_DIR")
        .env_remove("ODEYOH_MODEL_CACHE")
        .env_remove("IBUS_ADDRESS")
        .env("XDG_CONFIG_HOME", "/nonexistent-odeyoh-test-config")
        .env("HOME", "/nonexistent-odeyoh-test-home")
        .env("XDG_RUNTIME_DIR", runtime.path())
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/nonexistent-odeyoh-test-session-bus",
        )
        .env("WAYLAND_DISPLAY", "odeyoh-definitely-not-a-wayland-socket")
        .args(args)
        .output()
        .expect("run odeyoh binary")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr utf8")
}

#[test]
fn deliver_reports_a_wayland_connection_failure() {
    let output = run_without_wayland(&["deliver", "--text", "hola", "--wait-ms", "0"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = stderr(&output);
    assert!(error.contains("Wayland"), "{error}");
    assert!(error.contains("failed to connect"), "{error}");
}

#[test]
fn deliver_via_virtual_keyboard_reports_a_wayland_connection_failure() {
    let output = run_without_wayland(&[
        "deliver",
        "--text",
        "hola",
        "--method",
        "virtual-keyboard",
        "--wait-ms",
        "0",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("Wayland"), "{error}");
    assert!(error.contains("failed to connect"), "{error}");
}

#[test]
fn deliver_via_ibus_reports_actionable_failure_when_ibus_is_unavailable() {
    let output = run_without_wayland(&["deliver", "--text", "hola", "--method", "ibus"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = stderr(&output);
    assert!(error.contains("IBus"), "{error}");
    assert!(error.contains("ibus-daemon"), "{error}");
}

#[test]
fn listen_with_ibus_sink_fails_before_opening_the_microphone_when_ibus_is_unavailable() {
    let output = run_without_wayland(&[
        "listen",
        "--lang",
        "es",
        "--engine",
        "fake",
        "--fake-transcript",
        "hola",
        "--sink",
        "ibus",
        "--once",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("IBus"), "{error}");
    assert!(error.contains("ibus-daemon"), "{error}");
    assert!(!error.contains("listening on"), "{error}");
}

#[test]
fn deliver_via_fcitx_reports_actionable_failure_when_no_addon_connects() {
    let output = run_without_wayland(&[
        "deliver",
        "--text",
        "hola",
        "--method",
        "fcitx",
        "--wait-ms",
        "0",
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = stderr(&output);
    assert!(error.contains("fcitx5 addon"), "{error}");
}

#[test]
fn deliver_via_portal_reports_actionable_failure_when_the_session_bus_is_unavailable() {
    let output = run_without_wayland(&["deliver", "--text", "hola", "--method", "portal"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = stderr(&output);
    assert!(error.contains("portal"), "{error}");
}

#[test]
fn listen_with_portal_sink_fails_before_opening_the_microphone_when_the_session_bus_is_unavailable()
{
    let output = run_without_wayland(&[
        "listen",
        "--lang",
        "es",
        "--engine",
        "fake",
        "--fake-transcript",
        "hola",
        "--sink",
        "portal",
        "--once",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("portal"), "{error}");
    assert!(!error.contains("listening on"), "{error}");
}

#[test]
fn listen_with_wayland_sink_fails_before_opening_the_microphone_when_wayland_is_unavailable() {
    let output = run_without_wayland(&[
        "listen",
        "--lang",
        "es",
        "--engine",
        "fake",
        "--fake-transcript",
        "hola",
        "--sink",
        "wayland",
        "--once",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("Wayland"), "{error}");
    assert!(!error.contains("listening on"), "{error}");
}

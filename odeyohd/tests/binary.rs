use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use odeyohd::{Command as DaemonCommand, State, send_command};
use tempfile::TempDir;

#[test]
fn daemon_binary_reads_settings_from_environment_variables() {
    let dir = TempDir::new().unwrap();
    let socket = dir.path().join("env.sock");

    let mut child = Command::new(env!("CARGO_BIN_EXE_odeyohd"))
        .env("ODEYOH_SOCKET", &socket)
        .env("ODEYOH_LANG", "es")
        .env("ODEYOH_ENGINE", "fake")
        .env("ODEYOH_SINK", "stdout")
        .env("ODEYOH_SPOKEN_PUNCTUATION", "true")
        .args(["--fake-transcript", "hola"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn odeyohd");

    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        assert!(
            Instant::now() < deadline,
            "odeyohd did not create its control socket from ODEYOH_SOCKET"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let shutdown = send_command(&socket, &DaemonCommand::Shutdown).unwrap();
    assert!(shutdown.ok, "{shutdown:?}");
    let exit = child.wait().expect("wait for odeyohd");
    assert!(exit.success(), "odeyohd exited with {exit}");

    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("piped stderr")
        .read_to_string(&mut stderr)
        .unwrap();
    assert!(stderr.contains("lang es"), "{stderr}");
}

#[test]
fn daemon_binary_with_fcitx_sink_binds_the_addon_socket() {
    let dir = TempDir::new().unwrap();
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&runtime).unwrap();
    let socket = dir.path().join("odeyohd.sock");

    let mut child = Command::new(env!("CARGO_BIN_EXE_odeyohd"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .args([
            "--engine",
            "fake",
            "--fake-transcript",
            "hola",
            "--sink",
            "fcitx",
            "--socket",
            socket.to_str().unwrap(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn odeyohd");

    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        assert!(
            Instant::now() < deadline,
            "odeyohd did not create its control socket"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let addon_socket = runtime.join("odeyoh/fcitx5.sock");
    assert!(addon_socket.exists(), "fcitx5 addon socket was not created");

    let shutdown = send_command(&socket, &DaemonCommand::Shutdown).unwrap();
    assert!(shutdown.ok, "{shutdown:?}");
    let exit = child.wait().expect("wait for odeyohd");
    assert!(exit.success(), "odeyohd exited with {exit}");
    assert!(
        !addon_socket.exists(),
        "fcitx5 addon socket should be removed on exit"
    );
}

#[test]
fn daemon_binary_with_portal_sink_reports_unavailable_session_bus() {
    let output = Command::new(env!("CARGO_BIN_EXE_odeyohd"))
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/nonexistent-odeyoh-test-session-bus",
        )
        .args([
            "--engine",
            "fake",
            "--fake-transcript",
            "hola",
            "--sink",
            "portal",
        ])
        .output()
        .expect("run odeyohd");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("portal"), "{stderr}");
}

#[test]
fn daemon_binary_with_ibus_sink_reports_unavailable_ibus() {
    let output = Command::new(env!("CARGO_BIN_EXE_odeyohd"))
        .env_remove("IBUS_ADDRESS")
        .env("XDG_CONFIG_HOME", "/nonexistent-odeyoh-test-config")
        .env("HOME", "/nonexistent-odeyoh-test-home")
        .args([
            "--engine",
            "fake",
            "--fake-transcript",
            "hola",
            "--sink",
            "ibus",
        ])
        .output()
        .expect("run odeyohd");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("IBus"), "{stderr}");
    assert!(stderr.contains("ibus-daemon"), "{stderr}");
}

#[test]
fn daemon_binary_binds_answers_status_and_shuts_down() {
    let dir = TempDir::new().unwrap();
    let socket = dir.path().join("odeyohd.sock");

    let mut child = Command::new(env!("CARGO_BIN_EXE_odeyohd"))
        .args([
            "--engine",
            "fake",
            "--fake-transcript",
            "hola",
            "--sink",
            "stdout",
            "--lang",
            "es",
            "--socket",
            socket.to_str().unwrap(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn odeyohd");

    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        assert!(
            Instant::now() < deadline,
            "odeyohd did not create its control socket"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let status = send_command(&socket, &DaemonCommand::Status).unwrap();
    assert!(status.ok, "{status:?}");
    assert_eq!(status.state, State::Idle);

    let shutdown = send_command(&socket, &DaemonCommand::Shutdown).unwrap();
    assert!(shutdown.ok, "{shutdown:?}");

    let exit = child.wait().expect("wait for odeyohd");
    assert!(exit.success(), "odeyohd exited with {exit}");
    assert!(!socket.exists(), "control socket should be removed on exit");
}

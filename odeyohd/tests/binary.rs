use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use odeyohd::{Command as DaemonCommand, State, send_command};
use tempfile::TempDir;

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

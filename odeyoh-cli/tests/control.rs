use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::thread;

use tempfile::TempDir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_odeyoh"))
        .args(args)
        .output()
        .expect("run odeyoh binary")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout utf8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr utf8")
}

fn serve_once_at(path: &PathBuf, response: &'static str) -> thread::JoinHandle<String> {
    let listener = UnixListener::bind(path).unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let mut payload = response.as_bytes().to_vec();
        payload.push(b'\n');
        stream.write_all(&payload).unwrap();
        stream.flush().unwrap();
        line.trim().to_owned()
    })
}

#[test]
fn toggle_sends_the_toggle_command_and_prints_the_state() {
    let dir = TempDir::new().unwrap();
    let socket = dir.path().join("odeyohd.sock");
    let server = serve_once_at(&socket, r#"{"ok":true,"state":"recording"}"#);

    let output = run(&["--socket", socket.to_str().unwrap(), "toggle"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "recording\n");
    assert_eq!(server.join().unwrap(), r#"{"command":"toggle"}"#);
}

#[test]
fn status_reports_an_error_from_the_daemon() {
    let dir = TempDir::new().unwrap();
    let socket = dir.path().join("odeyohd.sock");
    let server = serve_once_at(
        &socket,
        r#"{"ok":false,"state":"idle","error":"no microphone available"}"#,
    );

    let output = run(&["status", "--socket", socket.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("no microphone available"),
        "{}",
        stderr(&output)
    );
    assert_eq!(server.join().unwrap(), r#"{"command":"status"}"#);
}

#[test]
fn status_without_a_daemon_explains_that_odeyohd_is_not_running() {
    let dir = TempDir::new().unwrap();
    let socket = dir.path().join("missing.sock");

    let output = run(&["--socket", socket.to_str().unwrap(), "status"]);

    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("odeyohd"), "{error}");
    assert!(error.contains("missing.sock"), "{error}");
}

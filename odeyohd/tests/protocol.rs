use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::thread;

use odeyohd::{Command, ControlError, DaemonServer, Response, State, send_command};
use tempfile::TempDir;

#[test]
fn commands_serialize_with_a_command_tag() {
    assert_eq!(
        serde_json::to_value(Command::Toggle).unwrap(),
        serde_json::json!({"command": "toggle"})
    );
    assert_eq!(
        serde_json::to_value(Command::Start).unwrap(),
        serde_json::json!({"command": "start"})
    );
    assert_eq!(
        serde_json::to_value(Command::Shutdown).unwrap(),
        serde_json::json!({"command": "shutdown"})
    );
}

#[test]
fn responses_roundtrip_and_omit_absent_errors() {
    let ok = Response::ok(State::Recording);
    let json = serde_json::to_string(&ok).unwrap();
    assert_eq!(json, r#"{"ok":true,"state":"recording"}"#);
    assert_eq!(serde_json::from_str::<Response>(&json).unwrap(), ok);

    let err = Response::err(State::Idle, "boom");
    let json = serde_json::to_string(&err).unwrap();
    assert!(json.contains(r#""ok":false"#), "{json}");
    assert!(json.contains(r#""error":"boom""#), "{json}");
    assert_eq!(serde_json::from_str::<Response>(&json).unwrap(), err);
}

#[test]
fn client_roundtrips_a_command_over_a_unix_socket() {
    let dir = TempDir::new().unwrap();
    let socket_path = dir.path().join("odeyohd.sock");
    let listener = UnixListener::bind(&socket_path).unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let command: Command = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(command, Command::Status);

        let mut payload = serde_json::to_vec(&Response::ok(State::Recording)).unwrap();
        payload.push(b'\n');
        stream.write_all(&payload).unwrap();
        stream.flush().unwrap();
    });

    let response = send_command(&socket_path, &Command::Status).unwrap();
    assert_eq!(response, Response::ok(State::Recording));
    server.join().unwrap();
}

#[test]
fn client_reports_a_missing_daemon_with_the_socket_path() {
    let dir = TempDir::new().unwrap();
    let socket_path = dir.path().join("missing.sock");

    let error = send_command(&socket_path, &Command::Status).unwrap_err();
    assert!(matches!(error, ControlError::Connect { .. }));
    let message = error.to_string();
    assert!(message.contains("odeyohd"), "{message}");
    assert!(message.contains("missing.sock"), "{message}");
}

#[test]
fn server_bind_rejects_a_second_instance_and_removes_its_socket_on_drop() {
    let dir = TempDir::new().unwrap();
    let socket_path = dir.path().join("odeyohd.sock");

    let server = DaemonServer::bind(&socket_path).unwrap();
    assert!(socket_path.exists());
    let second = DaemonServer::bind(&socket_path).unwrap_err();
    assert!(matches!(second, ControlError::AlreadyRunning(_)));

    drop(server);
    assert!(!socket_path.exists());
}

#[test]
fn server_bind_removes_a_stale_socket_file() {
    let dir = TempDir::new().unwrap();
    let socket_path = dir.path().join("stale.sock");
    drop(UnixListener::bind(&socket_path).unwrap());

    let server = DaemonServer::bind(&socket_path).unwrap();
    assert!(socket_path.exists());
    drop(server);
    assert!(!socket_path.exists());
}

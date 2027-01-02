use std::ffi::OsString;
use std::path::{Path, PathBuf};

use odeyohd::{Command, ControlError, Response, State, send_command};

/// User-facing status snapshot rendered by the indicator/status row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub connected: bool,
    pub state: Option<State>,
    pub error: Option<String>,
    pub title: String,
    pub detail: String,
    pub icon_name: &'static str,
    pub primary_label: &'static str,
}

impl StatusSnapshot {
    /// Map a daemon response to the status indicator view.
    pub fn from_response(response: Response) -> Self {
        let primary_label = if response.state == State::Recording {
            "Stop dictation"
        } else {
            "Start dictation"
        };
        if !response.ok {
            let detail = response
                .error
                .unwrap_or_else(|| "odeyohd rejected the command".to_owned());
            return Self {
                connected: true,
                state: Some(response.state),
                error: Some(detail.clone()),
                title: "Dictation error".to_owned(),
                detail,
                icon_name: "dialog-error-symbolic",
                primary_label,
            };
        }

        let (title, detail, icon_name) = match response.state {
            State::Idle => (
                "Ready",
                "odeyohd is idle. Press Start dictation or use your desktop shortcut.",
                "audio-input-microphone-symbolic",
            ),
            State::Recording => (
                "Recording",
                "Speak now. Press Stop dictation to transcribe and insert the text.",
                "media-record-symbolic",
            ),
        };
        Self {
            connected: true,
            state: Some(response.state),
            error: None,
            title: title.to_owned(),
            detail: detail.to_owned(),
            icon_name,
            primary_label,
        }
    }

    /// Map a transport/connection error to the disconnected view.
    pub fn disconnected(error: impl Into<String>) -> Self {
        let detail = error.into();
        Self {
            connected: false,
            state: None,
            error: Some(detail.clone()),
            title: "odeyohd is not running".to_owned(),
            detail,
            icon_name: "dialog-warning-symbolic",
            primary_label: "Start dictation",
        }
    }

    /// Whether the daemon is currently recording.
    pub fn is_recording(&self) -> bool {
        self.state == Some(State::Recording)
    }
}

/// Blocking control-socket client seam used by the UI.
pub trait DaemonControl {
    fn send(&mut self, command: Command) -> Result<Response, ControlError>;
}

/// Control client backed by the real `odeyohd` Unix socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketControl {
    path: PathBuf,
}

impl SocketControl {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl DaemonControl for SocketControl {
    fn send(&mut self, command: Command) -> Result<Response, ControlError> {
        send_command(&self.path, &command)
    }
}

/// Resolve an explicit `--socket` path, else the default runtime socket path.
pub fn resolve_socket_with(
    explicit: Option<PathBuf>,
    lookup: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, ControlError> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    let runtime_dir = lookup("XDG_RUNTIME_DIR").filter(|value| !value.is_empty());
    let runtime_dir = runtime_dir.ok_or(ControlError::NoSocketPath)?;
    Ok(PathBuf::from(runtime_dir)
        .join("odeyoh")
        .join("odeyohd.sock"))
}

/// Query the current daemon status, mapping transport errors to a disconnected view.
pub fn refresh_status(control: &mut dyn DaemonControl) -> StatusSnapshot {
    match control.send(Command::Status) {
        Ok(response) => StatusSnapshot::from_response(response),
        Err(error) => StatusSnapshot::disconnected(error.to_string()),
    }
}

/// Send one control command and map the result to a fresh status view.
pub fn run_action(control: &mut dyn DaemonControl, command: Command) -> StatusSnapshot {
    match control.send(command) {
        Ok(response) => StatusSnapshot::from_response(response),
        Err(error) => StatusSnapshot::disconnected(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::thread;

    struct FakeControl {
        responses: VecDeque<Result<Response, ControlError>>,
        sent: Vec<Command>,
    }

    impl FakeControl {
        fn new(responses: impl IntoIterator<Item = Result<Response, ControlError>>) -> Self {
            Self {
                responses: responses.into_iter().collect(),
                sent: Vec::new(),
            }
        }
    }

    impl DaemonControl for FakeControl {
        fn send(&mut self, command: Command) -> Result<Response, ControlError> {
            self.sent.push(command);
            self.responses
                .pop_front()
                .unwrap_or_else(|| Ok(Response::ok(State::Idle)))
        }
    }

    fn connect_error() -> ControlError {
        ControlError::Connect {
            path: PathBuf::from("/run/user/1000/odeyoh/odeyohd.sock"),
            source: std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused"),
        }
    }

    #[test]
    fn idle_response_maps_to_ready_indicator() {
        let snapshot = StatusSnapshot::from_response(Response::ok(State::Idle));
        assert!(snapshot.connected);
        assert_eq!(snapshot.state, Some(State::Idle));
        assert_eq!(snapshot.error, None);
        assert_eq!(snapshot.title, "Ready");
        assert!(snapshot.detail.contains("idle"), "{}", snapshot.detail);
        assert_eq!(snapshot.icon_name, "audio-input-microphone-symbolic");
        assert_eq!(snapshot.primary_label, "Start dictation");
        assert!(!snapshot.is_recording());
    }

    #[test]
    fn recording_response_maps_to_recording_indicator() {
        let snapshot = StatusSnapshot::from_response(Response::ok(State::Recording));
        assert!(snapshot.connected);
        assert_eq!(snapshot.state, Some(State::Recording));
        assert_eq!(snapshot.title, "Recording");
        assert!(snapshot.detail.contains("Speak now"), "{}", snapshot.detail);
        assert_eq!(snapshot.icon_name, "media-record-symbolic");
        assert_eq!(snapshot.primary_label, "Stop dictation");
        assert!(snapshot.is_recording());
    }

    #[test]
    fn daemon_error_response_maps_to_error_indicator() {
        let snapshot =
            StatusSnapshot::from_response(Response::err(State::Idle, "no microphone available"));
        assert!(snapshot.connected);
        assert_eq!(snapshot.state, Some(State::Idle));
        assert_eq!(snapshot.error.as_deref(), Some("no microphone available"));
        assert_eq!(snapshot.title, "Dictation error");
        assert_eq!(snapshot.detail, "no microphone available");
        assert_eq!(snapshot.icon_name, "dialog-error-symbolic");
    }

    #[test]
    fn refresh_maps_transport_failure_to_disconnected() {
        let mut control = FakeControl::new([Err(connect_error())]);
        let snapshot = refresh_status(&mut control);
        assert_eq!(control.sent, vec![Command::Status]);
        assert!(!snapshot.connected);
        assert_eq!(snapshot.state, None);
        assert_eq!(snapshot.title, "odeyohd is not running");
        assert!(
            snapshot
                .detail
                .contains("/run/user/1000/odeyoh/odeyohd.sock"),
            "{}",
            snapshot.detail
        );
        assert!(
            snapshot.detail.contains("is odeyohd running?"),
            "{}",
            snapshot.detail
        );
        assert_eq!(snapshot.icon_name, "dialog-warning-symbolic");
    }

    #[test]
    fn run_action_sends_the_requested_command_and_returns_its_status() {
        let mut control = FakeControl::new([Ok(Response::ok(State::Recording))]);
        let snapshot = run_action(&mut control, Command::Toggle);
        assert_eq!(control.sent, vec![Command::Toggle]);
        assert!(snapshot.is_recording());

        let mut control = FakeControl::new([Err(connect_error())]);
        let snapshot = run_action(&mut control, Command::Cancel);
        assert_eq!(control.sent, vec![Command::Cancel]);
        assert!(!snapshot.connected);
    }

    #[test]
    fn resolve_socket_prefers_explicit_path_and_uses_xdg_runtime_dir() {
        let explicit = PathBuf::from("/tmp/custom.sock");
        let resolved = resolve_socket_with(Some(explicit.clone()), |_: &str| None).unwrap();
        assert_eq!(resolved, explicit);

        let lookup = |key: &str| match key {
            "XDG_RUNTIME_DIR" => Some(OsString::from("/run/user/1234")),
            _ => None,
        };
        let resolved = resolve_socket_with(None, lookup).unwrap();
        assert_eq!(
            resolved,
            PathBuf::from("/run/user/1234/odeyoh/odeyohd.sock")
        );

        let error = resolve_socket_with(None, |_: &str| None).unwrap_err();
        assert!(matches!(error, ControlError::NoSocketPath), "{error}");
    }

    #[test]
    fn socket_control_round_trips_a_command_over_a_unix_socket() {
        let dir = tempfile::TempDir::new().unwrap();
        let socket = dir.path().join("odeyohd.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            stream
                .write_all(b"{\"ok\":true,\"state\":\"recording\"}\n")
                .unwrap();
            stream.flush().unwrap();
            line.trim().to_owned()
        });

        let mut control = SocketControl::new(&socket);
        let response = control.send(Command::Start).unwrap();
        assert_eq!(response.state, State::Recording);
        assert_eq!(server.join().unwrap(), r#"{"command":"start"}"#);
        assert_eq!(control.path(), socket);
    }
}

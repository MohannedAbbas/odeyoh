use std::env;
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::daemon::Daemon;

/// Commands accepted by the daemon control socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Toggle,
    Start,
    Stop,
    Cancel,
    Status,
    Shutdown,
}

/// Daemon recording state reported to clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Idle,
    Recording,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Idle => "idle",
            Self::Recording => "recording",
        })
    }
}

/// Response to one control command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(state: State) -> Self {
        Self {
            ok: true,
            state,
            error: None,
        }
    }

    pub fn err(state: State, error: impl Into<String>) -> Self {
        Self {
            ok: false,
            state,
            error: Some(error.into()),
        }
    }
}

/// Errors from the control socket, client and daemon server.
#[derive(Debug, Error)]
pub enum ControlError {
    #[error("could not connect to odeyohd at `{path}`: {source} (is odeyohd running?)")]
    Connect {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("control socket `{path}` returned an empty response")]
    EmptyResponse { path: PathBuf },

    #[error("invalid control message: {0}")]
    Json(#[from] serde_json::Error),

    #[error("control socket I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("XDG_RUNTIME_DIR is not set; pass --socket <PATH>")]
    NoSocketPath,

    #[error("odeyohd is already running at `{0}`")]
    AlreadyRunning(PathBuf),
}

/// Default control socket: `$XDG_RUNTIME_DIR/odeyoh/odeyohd.sock`.
pub fn default_socket_path() -> Result<PathBuf, ControlError> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty());
    let runtime_dir = runtime_dir.ok_or(ControlError::NoSocketPath)?;
    Ok(PathBuf::from(runtime_dir)
        .join("odeyoh")
        .join("odeyohd.sock"))
}

/// Send one command to a running `odeyohd` and wait for its response.
pub fn send_command(socket_path: &Path, command: &Command) -> Result<Response, ControlError> {
    let mut stream = UnixStream::connect(socket_path).map_err(|source| ControlError::Connect {
        path: socket_path.to_path_buf(),
        source,
    })?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;

    let payload = serde_json::to_vec(command)?;
    stream.write_all(&payload)?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Err(ControlError::EmptyResponse {
            path: socket_path.to_path_buf(),
        });
    }

    Ok(serde_json::from_str(line.trim())?)
}

/// Bound Unix-socket server that drives a [`Daemon`].
pub struct DaemonServer {
    listener: UnixListener,
    path: PathBuf,
}

impl DaemonServer {
    /// Bind the socket, failing if another daemon answers on it. A stale
    /// socket file is removed; parent directories are created.
    pub fn bind(path: impl AsRef<Path>) -> Result<Self, ControlError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        if path.exists() {
            if UnixStream::connect(&path).is_ok() {
                return Err(ControlError::AlreadyRunning(path));
            }
            fs::remove_file(&path)?;
        }

        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        Ok(Self { listener, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Serve control clients and audio polling until `Shutdown` or an error.
    /// While recording, audio chunks wake the loop through the capture channel;
    /// while idle the loop sleeps briefly between control-socket polls.
    pub fn run(&mut self, daemon: &mut Daemon) -> Result<(), ControlError> {
        loop {
            if daemon.shutdown_requested() {
                break;
            }

            let mut accepted = false;
            match self.listener.accept() {
                Ok((stream, _)) => {
                    accepted = true;
                    handle_client(stream, daemon);
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(ControlError::Io(error)),
            }

            if daemon.is_recording() {
                daemon.poll_audio(Duration::from_millis(20));
            } else if !accepted {
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        Ok(())
    }
}

impl fmt::Debug for DaemonServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DaemonServer")
            .field("path", &self.path)
            .finish()
    }
}

impl Drop for DaemonServer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn handle_client(mut stream: UnixStream, daemon: &mut Daemon) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let result = (|| -> Result<(), ControlError> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if line.trim().is_empty() {
            return Ok(());
        }

        let response = match serde_json::from_str::<Command>(line.trim()) {
            Ok(command) => daemon.handle_command(command),
            Err(error) => {
                let state = daemon.handle_command(Command::Status).state;
                Response::err(state, format!("invalid command: {error}"))
            }
        };

        let mut payload = serde_json::to_vec(&response)?;
        payload.push(b'\n');
        stream.write_all(&payload)?;
        stream.flush()?;
        Ok(())
    })();

    if let Err(error) = result {
        eprintln!("odeyohd: control client error: {error}");
    }
}

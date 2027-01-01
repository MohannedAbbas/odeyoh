use std::fs;
use std::io;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use odeyoh_core::{SinkError, TextSink};
use thiserror::Error;

use crate::protocol::{self, PROTOCOL_VERSION, WriteStatus};

/// Errors from the Fcitx5 text-delivery backend.
#[derive(Debug, Error)]
pub enum FcitxError {
    #[error("fcitx5 addon is not connected on {}", .path.display())]
    AddonNotConnected { path: PathBuf },

    #[error("timed out waiting for the fcitx5 addon on {}", .path.display())]
    AddonTimeout { path: PathBuf },

    #[error("focused field is a password/secure field")]
    SecureField,

    #[error("no focused input context in fcitx5")]
    NoFocus,

    #[error("fcitx5 addon protocol error: {0}")]
    Protocol(String),

    #[error("fcitx5 socket error: {0}")]
    Io(#[from] io::Error),
}

/// Default addon socket path: `$XDG_RUNTIME_DIR/odeyoh/fcitx5.sock`.
pub fn default_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("odeyoh").join("fcitx5.sock")
}

struct AddonConnection {
    stream: UnixStream,
}

#[derive(Default)]
struct Shared {
    connection: Mutex<Option<AddonConnection>>,
    connected: Condvar,
}

impl Shared {
    fn set_connection(&self, stream: UnixStream) {
        let mut connection = self.connection.lock().unwrap_or_else(|e| e.into_inner());
        *connection = Some(AddonConnection { stream });
        self.connected.notify_all();
    }
}

/// Fcitx5 text delivery through the `odeyoh` Fcitx5 addon.
///
/// Listens on a per-user Unix socket; the addon connects to it and commits text
/// into the currently focused Fcitx5 input context when asked.
pub struct FcitxTextDelivery {
    path: PathBuf,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for FcitxTextDelivery {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FcitxTextDelivery")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl FcitxTextDelivery {
    /// Bind the default addon socket and start accepting the addon connection.
    pub fn bind() -> Result<Self, FcitxError> {
        Self::bind_at(default_socket_path())
    }

    /// Bind a specific addon socket path (useful for tests and custom setups).
    pub fn bind_at(path: impl AsRef<Path>) -> Result<Self, FcitxError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(&path)?,
            Ok(_) => {
                return Err(FcitxError::Io(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} exists and is not a socket", path.display()),
                )));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }

        let listener = UnixListener::bind(&path)?;
        let shared = Arc::new(Shared::default());
        let stop = Arc::new(AtomicBool::new(false));
        let accept_shared = Arc::clone(&shared);
        let accept_stop = Arc::clone(&stop);
        let accept_thread = match thread::Builder::new()
            .name("odeyoh-fcitx-accept".to_owned())
            .spawn(move || accept_loop(listener, accept_shared, accept_stop))
        {
            Ok(handle) => handle,
            Err(error) => {
                let _ = fs::remove_file(&path);
                return Err(error.into());
            }
        };

        Ok(Self {
            path,
            shared,
            stop,
            accept_thread: Some(accept_thread),
        })
    }

    /// The socket path the addon connects to.
    pub fn socket_path(&self) -> &Path {
        &self.path
    }

    /// Wait up to `timeout` for the Fcitx5 addon to connect.
    pub fn wait_for_addon(&self, timeout: Duration) -> Result<(), FcitxError> {
        let deadline = Instant::now() + timeout;
        let mut connection = self
            .shared
            .connection
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        loop {
            if connection.is_some() {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(FcitxError::AddonTimeout {
                    path: self.path.clone(),
                });
            }
            let (guard, _) = self
                .shared
                .connected
                .wait_timeout(connection, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            connection = guard;
        }
    }

    /// Deliver `text` to the currently focused Fcitx5 input context.
    pub fn deliver_text(&mut self, text: &str) -> Result<(), FcitxError> {
        if text.is_empty() {
            return Ok(());
        }
        let mut connection = self
            .shared
            .connection
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(addon) = connection.as_mut() else {
            return Err(FcitxError::AddonNotConnected {
                path: self.path.clone(),
            });
        };

        let status = match deliver_on_stream(&mut addon.stream, text) {
            Ok(status) => status,
            Err(error) => {
                *connection = None;
                return Err(error);
            }
        };

        match status {
            WriteStatus::Ok => Ok(()),
            WriteStatus::NoFocus => Err(FcitxError::NoFocus),
            WriteStatus::Secure => Err(FcitxError::SecureField),
        }
    }

    /// Wait for the addon, then deliver `text`.
    pub fn deliver_text_wait(&mut self, text: &str, timeout: Duration) -> Result<(), FcitxError> {
        self.wait_for_addon(timeout)?;
        self.deliver_text(text)
    }
}

impl Drop for FcitxTextDelivery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.accept_thread.take() {
            let _ = UnixStream::connect(&self.path);
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.path);
    }
}

impl TextSink for FcitxTextDelivery {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        self.deliver_text(text)
            .map_err(|error| SinkError::failed(error.to_string()))
    }
}

fn accept_loop(listener: UnixListener, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    for incoming in listener.incoming() {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let Ok(mut stream) = incoming else {
            if stop.load(Ordering::Acquire) {
                break;
            }
            continue;
        };
        if stop.load(Ordering::Acquire) {
            break;
        }
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let hello = protocol::read_hello(&mut stream);
        let _ = stream.set_read_timeout(None);
        match hello {
            Ok(version) if version == PROTOCOL_VERSION => {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                shared.set_connection(stream);
            }
            _ => {}
        }
    }
}

fn deliver_on_stream(stream: &mut UnixStream, text: &str) -> Result<WriteStatus, FcitxError> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    protocol::write_commit(stream, text).map_err(map_protocol_error)?;
    let status = protocol::read_reply(stream).map_err(map_protocol_error)?;
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(status)
}

fn map_protocol_error(error: io::Error) -> FcitxError {
    if error.kind() == io::ErrorKind::InvalidData {
        FcitxError::Protocol(error.to_string())
    } else {
        FcitxError::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use odeyoh_core::TextSink;
    use tempfile::TempDir;

    use crate::protocol::{self, PROTOCOL_VERSION, WriteStatus};

    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    enum FcitxErrorKind {
        AddonNotConnected,
        AddonTimeout,
        SecureField,
        NoFocus,
        Protocol,
        Io,
    }

    impl FcitxErrorKind {
        fn of(error: &FcitxError) -> Self {
            match error {
                FcitxError::AddonNotConnected { .. } => Self::AddonNotConnected,
                FcitxError::AddonTimeout { .. } => Self::AddonTimeout,
                FcitxError::SecureField => Self::SecureField,
                FcitxError::NoFocus => Self::NoFocus,
                FcitxError::Protocol(_) => Self::Protocol,
                FcitxError::Io(_) => Self::Io,
            }
        }
    }

    fn socket_path(dir: &TempDir) -> PathBuf {
        dir.path().join("fcitx5.sock")
    }

    fn spawn_addon(
        path: PathBuf,
        status: WriteStatus,
        expected_deliveries: usize,
    ) -> JoinHandle<Vec<String>> {
        thread::spawn(move || {
            let mut stream = UnixStream::connect(&path).expect("connect fake addon");
            protocol::write_hello(&mut stream, PROTOCOL_VERSION).expect("send hello");
            let mut texts = Vec::new();
            for _ in 0..expected_deliveries {
                let text = protocol::read_commit(&mut stream).expect("read commit");
                protocol::write_reply(&mut stream, status).expect("send reply");
                texts.push(text);
            }
            texts
        })
    }

    #[test]
    fn deliver_commits_text_to_the_connected_addon() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();
        let addon = spawn_addon(path.clone(), WriteStatus::Ok, 1);

        delivery.wait_for_addon(Duration::from_secs(2)).unwrap();
        delivery.deliver_text("hola desde fcitx").unwrap();

        assert_eq!(addon.join().unwrap(), vec!["hola desde fcitx".to_owned()]);
    }

    #[test]
    fn one_connection_serves_multiple_deliveries() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();
        let addon = spawn_addon(path.clone(), WriteStatus::Ok, 2);

        delivery.wait_for_addon(Duration::from_secs(2)).unwrap();
        delivery.deliver_text("one").unwrap();
        delivery.deliver_text("two").unwrap();

        assert_eq!(
            addon.join().unwrap(),
            vec!["one".to_owned(), "two".to_owned()]
        );
    }

    #[test]
    fn secure_and_no_focus_replies_are_reported_without_success() {
        for (status, expected) in [
            (WriteStatus::Secure, FcitxErrorKind::SecureField),
            (WriteStatus::NoFocus, FcitxErrorKind::NoFocus),
        ] {
            let dir = TempDir::new().unwrap();
            let path = socket_path(&dir);
            let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();
            let addon = spawn_addon(path.clone(), status, 1);

            delivery.wait_for_addon(Duration::from_secs(2)).unwrap();
            let error = delivery.deliver_text("secret").unwrap_err();
            assert_eq!(FcitxErrorKind::of(&error), expected, "{error}");
            assert_eq!(addon.join().unwrap(), vec!["secret".to_owned()]);
        }
    }

    #[test]
    fn deliver_without_an_addon_reports_unavailable() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();

        let error = delivery.deliver_text("hola").unwrap_err();
        assert_eq!(
            FcitxErrorKind::of(&error),
            FcitxErrorKind::AddonNotConnected
        );
        assert!(error.to_string().contains("fcitx5 addon"), "{error}");
    }

    #[test]
    fn waiting_for_an_addon_times_out() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let delivery = FcitxTextDelivery::bind_at(&path).unwrap();

        let error = delivery
            .wait_for_addon(Duration::from_millis(20))
            .unwrap_err();
        assert_eq!(FcitxErrorKind::of(&error), FcitxErrorKind::AddonTimeout);
    }

    #[test]
    fn empty_text_does_not_require_an_addon() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();
        delivery.deliver_text("").unwrap();
    }

    #[test]
    fn bind_replaces_a_stale_socket_and_removes_it_on_drop() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let stale = UnixListener::bind(&path).unwrap();
        drop(stale);
        assert!(path.exists());

        let delivery = FcitxTextDelivery::bind_at(&path).unwrap();
        assert_eq!(delivery.socket_path(), path);
        drop(delivery);
        assert!(!path.exists());
    }

    #[test]
    fn bind_refuses_to_replace_a_regular_file() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        fs::write(&path, b"keep me").unwrap();

        let error = FcitxTextDelivery::bind_at(&path).unwrap_err();
        assert_eq!(FcitxErrorKind::of(&error), FcitxErrorKind::Io);
        assert_eq!(fs::read(&path).unwrap(), b"keep me");
    }

    #[test]
    fn addon_disconnect_is_detected_and_clears_the_connection() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();

        let addon = thread::spawn({
            let path = path.clone();
            move || {
                let mut stream = UnixStream::connect(&path).unwrap();
                protocol::write_hello(&mut stream, PROTOCOL_VERSION).unwrap();
                // Drop without reading the commit: the server sees EOF.
            }
        });
        addon.join().unwrap();
        delivery.wait_for_addon(Duration::from_secs(2)).unwrap();

        // The addon may close between accept and deliver; either the first
        // commit fails, or it fails on a following attempt after the EOF.
        let first = delivery.deliver_text("hola");
        if first.is_err() {
            let second = delivery.deliver_text("hola").unwrap_err();
            assert_eq!(
                FcitxErrorKind::of(&second),
                FcitxErrorKind::AddonNotConnected
            );
        } else {
            panic!("a closed addon must not report a successful delivery");
        }
    }

    #[test]
    fn text_sink_adapter_reports_unavailable_with_a_sink_error() {
        let dir = TempDir::new().unwrap();
        let path = socket_path(&dir);
        let mut delivery = FcitxTextDelivery::bind_at(&path).unwrap();

        let error = TextSink::deliver(&mut delivery, "hola").unwrap_err();
        assert!(error.to_string().contains("fcitx5 addon"), "{error}");
    }
}

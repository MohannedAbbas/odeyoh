//! Resident dictation daemon and control protocol for `odeyoh`.
//!
//! [`Daemon`] owns the dictation session (capture, VAD, ASR and text delivery)
//! and is driven by [`Command`]s. [`DaemonServer`] exposes those commands on a
//! per-user Unix socket; the `odeyoh` CLI uses [`send_command`] so desktop
//! shortcuts can call `odeyoh toggle`.

#![forbid(unsafe_code)]

mod daemon;
mod protocol;

pub use daemon::{CaptureBackend, CaptureSession, Daemon, DaemonOptions, DictationSink};
pub use protocol::{
    Command, ControlError, DaemonServer, Response, State, default_socket_path, send_command,
};

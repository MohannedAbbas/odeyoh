#![forbid(unsafe_code)]
//! Text sinks and, later, desktop delivery backends for `odeyoh`.
//!
//! The first milestone provides deterministic stdout/file-style sinks only.
//! Input-method, portal and wlroots backends will be added behind the same
//! [`odeyoh_core::TextSink`] contract after the desktop target is chosen.
//!
//! ```
//! use odeyoh_core::TextSink;
//! use odeyoh_input::WriterSink;
//!
//! let mut sink = WriterSink::new(Vec::new());
//! sink.deliver("hola").unwrap();
//! assert_eq!(sink.into_inner(), b"hola\n");
//! ```

use std::io::{self, Write};

use odeyoh_core::{SinkError, TextSink};

mod wayland;

pub use wayland::{InputError, MAX_COMMIT_BYTES, WaylandInputMethod, chunk_text};

/// Write delivered text to any [`Write`] implementation.
#[derive(Debug)]
pub struct WriterSink<W: Write> {
    writer: W,
    trailing_newline: bool,
}

impl<W: Write> WriterSink<W> {
    /// Create a sink that appends a newline after every delivered text.
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            trailing_newline: true,
        }
    }

    /// Create a sink that writes the delivered text verbatim.
    pub fn without_newline(writer: W) -> Self {
        Self {
            writer,
            trailing_newline: false,
        }
    }

    /// Consume the sink and return the underlying writer.
    pub fn into_inner(self) -> W {
        self.writer
    }
}

impl<W: Write> TextSink for WriterSink<W> {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        self.writer
            .write_all(text.as_bytes())
            .map_err(|error| SinkError::failed(error.to_string()))?;

        if self.trailing_newline {
            self.writer
                .write_all(b"\n")
                .map_err(|error| SinkError::failed(error.to_string()))?;
        }

        self.writer
            .flush()
            .map_err(|error| SinkError::failed(error.to_string()))
    }
}

/// Convenience alias for the process stdout sink.
pub type StdoutSink = WriterSink<io::Stdout>;

/// Create a sink that writes to process stdout with a trailing newline.
pub fn stdout() -> StdoutSink {
    WriterSink::new(io::stdout())
}

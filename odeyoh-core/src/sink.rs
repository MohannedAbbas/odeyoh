use thiserror::Error;

/// Destination for final text: stdout, a file, clipboard, or a desktop input
/// backend added in a later phase.
pub trait TextSink {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError>;
}

/// Error returned when a sink cannot accept text.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("sink failed: {0}")]
pub struct SinkError(String);

impl SinkError {
    pub fn failed(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use odeyoh_audio::{AudioError, Segmenter, SegmenterConfig, canonicalize_pcm};
use odeyoh_core::{AsrEngine, Language, PcmAudio, TranscriptionRequest};
use odeyoh_input::FocusToken;
use odeyoh_text::{TextOptions, TextPipeline};

use crate::protocol::{Command, Response, State};

/// One open capture stream: native-rate mono chunks plus the sample rate.
pub struct CaptureSession {
    sample_rate: u32,
    receiver: Receiver<Vec<f32>>,
}

impl CaptureSession {
    pub fn new(sample_rate: u32, receiver: Receiver<Vec<f32>>) -> Self {
        Self {
            sample_rate,
            receiver,
        }
    }
}

/// Microphone source used by [`Daemon`]. The real implementation wraps CPAL;
/// tests inject a channel-backed fake.
pub trait CaptureBackend {
    fn open(&mut self, device: Option<&str>) -> Result<CaptureSession, AudioError>;

    /// Stop the current capture stream, if any.
    fn close(&mut self) {}
}

/// Output used by [`Daemon`] for finalized text. Implementations that can
/// detect focus changes capture a [`FocusToken`] at session start and verify
/// it before delivering; the default token is inert (no guard).
pub trait DictationSink {
    fn focus_token(&mut self) -> Result<FocusToken, String> {
        Ok(FocusToken::unfocused())
    }

    fn deliver(&mut self, text: &str, focus: &FocusToken) -> Result<(), String>;
}

/// Configuration for a daemon session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonOptions {
    pub language: Language,
    pub spoken_punctuation: bool,
    pub device: Option<String>,
}

impl Default for DaemonOptions {
    fn default() -> Self {
        Self {
            language: Language::English,
            spoken_punctuation: false,
            device: None,
        }
    }
}

struct Recording {
    session: CaptureSession,
    segmenter: Segmenter,
}

/// Owns the dictation session. Call [`Daemon::handle_command`] for control
/// commands and [`Daemon::poll_audio`] to drain capture audio.
pub struct Daemon {
    engine: Box<dyn AsrEngine>,
    sink: Box<dyn DictationSink>,
    capture: Box<dyn CaptureBackend>,
    options: DaemonOptions,
    recording: Option<Recording>,
    focus: Option<FocusToken>,
    last_error: Option<String>,
    shutdown: bool,
}

impl Daemon {
    pub fn new(
        engine: Box<dyn AsrEngine>,
        sink: Box<dyn DictationSink>,
        capture: Box<dyn CaptureBackend>,
        options: DaemonOptions,
    ) -> Self {
        Self {
            engine,
            sink,
            capture,
            options,
            recording: None,
            focus: None,
            last_error: None,
            shutdown: false,
        }
    }

    pub fn state(&self) -> State {
        if self.recording.is_some() {
            State::Recording
        } else {
            State::Idle
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown
    }

    /// Apply one control command and return its response.
    pub fn handle_command(&mut self, command: Command) -> Response {
        match command {
            Command::Toggle => {
                if self.is_recording() {
                    self.stop_recording()
                } else {
                    self.start_recording()
                }
            }
            Command::Start => self.start_recording(),
            Command::Stop => self.stop_recording(),
            Command::Cancel => self.cancel_recording(),
            Command::Status => self.status_response(),
            Command::Shutdown => {
                self.shutdown = true;
                Response::ok(self.state())
            }
        }
    }

    /// Receive the next audio chunk (up to `timeout`) and process any segments
    /// it finalizes. Flushes nothing: call [`Daemon::handle_command`] with
    /// `Stop` to finalize in-progress speech.
    pub fn poll_audio(&mut self, timeout: Duration) {
        enum Polled {
            Timeout,
            Disconnected,
            Segments(Vec<PcmAudio>),
        }

        let polled = match self.recording.as_mut() {
            Some(recording) => match recording.session.receiver.recv_timeout(timeout) {
                Ok(chunk) => Polled::Segments(recording.segmenter.push(&chunk)),
                Err(RecvTimeoutError::Timeout) => Polled::Timeout,
                Err(RecvTimeoutError::Disconnected) => Polled::Disconnected,
            },
            None => return,
        };

        match polled {
            Polled::Timeout => {}
            Polled::Disconnected => {
                self.fail_recording("audio input stream disconnected".to_owned());
            }
            Polled::Segments(segments) => {
                for segment in segments {
                    if let Err(error) = self.process_segment(segment) {
                        self.fail_recording(error);
                        return;
                    }
                }
            }
        }
    }

    fn start_recording(&mut self) -> Response {
        if self.is_recording() {
            return Response::ok(State::Recording);
        }

        let focus = match self.sink.focus_token() {
            Ok(focus) => focus,
            Err(error) => {
                self.last_error = Some(error.clone());
                return Response::err(State::Idle, error);
            }
        };

        let session = match self.capture.open(self.options.device.as_deref()) {
            Ok(session) => session,
            Err(error) => {
                self.last_error = Some(error.to_string());
                return Response::err(State::Idle, error.to_string());
            }
        };

        let segmenter = match Segmenter::new(session.sample_rate, SegmenterConfig::default()) {
            Ok(segmenter) => segmenter,
            Err(error) => {
                self.capture.close();
                self.last_error = Some(error.to_string());
                return Response::err(State::Idle, error.to_string());
            }
        };

        self.recording = Some(Recording { session, segmenter });
        self.focus = Some(focus);
        self.last_error = None;
        Response::ok(State::Recording)
    }

    fn stop_recording(&mut self) -> Response {
        let Some(mut recording) = self.recording.take() else {
            return self.status_response();
        };
        self.capture.close();

        if let Some(segment) = recording.segmenter.flush() {
            if let Err(error) = self.process_segment(segment) {
                self.focus = None;
                self.last_error = Some(error.clone());
                return Response::err(State::Idle, error);
            }
        }

        self.focus = None;
        Response::ok(State::Idle)
    }

    fn cancel_recording(&mut self) -> Response {
        if self.recording.take().is_some() {
            self.capture.close();
        }
        self.focus = None;
        self.last_error = None;
        Response::ok(State::Idle)
    }

    fn status_response(&self) -> Response {
        match &self.last_error {
            Some(error) => Response::err(self.state(), error.clone()),
            None => Response::ok(self.state()),
        }
    }

    fn fail_recording(&mut self, message: String) {
        if self.recording.take().is_some() {
            self.capture.close();
        }
        self.focus = None;
        self.last_error = Some(message);
    }

    fn process_segment(&mut self, segment: PcmAudio) -> Result<(), String> {
        let canonical = canonicalize_pcm(segment.samples(), segment.sample_rate(), 1)
            .map_err(|error| error.to_string())?;
        let request = TranscriptionRequest::new(canonical, self.options.language);
        let transcript = self
            .engine
            .transcribe(&request)
            .map_err(|error| error.to_string())?;
        let text = TextPipeline::new().process(
            transcript.text(),
            self.options.language,
            &TextOptions {
                spoken_punctuation: self.options.spoken_punctuation,
            },
        );
        let focus = self.focus.unwrap_or_else(FocusToken::unfocused);
        self.sink.deliver(&text, &focus)?;
        Ok(())
    }
}

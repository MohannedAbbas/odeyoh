use std::f32::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use odeyoh_audio::AudioError;
use odeyoh_core::{AsrEngine, AsrError, Language, Transcript, TranscriptionRequest};
use odeyoh_input::FocusToken;
use odeyohd::{
    CaptureBackend, CaptureSession, Command, Daemon, DaemonOptions, DictationSink, Response, State,
};

#[derive(Default)]
struct CaptureState {
    sender: Option<mpsc::Sender<Vec<f32>>>,
    opened_with: Option<Option<String>>,
    opens: usize,
    closes: usize,
}

struct FakeCapture {
    state: Arc<Mutex<CaptureState>>,
    fail: bool,
}

impl CaptureBackend for FakeCapture {
    fn open(&mut self, device: Option<&str>) -> Result<CaptureSession, AudioError> {
        let mut state = self.state.lock().unwrap();
        state.opens += 1;
        state.opened_with = Some(device.map(str::to_owned));
        if self.fail {
            return Err(AudioError::Capture("no microphone available".to_owned()));
        }
        let (sender, receiver) = mpsc::channel();
        state.sender = Some(sender);
        Ok(CaptureSession::new(16_000, receiver))
    }

    fn close(&mut self) {
        let mut state = self.state.lock().unwrap();
        state.closes += 1;
        state.sender = None;
    }
}

struct RecordingEngine {
    reply: String,
    requests: Arc<Mutex<Vec<TranscriptionRequest>>>,
}

impl AsrEngine for RecordingEngine {
    fn name(&self) -> &str {
        "recording"
    }

    fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(Transcript::new(
            self.reply.clone(),
            Some(request.language()),
        ))
    }
}

struct RecordingSink {
    delivered: Arc<Mutex<Vec<String>>>,
    fail_delivery: bool,
    focus_calls: Arc<AtomicUsize>,
}

impl DictationSink for RecordingSink {
    fn focus_token(&mut self) -> Result<FocusToken, String> {
        self.focus_calls.fetch_add(1, Ordering::SeqCst);
        Ok(FocusToken::unfocused())
    }

    fn deliver(&mut self, text: &str, _focus: &FocusToken) -> Result<(), String> {
        if self.fail_delivery {
            return Err("focus changed during recording".to_owned());
        }
        self.delivered.lock().unwrap().push(text.to_owned());
        Ok(())
    }
}

struct Harness {
    daemon: Daemon,
    requests: Arc<Mutex<Vec<TranscriptionRequest>>>,
    delivered: Arc<Mutex<Vec<String>>>,
    capture: Arc<Mutex<CaptureState>>,
    focus_calls: Arc<AtomicUsize>,
}

impl Harness {
    fn new(options: DaemonOptions, capture_fails: bool) -> Self {
        Self::with_failures(options, capture_fails, false)
    }

    fn with_failures(options: DaemonOptions, capture_fails: bool, delivery_fails: bool) -> Self {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let delivered = Arc::new(Mutex::new(Vec::new()));
        let capture = Arc::new(Mutex::new(CaptureState::default()));
        let focus_calls = Arc::new(AtomicUsize::new(0));

        let daemon = Daemon::new(
            Box::new(RecordingEngine {
                reply: "hola mundo signo de interrogación".to_owned(),
                requests: Arc::clone(&requests),
            }),
            Box::new(RecordingSink {
                delivered: Arc::clone(&delivered),
                fail_delivery: delivery_fails,
                focus_calls: Arc::clone(&focus_calls),
            }),
            Box::new(FakeCapture {
                state: Arc::clone(&capture),
                fail: capture_fails,
            }),
            options,
        );

        Self {
            daemon,
            requests,
            delivered,
            capture,
            focus_calls,
        }
    }

    fn send_audio(&self, samples: Vec<f32>) {
        self.capture
            .lock()
            .unwrap()
            .sender
            .as_ref()
            .expect("capture is open")
            .send(samples)
            .unwrap();
    }

    fn delivered(&self) -> Vec<String> {
        self.delivered.lock().unwrap().clone()
    }
}

fn options() -> DaemonOptions {
    DaemonOptions {
        language: Language::Spanish,
        spoken_punctuation: true,
        device: Some("fake-mic".to_owned()),
    }
}

fn sine(ms: u32) -> Vec<f32> {
    let count = (16_000 * ms / 1_000) as usize;
    (0..count)
        .map(|i| (i as f32 / 16_000.0 * 440.0 * TAU).sin() * 0.5)
        .collect()
}

fn silence(ms: u32) -> Vec<f32> {
    vec![0.0; (16_000 * ms / 1_000) as usize]
}

fn join(parts: &[Vec<f32>]) -> Vec<f32> {
    parts.iter().flatten().copied().collect()
}

#[test]
fn start_speech_then_stop_flushes_and_delivers_processed_text() {
    let mut harness = Harness::new(options(), false);

    let started: Response = harness.daemon.handle_command(Command::Start);
    assert!(started.ok, "{started:?}");
    assert_eq!(started.state, State::Recording);
    assert_eq!(
        harness.capture.lock().unwrap().opened_with,
        Some(Some("fake-mic".to_owned()))
    );

    // Speech without trailing silence stays buffered until Stop.
    harness.send_audio(join(&[silence(300), sine(400)]));
    harness.daemon.poll_audio(Duration::from_millis(50));
    assert!(harness.delivered().is_empty());
    assert_eq!(
        harness.daemon.handle_command(Command::Status).state,
        State::Recording
    );

    let stopped = harness.daemon.handle_command(Command::Stop);
    assert!(stopped.ok, "{stopped:?}");
    assert_eq!(stopped.state, State::Idle);
    assert_eq!(harness.delivered(), vec!["¿hola mundo?"]);

    let requests = harness.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].language(), Language::Spanish);
    assert_eq!(requests[0].audio().sample_rate(), 16_000);
    assert!(!requests[0].audio().is_empty());
}

#[test]
fn trailing_silence_finalizes_a_segment_while_still_recording() {
    let mut harness = Harness::new(options(), false);
    assert!(harness.daemon.handle_command(Command::Start).ok);

    harness.send_audio(join(&[silence(300), sine(400), silence(800)]));
    harness.daemon.poll_audio(Duration::from_millis(50));

    assert_eq!(harness.delivered(), vec!["¿hola mundo?"]);
    assert_eq!(
        harness.daemon.handle_command(Command::Status).state,
        State::Recording
    );

    // Stop with no active speech produces no duplicate delivery.
    let stopped = harness.daemon.handle_command(Command::Stop);
    assert!(stopped.ok);
    assert_eq!(stopped.state, State::Idle);
    assert_eq!(harness.delivered(), vec!["¿hola mundo?"]);
}

#[test]
fn toggle_flips_between_idle_and_recording() {
    let mut harness = Harness::new(options(), false);

    let first = harness.daemon.handle_command(Command::Toggle);
    assert!(first.ok);
    assert_eq!(first.state, State::Recording);
    assert_eq!(harness.capture.lock().unwrap().opens, 1);

    let second = harness.daemon.handle_command(Command::Toggle);
    assert!(second.ok);
    assert_eq!(second.state, State::Idle);
    assert_eq!(harness.capture.lock().unwrap().closes, 1);
    assert!(harness.delivered().is_empty());
}

#[test]
fn cancel_discards_buffered_speech_without_delivery() {
    let mut harness = Harness::new(options(), false);
    assert!(harness.daemon.handle_command(Command::Start).ok);

    harness.send_audio(join(&[silence(300), sine(400)]));
    harness.daemon.poll_audio(Duration::from_millis(50));
    assert!(harness.delivered().is_empty());

    let cancelled = harness.daemon.handle_command(Command::Cancel);
    assert!(cancelled.ok);
    assert_eq!(cancelled.state, State::Idle);
    assert_eq!(harness.capture.lock().unwrap().closes, 1);
    assert!(harness.delivered().is_empty());
    assert!(harness.requests.lock().unwrap().is_empty());
}

#[test]
fn start_is_idempotent_and_stop_when_idle_is_ok() {
    let mut harness = Harness::new(options(), false);

    assert!(harness.daemon.handle_command(Command::Start).ok);
    let second_start = harness.daemon.handle_command(Command::Start);
    assert!(second_start.ok);
    assert_eq!(second_start.state, State::Recording);
    assert_eq!(harness.capture.lock().unwrap().opens, 1);

    assert!(harness.daemon.handle_command(Command::Stop).ok);
    let second_stop = harness.daemon.handle_command(Command::Stop);
    assert!(second_stop.ok);
    assert_eq!(second_stop.state, State::Idle);
    assert_eq!(harness.capture.lock().unwrap().closes, 1);
}

#[test]
fn capture_failure_is_reported_without_recording() {
    let mut harness = Harness::new(options(), true);

    let response = harness.daemon.handle_command(Command::Start);
    assert!(!response.ok);
    assert_eq!(response.state, State::Idle);
    assert!(
        response
            .error
            .as_deref()
            .is_some_and(|error| error.contains("no microphone")),
        "{response:?}"
    );

    let status = harness.daemon.handle_command(Command::Status);
    assert!(!status.ok);
    assert_eq!(status.state, State::Idle);
    assert!(status.error.is_some());
}

#[test]
fn shutdown_marks_the_daemon_for_exit() {
    let mut harness = Harness::new(options(), false);
    assert!(!harness.daemon.shutdown_requested());

    let response = harness.daemon.handle_command(Command::Shutdown);
    assert!(response.ok);
    assert!(harness.daemon.shutdown_requested());
}

#[test]
fn focus_token_is_captured_once_when_recording_starts() {
    let mut harness = Harness::new(options(), false);
    assert_eq!(harness.focus_calls.load(Ordering::SeqCst), 0);

    assert!(harness.daemon.handle_command(Command::Start).ok);
    assert_eq!(harness.focus_calls.load(Ordering::SeqCst), 1);

    assert!(harness.daemon.handle_command(Command::Stop).ok);
    assert_eq!(harness.focus_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn delivery_failure_stops_recording_and_is_reported() {
    let mut harness = Harness::with_failures(options(), false, true);
    assert!(harness.daemon.handle_command(Command::Start).ok);

    harness.send_audio(join(&[silence(300), sine(400), silence(800)]));
    harness.daemon.poll_audio(Duration::from_millis(50));

    let status = harness.daemon.handle_command(Command::Status);
    assert_eq!(status.state, State::Idle);
    assert!(!status.ok);
    assert!(
        status
            .error
            .as_deref()
            .is_some_and(|error| error.contains("focus changed")),
        "{status:?}"
    );
    assert_eq!(harness.capture.lock().unwrap().closes, 1);
    assert!(harness.delivered().is_empty());
}

#[test]
fn audio_disconnect_sets_an_error_and_stops_recording() {
    let mut harness = Harness::new(options(), false);
    assert!(harness.daemon.handle_command(Command::Start).ok);

    harness.capture.lock().unwrap().sender = None;
    harness.daemon.poll_audio(Duration::from_millis(50));

    let status = harness.daemon.handle_command(Command::Status);
    assert_eq!(status.state, State::Idle);
    assert!(
        status
            .error
            .as_deref()
            .is_some_and(|error| error.contains("audio input")),
        "{status:?}"
    );
}

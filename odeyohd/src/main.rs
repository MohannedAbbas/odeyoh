use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, ValueEnum};
use odeyoh_asr::ParakeetEngine;
#[cfg(feature = "whisper")]
use odeyoh_asr::WhisperEngine;
use odeyoh_audio::{AudioError, CaptureHandle, start_input};
use odeyoh_core::{AsrEngine, Language, TextSink};
use odeyoh_fcitx::FcitxTextDelivery;
use odeyoh_ibus::IbusTextDelivery;
use odeyoh_input::{FocusToken, StdoutSink, WaylandTextDelivery};
use odeyoh_models::{ModelStore, find_model};
use odeyoh_portal::PortalTextDelivery;
use odeyohd::{
    CaptureBackend, CaptureSession, Daemon, DaemonOptions, DaemonServer, DictationSink,
    default_socket_path,
};

#[derive(Debug, Parser)]
#[command(
    name = "odeyohd",
    version,
    about = "Resident dictation daemon for odeyoh"
)]
struct Args {
    /// Control socket path (default: $XDG_RUNTIME_DIR/odeyoh/odeyohd.sock)
    #[arg(long)]
    socket: Option<PathBuf>,

    /// Recognition language hint: en or es
    #[arg(long, default_value = "en")]
    lang: Language,

    /// ASR engine to use
    #[arg(long, value_enum, default_value_t = EngineChoice::Auto)]
    engine: EngineChoice,

    /// Parakeet model directory (or set ODEYOH_MODEL_DIR) / Whisper GGML model file
    #[arg(long)]
    model: Option<PathBuf>,

    /// Development/test only: transcript to return with --engine fake
    #[arg(long)]
    fake_transcript: Option<String>,

    /// Convert spoken punctuation commands such as "comma" or "punto"
    #[arg(long)]
    spoken_punctuation: bool,

    /// Input device id from `odeyoh devices` (default: system default input)
    #[arg(long)]
    device: Option<String>,

    /// Where transcripts go (stdout is useful for debugging; wayland/ibus/fcitx/portal insert into the focused app)
    #[arg(long, value_enum, default_value_t = SinkChoice::Wayland)]
    sink: SinkChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum EngineChoice {
    /// Use Parakeet from the local model cache
    Auto,
    /// NVIDIA Parakeet TDT 0.6B v3 (int8 ONNX)
    Parakeet,
    /// whisper.cpp GGML model (requires the `whisper` feature and --model <FILE>)
    Whisper,
    /// Deterministic development engine (requires --fake-transcript)
    Fake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum SinkChoice {
    Stdout,
    Wayland,
    Ibus,
    Fcitx,
    Portal,
}

enum DaemonSink {
    Stdout(StdoutSink),
    Wayland(WaylandTextDelivery),
    Ibus(IbusTextDelivery),
    Fcitx(FcitxTextDelivery),
    Portal(PortalTextDelivery),
}

impl DictationSink for DaemonSink {
    fn focus_token(&mut self) -> Result<FocusToken, String> {
        match self {
            Self::Stdout(_) | Self::Ibus(_) | Self::Fcitx(_) | Self::Portal(_) => {
                Ok(FocusToken::unfocused())
            }
            Self::Wayland(sink) => sink.focus_token().map_err(|error| error.to_string()),
        }
    }

    fn deliver(&mut self, text: &str, focus: &FocusToken) -> Result<(), String> {
        match self {
            Self::Stdout(sink) => sink.deliver(text).map_err(|error| error.to_string()),
            Self::Wayland(sink) => sink
                .commit_text_if_focused(text, focus, Duration::from_millis(300))
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Self::Ibus(sink) => sink.deliver(text).map_err(|error| error.to_string()),
            Self::Fcitx(sink) => sink.deliver(text).map_err(|error| error.to_string()),
            Self::Portal(sink) => sink.deliver(text).map_err(|error| error.to_string()),
        }
    }
}

#[derive(Default)]
struct CpalCapture {
    handle: Option<CaptureHandle>,
}

impl CaptureBackend for CpalCapture {
    fn open(&mut self, device: Option<&str>) -> Result<CaptureSession, AudioError> {
        self.handle = None;
        let (handle, receiver) = start_input(device)?;
        let sample_rate = handle.format().sample_rate;
        self.handle = Some(handle);
        Ok(CaptureSession::new(sample_rate, receiver))
    }

    fn close(&mut self) {
        self.handle = None;
    }
}

struct FakeEngine {
    transcript: String,
}

impl AsrEngine for FakeEngine {
    fn name(&self) -> &str {
        "fake"
    }

    fn transcribe(
        &mut self,
        request: &odeyoh_core::TranscriptionRequest,
    ) -> Result<odeyoh_core::Transcript, odeyoh_core::AsrError> {
        if request.audio().is_empty() {
            return Err(odeyoh_core::AsrError::EmptyAudio);
        }
        Ok(odeyoh_core::Transcript::new(
            self.transcript.clone(),
            Some(request.language()),
        ))
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let socket = match args.socket.clone() {
        Some(path) => path,
        None => default_socket_path().map_err(|error| error.to_string())?,
    };

    let engine = make_engine(&args)?;
    let sink = make_sink(args.sink)?;
    let options = DaemonOptions {
        language: args.lang,
        spoken_punctuation: args.spoken_punctuation,
        device: args.device.clone(),
    };

    let mut daemon = Daemon::new(
        engine,
        Box::new(sink),
        Box::new(CpalCapture::default()),
        options,
    );
    let mut server = DaemonServer::bind(&socket).map_err(|error| error.to_string())?;
    eprintln!(
        "odeyohd listening on {} (lang {}); press Ctrl-C to stop",
        socket.display(),
        args.lang
    );
    server.run(&mut daemon).map_err(|error| error.to_string())
}

fn make_sink(choice: SinkChoice) -> Result<DaemonSink, String> {
    match choice {
        SinkChoice::Stdout => Ok(DaemonSink::Stdout(odeyoh_input::stdout())),
        SinkChoice::Wayland => WaylandTextDelivery::connect()
            .map(DaemonSink::Wayland)
            .map_err(|error| format!("Wayland text delivery is unavailable: {error}")),
        SinkChoice::Ibus => IbusTextDelivery::connect()
            .map(DaemonSink::Ibus)
            .map_err(|error| format!("IBus text delivery is unavailable: {error}")),
        SinkChoice::Fcitx => FcitxTextDelivery::bind()
            .map(DaemonSink::Fcitx)
            .map_err(|error| format!("Fcitx5 text delivery is unavailable: {error}")),
        SinkChoice::Portal => PortalTextDelivery::connect()
            .map(DaemonSink::Portal)
            .map_err(|error| format!("Portal text delivery is unavailable: {error}")),
    }
}

fn make_engine(args: &Args) -> Result<Box<dyn AsrEngine>, String> {
    match args.engine {
        EngineChoice::Fake => {
            let transcript = args
                .fake_transcript
                .clone()
                .ok_or_else(|| "--engine fake requires --fake-transcript <TEXT>".to_owned())?;
            Ok(Box::new(FakeEngine { transcript }))
        }
        EngineChoice::Parakeet | EngineChoice::Auto => {
            let model_dir = resolve_model_dir(args.model.clone())?;
            ParakeetEngine::load(model_dir)
                .map(|engine| Box::new(engine) as Box<dyn AsrEngine>)
                .map_err(|error| error.to_string())
        }
        EngineChoice::Whisper => make_whisper_engine(args.model.clone()),
    }
}

fn resolve_model_dir(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return Ok(dir);
    }
    if let Some(dir) = env::var_os("ODEYOH_MODEL_DIR").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(dir));
    }

    let spec = find_model("parakeet").map_err(|error| error.to_string())?;
    let store = ModelStore::from_env().map_err(|error| error.to_string())?;
    store.installed_model_dir(&spec).ok_or_else(|| {
        format!(
            "model `{}` is not installed in `{}`; run `odeyoh models install parakeet` or pass --model <DIR>",
            spec.id,
            store.root().display()
        )
    })
}

#[cfg(feature = "whisper")]
fn make_whisper_engine(model: Option<PathBuf>) -> Result<Box<dyn AsrEngine>, String> {
    let path = resolve_whisper_model_path(model)?;
    WhisperEngine::load(path)
        .map(|engine| Box::new(engine) as Box<dyn AsrEngine>)
        .map_err(|error| error.to_string())
}

#[cfg(feature = "whisper")]
fn resolve_whisper_model_path(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    if let Some(path) = env::var_os("ODEYOH_WHISPER_MODEL").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(path));
    }

    let spec = find_model("whisper").map_err(|error| error.to_string())?;
    let store = ModelStore::from_env().map_err(|error| error.to_string())?;
    let model_dir = store.installed_model_dir(&spec).ok_or_else(|| {
        format!(
            "model `{}` is not installed in `{}`; run `odeyoh models install whisper` or pass --model <FILE> (a whisper.cpp GGML .bin model, or set ODEYOH_WHISPER_MODEL)",
            spec.id,
            store.root().display()
        )
    })?;
    Ok(spec.artifact_path(&model_dir))
}

#[cfg(not(feature = "whisper"))]
fn make_whisper_engine(_model: Option<PathBuf>) -> Result<Box<dyn AsrEngine>, String> {
    Err(
        "whisper engine support is not enabled in this build; rebuild with `cargo build -p odeyohd --features whisper`"
            .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use odeyoh_core::{PcmAudio, TranscriptionRequest};

    fn args(engine: EngineChoice, model: Option<PathBuf>, fake_transcript: Option<&str>) -> Args {
        Args {
            socket: None,
            lang: Language::English,
            engine,
            model,
            fake_transcript: fake_transcript.map(str::to_owned),
            spoken_punctuation: false,
            device: None,
            sink: SinkChoice::Stdout,
        }
    }

    #[test]
    fn fake_engine_requires_a_transcript_and_returns_it() {
        let error = make_engine(&args(EngineChoice::Fake, None, None))
            .err()
            .expect("fake engine without transcript must fail");
        assert!(error.contains("--fake-transcript"), "{error}");

        let mut engine = make_engine(&args(EngineChoice::Fake, None, Some("hola"))).unwrap();
        let audio = PcmAudio::new(16_000, vec![0.1; 16_000]).unwrap();
        let request = TranscriptionRequest::new(audio, Language::Spanish);
        let transcript = engine.transcribe(&request).unwrap();
        assert_eq!(transcript.text(), "hola");
        assert_eq!(engine.name(), "fake");

        let empty = TranscriptionRequest::new(
            PcmAudio::new(16_000, Vec::new()).unwrap(),
            Language::English,
        );
        assert!(engine.transcribe(&empty).is_err());
    }

    #[test]
    fn explicit_model_paths_report_load_failures() {
        let missing_dir = PathBuf::from("/definitely/not/a/parakeet/model");
        let error = make_engine(&args(EngineChoice::Parakeet, Some(missing_dir), None))
            .err()
            .expect("missing parakeet model must fail");
        assert!(error.contains("Parakeet"), "{error}");

        let error = make_engine(&args(
            EngineChoice::Auto,
            Some(PathBuf::from("/definitely/not/a/parakeet/model")),
            None,
        ))
        .err()
        .expect("missing auto model must fail");
        assert!(error.contains("Parakeet"), "{error}");

        #[cfg(feature = "whisper")]
        {
            let missing_file = PathBuf::from("/definitely/not/a/whisper/model.bin");
            let error = make_engine(&args(EngineChoice::Whisper, Some(missing_file), None))
                .err()
                .expect("missing whisper model must fail");
            assert!(error.contains("Whisper"), "{error}");
        }
    }

    #[test]
    fn stdout_sink_is_selectable_and_inert_for_focus() {
        let mut sink = make_sink(SinkChoice::Stdout).unwrap();
        let focus = sink.focus_token().unwrap();
        assert!(!focus.is_ime_focused());
        sink.deliver("hola", &focus).unwrap();
    }
}

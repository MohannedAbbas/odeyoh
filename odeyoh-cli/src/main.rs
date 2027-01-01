use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};
use odeyoh_asr::ParakeetEngine;
#[cfg(feature = "whisper")]
use odeyoh_asr::WhisperEngine;
use odeyoh_audio::{
    Segmenter, SegmenterConfig, canonicalize_pcm, list_input_devices, load_wav, start_input,
};
use odeyoh_core::{
    AsrEngine, AsrError, Language, SinkError, TextSink, Transcript, TranscriptionRequest,
};
use odeyoh_eval::{Fixture, FixtureManifest, FixtureVerdict, ManifestError, Metrics};
use odeyoh_fcitx::FcitxTextDelivery;
use odeyoh_ibus::IbusTextDelivery;
use odeyoh_input::{InputError, WaylandInputMethod, WaylandTextDelivery, WaylandVirtualKeyboard};
use odeyoh_models::{InstallPhase, ModelError, ModelStore, catalog, find_model};
use odeyoh_portal::PortalTextDelivery;
use odeyoh_text::{TextOptions, TextPipeline};
use odeyohd::{Command as DaemonCommand, ControlError, default_socket_path, send_command};
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Parser)]
#[command(name = "odeyoh", version, about = "Local speech-to-text for Linux")]
struct Cli {
    /// Control socket for talking to a running odeyohd
    #[arg(long, global = true)]
    socket: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Transcribe a WAV file locally
    Transcribe(TranscribeArgs),
    /// Evaluate fixtures against predictions or a local Parakeet model
    Report(ReportArgs),
    /// Dictate from the microphone: segment speech, transcribe and print text
    Listen(ListenArgs),
    /// List audio input devices
    Devices,
    /// Manage locally cached ASR models
    Models(ModelsArgs),
    /// Commit text into the focused Wayland, IBus, Fcitx5 or portal input
    Deliver(DeliverArgs),
    /// Toggle dictation in a running odeyohd (bind this to a desktop shortcut)
    Toggle,
    /// Start dictation in a running odeyohd
    Start,
    /// Stop dictation and deliver the final utterance
    Stop,
    /// Cancel dictation in a running odeyohd, discarding buffered speech
    Cancel,
    /// Show whether odeyohd is idle or recording
    Status,
    /// Ask odeyohd to exit
    Shutdown,
}

#[derive(Debug, Args)]
struct DeliverArgs {
    /// Text to insert at the cursor
    #[arg(long)]
    text: String,

    /// How long to wait for an active Wayland text input, in milliseconds
    #[arg(long, default_value_t = 5_000)]
    wait_ms: u64,

    /// Delivery path: auto prefers Wayland, then IBus, Fcitx5, then the portal
    #[arg(long, value_enum, default_value_t = DeliverMethod::Auto)]
    method: DeliverMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum DeliverMethod {
    /// Try Wayland delivery, then IBus, Fcitx5, then the RemoteDesktop portal
    Auto,
    /// Only use zwp_input_method_v2 (text-input-v3 clients)
    InputMethod,
    /// Only use zwp_virtual_keyboard_v1 after waiting wait-ms for you to focus the target
    VirtualKeyboard,
    /// Commit through a running IBus daemon (GNOME/IBus desktops)
    Ibus,
    /// Commit through the odeyoh Fcitx5 addon (KDE/Fcitx5 sessions)
    Fcitx,
    /// Inject keysyms through the xdg-desktop-portal RemoteDesktop session
    Portal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum SinkChoice {
    /// Write transcripts to stdout
    Stdout,
    /// Commit transcripts into the focused Wayland text input (input-method-v2)
    Wayland,
    /// Commit transcripts through a running IBus daemon
    Ibus,
    /// Commit transcripts through the odeyoh Fcitx5 addon
    Fcitx,
    /// Inject transcripts through the RemoteDesktop portal
    Portal,
}

#[derive(Debug, Args)]
struct ModelsArgs {
    #[command(subcommand)]
    command: ModelsCommand,
}

#[derive(Debug, Subcommand)]
enum ModelsCommand {
    /// List curated models and whether each is installed
    List,
    /// Download, verify and install a model
    Install {
        /// Model id or alias (default: parakeet)
        #[arg(default_value = "parakeet")]
        model: String,
    },
    /// Verify the files of an installed model
    Verify {
        /// Model id or alias (default: parakeet)
        #[arg(default_value = "parakeet")]
        model: String,
    },
    /// Print the cache directory for a model
    Path {
        /// Model id or alias (default: parakeet)
        #[arg(default_value = "parakeet")]
        model: String,
    },
}

#[derive(Debug, Args)]
struct TranscribeArgs {
    /// WAV file to transcribe (canonicalized to 16 kHz mono)
    input: PathBuf,

    /// Language hint: en or es (region suffixes such as es-MX are accepted)
    #[arg(long, default_value = "en")]
    lang: Language,

    /// ASR engine to use
    #[arg(long, value_enum, default_value_t = EngineChoice::Auto)]
    engine: EngineChoice,

    /// Directory containing a Parakeet int8 ONNX model (or set ODEYOH_MODEL_DIR)
    #[arg(long)]
    model: Option<PathBuf>,

    /// Development/test only: transcript to return with --engine fake
    #[arg(long)]
    fake_transcript: Option<String>,

    /// Convert spoken punctuation commands such as "comma" or "punto"
    #[arg(long)]
    spoken_punctuation: bool,

    /// Emit a JSON object instead of plain text
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ReportArgs {
    /// Fixture manifest (TOML)
    #[arg(long, default_value = "fixtures/manifest.toml")]
    manifest: PathBuf,

    /// JSON object mapping fixture id to hypothesis text (offline evaluation)
    #[arg(long)]
    predictions: Option<PathBuf>,

    /// Directory containing a Parakeet int8 ONNX model (or set ODEYOH_MODEL_DIR)
    #[arg(long)]
    model: Option<PathBuf>,

    /// Emit a JSON object instead of a plain table
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ListenArgs {
    /// Language hint: en or es
    #[arg(long, default_value = "en")]
    lang: Language,

    /// ASR engine to use
    #[arg(long, value_enum, default_value_t = EngineChoice::Auto)]
    engine: EngineChoice,

    /// Directory containing a Parakeet int8 ONNX model (or set ODEYOH_MODEL_DIR)
    #[arg(long)]
    model: Option<PathBuf>,

    /// Development/test only: transcript to return with --engine fake
    #[arg(long)]
    fake_transcript: Option<String>,

    /// Convert spoken punctuation commands such as "comma" or "punto"
    #[arg(long)]
    spoken_punctuation: bool,

    /// Stop after the first finalized utterance and exit
    #[arg(long)]
    once: bool,

    /// Input device id from `odeyoh devices` (default: system default input)
    #[arg(long)]
    device: Option<String>,

    /// Where finalized transcripts go
    #[arg(long, value_enum, default_value_t = SinkChoice::Stdout)]
    sink: SinkChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum EngineChoice {
    /// Use Parakeet when a model directory is configured
    Auto,
    /// NVIDIA Parakeet TDT 0.6B v3 (int8, ONNX)
    Parakeet,
    /// whisper.cpp GGML model (requires the `whisper` build feature and `--model <FILE>`)
    Whisper,
    /// Deterministic development engine (requires --fake-transcript)
    Fake,
}

#[derive(Debug, Error)]
enum CliError {
    #[error("failed to load audio `{path}`: {source}")]
    Audio {
        path: String,
        #[source]
        source: odeyoh_audio::AudioError,
    },

    #[error("configuration error: {0}")]
    Config(String),

    #[error(transparent)]
    Manifest(#[from] ManifestError),

    #[error("predictions error: {0}")]
    Predictions(String),

    #[error("{0} fixture(s) failed evaluation thresholds")]
    ReportFailed(usize),

    #[error("audio error: {0}")]
    AudioRuntime(String),

    #[error(transparent)]
    Control(#[from] ControlError),

    #[error("odeyohd reported an error: {0}")]
    DaemonError(String),

    #[error(transparent)]
    Models(#[from] ModelError),

    #[error(transparent)]
    Asr(#[from] AsrError),

    #[error(transparent)]
    Sink(#[from] SinkError),

    #[error("failed to serialize JSON output: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Serialize)]
struct JsonOutput<'a> {
    text: &'a str,
    language: Language,
    engine: &'a str,
    audio: AudioMetadata,
}

#[derive(Serialize)]
struct AudioMetadata {
    sample_rate: u32,
    samples: usize,
    duration_secs: f64,
}

#[derive(Serialize)]
struct ReportOutput {
    manifest: String,
    engine: String,
    passed: bool,
    results: Vec<ReportFixture>,
}

#[derive(Serialize)]
struct ReportFixture {
    id: String,
    language: Language,
    metrics: Metrics,
    max_wer: f64,
    max_cer: f64,
    missing_key_terms: Vec<String>,
    passed: bool,
}

/// Deterministic engine used by CLI tests and for exercising the WAV/text
/// pipeline without downloading a model.
struct FakeEngine {
    transcript: String,
}

impl AsrEngine for FakeEngine {
    fn name(&self) -> &str {
        "fake"
    }

    fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
        if request.audio().is_empty() {
            return Err(AsrError::EmptyAudio);
        }
        Ok(Transcript::new(
            self.transcript.clone(),
            Some(request.language()),
        ))
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<(), CliError> {
    let Cli { socket, command } = cli;
    match command {
        Command::Transcribe(args) => transcribe(args),
        Command::Report(args) => report(args),
        Command::Listen(args) => listen(args),
        Command::Devices => devices(),
        Command::Models(args) => models(args),
        Command::Deliver(args) => deliver(args),
        Command::Toggle => control(socket, DaemonCommand::Toggle),
        Command::Start => control(socket, DaemonCommand::Start),
        Command::Stop => control(socket, DaemonCommand::Stop),
        Command::Cancel => control(socket, DaemonCommand::Cancel),
        Command::Status => control(socket, DaemonCommand::Status),
        Command::Shutdown => control(socket, DaemonCommand::Shutdown),
    }
}

fn control(socket: Option<PathBuf>, command: DaemonCommand) -> Result<(), CliError> {
    let socket = match socket {
        Some(path) => path,
        None => default_socket_path()?,
    };
    let response = send_command(&socket, &command)?;
    if !response.ok {
        return Err(CliError::DaemonError(
            response
                .error
                .unwrap_or_else(|| "daemon rejected the command".to_owned()),
        ));
    }

    let mut sink = odeyoh_input::stdout();
    sink.deliver(&response.state.to_string())?;
    Ok(())
}

fn transcribe(args: TranscribeArgs) -> Result<(), CliError> {
    let audio = load_wav(&args.input).map_err(|source| CliError::Audio {
        path: args.input.display().to_string(),
        source,
    })?;

    let request = TranscriptionRequest::new(audio, args.lang);
    let mut engine = build_engine(&args)?;
    let engine_name = engine.name().to_owned();
    let transcript = engine.transcribe(&request)?;

    let pipeline = TextPipeline::new();
    let text = pipeline.process(
        transcript.text(),
        args.lang,
        &TextOptions {
            spoken_punctuation: args.spoken_punctuation,
        },
    );

    let mut sink = odeyoh_input::stdout();

    if args.json {
        let audio = request.audio();
        let output = JsonOutput {
            text: &text,
            language: args.lang,
            engine: &engine_name,
            audio: AudioMetadata {
                sample_rate: audio.sample_rate(),
                samples: audio.samples().len(),
                duration_secs: audio.duration_secs(),
            },
        };
        let json = serde_json::to_string(&output)?;
        sink.deliver(&json)?;
    } else {
        sink.deliver(&text)?;
    }

    Ok(())
}

fn report(args: ReportArgs) -> Result<(), CliError> {
    let manifest = FixtureManifest::from_path(&args.manifest)?;

    let (engine_label, hypotheses) = if let Some(predictions_path) = &args.predictions {
        let raw = fs::read_to_string(predictions_path).map_err(|error| {
            CliError::Predictions(format!(
                "failed to read predictions `{}`: {error}",
                predictions_path.display()
            ))
        })?;
        let predictions: BTreeMap<String, String> =
            serde_json::from_str(&raw).map_err(|error| {
                CliError::Predictions(format!(
                    "invalid predictions JSON `{}`: {error}",
                    predictions_path.display()
                ))
            })?;

        for fixture in &manifest.fixtures {
            if !predictions.contains_key(&fixture.id) {
                return Err(CliError::Predictions(format!(
                    "predictions file is missing fixture id `{}`",
                    fixture.id
                )));
            }
        }

        ("predictions".to_owned(), predictions)
    } else {
        let model_dir = resolve_model_dir(args.model.clone(), " or pass --predictions <FILE>")?;
        let mut engine = ParakeetEngine::load(model_dir)?;
        let engine_name = engine.name().to_owned();
        let mut hypotheses = BTreeMap::new();

        for fixture in &manifest.fixtures {
            let path = manifest.resolve_path(&args.manifest, fixture);
            let audio = load_wav(&path).map_err(|source| CliError::Audio {
                path: path.display().to_string(),
                source,
            })?;
            let request = TranscriptionRequest::new(audio, fixture.language);
            let transcript = engine.transcribe(&request)?;
            hypotheses.insert(fixture.id.clone(), transcript.text().to_owned());
        }

        (engine_name, hypotheses)
    };

    let mut results = Vec::with_capacity(manifest.fixtures.len());
    let mut lines = Vec::with_capacity(manifest.fixtures.len());
    let mut failed = 0;

    for fixture in &manifest.fixtures {
        let hypothesis = hypotheses
            .get(&fixture.id)
            .map(String::as_str)
            .unwrap_or_default();
        let verdict = fixture.evaluate(hypothesis);
        if !verdict.passed {
            failed += 1;
        }
        lines.push(format_report_line(fixture, &verdict));
        results.push(ReportFixture {
            id: fixture.id.clone(),
            language: fixture.language,
            metrics: verdict.metrics,
            max_wer: fixture.max_wer,
            max_cer: fixture.max_cer,
            missing_key_terms: verdict.missing_key_terms,
            passed: verdict.passed,
        });
    }

    let passed = failed == 0;
    let output = if args.json {
        serde_json::to_string(&ReportOutput {
            manifest: args.manifest.display().to_string(),
            engine: engine_label,
            passed,
            results,
        })?
    } else {
        lines.join("\n")
    };

    let mut sink = odeyoh_input::stdout();
    sink.deliver(&output)?;

    if passed {
        Ok(())
    } else {
        Err(CliError::ReportFailed(failed))
    }
}

fn format_report_line(fixture: &Fixture, verdict: &FixtureVerdict) -> String {
    let metrics = verdict.metrics;
    if verdict.passed {
        return format!(
            "PASS {} WER={:.4} CER={:.4}",
            fixture.id, metrics.wer, metrics.cer
        );
    }

    let mut reasons = Vec::new();
    if metrics.wer > fixture.max_wer {
        reasons.push(format!("wer {:.4}>{:.4}", metrics.wer, fixture.max_wer));
    }
    if metrics.cer > fixture.max_cer {
        reasons.push(format!("cer {:.4}>{:.4}", metrics.cer, fixture.max_cer));
    }
    if !verdict.missing_key_terms.is_empty() {
        reasons.push(format!("missing {}", verdict.missing_key_terms.join(",")));
    }

    format!(
        "FAIL {} WER={:.4} CER={:.4} reasons={}",
        fixture.id,
        metrics.wer,
        metrics.cer,
        reasons.join("; ")
    )
}

fn build_engine(args: &TranscribeArgs) -> Result<Box<dyn AsrEngine>, CliError> {
    make_engine(
        args.engine,
        args.model.clone(),
        args.fake_transcript.clone(),
    )
}

fn make_engine(
    engine: EngineChoice,
    model: Option<PathBuf>,
    fake_transcript: Option<String>,
) -> Result<Box<dyn AsrEngine>, CliError> {
    match engine {
        EngineChoice::Fake => {
            let transcript = fake_transcript.ok_or_else(|| {
                CliError::Config("--engine fake requires --fake-transcript <TEXT>".to_owned())
            })?;
            Ok(Box::new(FakeEngine { transcript }))
        }
        EngineChoice::Parakeet | EngineChoice::Auto => {
            let model_dir = resolve_model_dir(model, "")?;
            Ok(Box::new(ParakeetEngine::load(model_dir)?))
        }
        EngineChoice::Whisper => make_whisper_engine(model),
    }
}

#[cfg(feature = "whisper")]
fn make_whisper_engine(model: Option<PathBuf>) -> Result<Box<dyn AsrEngine>, CliError> {
    Ok(Box::new(WhisperEngine::load(resolve_whisper_model_path(
        model,
    )?)?))
}

#[cfg(feature = "whisper")]
fn resolve_whisper_model_path(explicit: Option<PathBuf>) -> Result<PathBuf, CliError> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    if let Some(path) = env::var_os("ODEYOH_WHISPER_MODEL").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(path));
    }

    let spec = find_model("whisper")?;
    let store = ModelStore::from_env()?;
    let model_dir = store.installed_model_dir(&spec).ok_or_else(|| {
        CliError::Config(format!(
            "model `{}` is not installed in `{}`; run `odeyoh models install whisper` or pass --model <FILE> (a whisper.cpp GGML .bin model, or set ODEYOH_WHISPER_MODEL)",
            spec.id,
            store.root().display()
        ))
    })?;
    Ok(spec.artifact_path(&model_dir))
}

#[cfg(not(feature = "whisper"))]
fn make_whisper_engine(_model: Option<PathBuf>) -> Result<Box<dyn AsrEngine>, CliError> {
    Err(CliError::Config(
        "whisper engine support is not enabled in this build; rebuild with `cargo build -p odeyoh-cli --features whisper`"
            .to_owned(),
    ))
}

fn resolve_model_dir(explicit: Option<PathBuf>, extra_hint: &str) -> Result<PathBuf, CliError> {
    if let Some(dir) = explicit {
        return Ok(dir);
    }
    if let Some(dir) = env::var_os("ODEYOH_MODEL_DIR").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(dir));
    }

    let spec = find_model("parakeet")?;
    let store = ModelStore::from_env()?;
    store.installed_model_dir(&spec).ok_or_else(|| {
        CliError::Config(format!(
            "model `{}` is not installed in `{}`; run `odeyoh models install parakeet` or pass --model <DIR> (or set ODEYOH_MODEL_DIR){extra_hint}",
            spec.id,
            store.root().display()
        ))
    })
}

fn models(args: ModelsArgs) -> Result<(), CliError> {
    let store = ModelStore::from_env()?;
    let mut sink = odeyoh_input::stdout();

    match args.command {
        ModelsCommand::List => {
            let lines = catalog()
                .iter()
                .map(|spec| {
                    let status = if store.installed_model_dir(spec).is_some() {
                        "installed"
                    } else {
                        "not installed"
                    };
                    format!(
                        "{}  {}  alias={}  license={}  download={:.0} MB  on-disk={:.0} MB  {}",
                        spec.id,
                        status,
                        spec.alias().unwrap_or("-"),
                        spec.license,
                        spec.archive_size as f64 / 1_000_000.0,
                        spec.installed_size() as f64 / 1_000_000.0,
                        spec.name
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            sink.deliver(&lines)?;
        }
        ModelsCommand::Install { model } => {
            let spec = find_model(&model)?;
            let mut last_phase = None;
            let mut last_decile = None;
            let installed = store.install(&spec, &mut |progress| {
                if last_phase != Some(progress.phase) {
                    eprintln!("{}...", phase_label(progress.phase));
                    last_phase = Some(progress.phase);
                    last_decile = None;
                }
                if progress.phase == InstallPhase::Downloading && progress.bytes_total > 0 {
                    let decile = progress.bytes_done.saturating_mul(10) / progress.bytes_total;
                    if last_decile != Some(decile) && decile < 10 {
                        eprintln!("  {}%", decile * 10);
                        last_decile = Some(decile);
                    }
                }
            })?;
            sink.deliver(&format!("installed {} at {}", spec.id, installed.display()))?;
        }
        ModelsCommand::Verify { model } => {
            let spec = find_model(&model)?;
            store.verify(&spec)?;
            sink.deliver(&format!(
                "OK {} at {}",
                spec.id,
                store.model_dir(&spec).display()
            ))?;
        }
        ModelsCommand::Path { model } => {
            let spec = find_model(&model)?;
            let artifact = spec.artifact_path(&store.model_dir(&spec));
            sink.deliver(&artifact.display().to_string())?;
        }
    }

    Ok(())
}

fn phase_label(phase: InstallPhase) -> &'static str {
    match phase {
        InstallPhase::AlreadyInstalled => "already installed",
        InstallPhase::Downloading => "downloading",
        InstallPhase::VerifyingArchive => "verifying archive",
        InstallPhase::Extracting => "extracting",
        InstallPhase::VerifyingFiles => "verifying model files",
    }
}

#[derive(Debug, Clone, Copy)]
struct ListenOptions {
    language: Language,
    spoken_punctuation: bool,
}

struct ListenProcessor<'a> {
    segmenter: Segmenter,
    engine: &'a mut dyn AsrEngine,
    sink: &'a mut dyn TextSink,
    options: ListenOptions,
    stop_after: Option<usize>,
    delivered: usize,
}

impl<'a> ListenProcessor<'a> {
    fn new(
        sample_rate: u32,
        config: SegmenterConfig,
        engine: &'a mut dyn AsrEngine,
        sink: &'a mut dyn TextSink,
        options: ListenOptions,
        stop_after: Option<usize>,
    ) -> Result<Self, CliError> {
        let segmenter = Segmenter::new(sample_rate, config).map_err(audio_runtime)?;
        Ok(Self {
            segmenter,
            engine,
            sink,
            options,
            stop_after,
            delivered: 0,
        })
    }

    fn is_done(&self) -> bool {
        self.stop_after.is_some_and(|limit| self.delivered >= limit)
    }

    fn push(&mut self, mono: &[f32]) -> Result<usize, CliError> {
        if self.is_done() {
            return Ok(0);
        }

        let segments = self.segmenter.push(mono);
        let mut delivered = 0;
        for segment in segments {
            if self.is_done() {
                break;
            }
            self.handle_segment(segment)?;
            delivered += 1;
        }
        Ok(delivered)
    }

    fn flush(&mut self) -> Result<usize, CliError> {
        if self.is_done() {
            return Ok(0);
        }
        let Some(segment) = self.segmenter.flush() else {
            return Ok(0);
        };
        self.handle_segment(segment)?;
        Ok(1)
    }

    fn handle_segment(&mut self, segment: odeyoh_core::PcmAudio) -> Result<(), CliError> {
        let canonical =
            canonicalize_pcm(segment.samples(), segment.sample_rate(), 1).map_err(audio_runtime)?;
        let request = TranscriptionRequest::new(canonical, self.options.language);
        let transcript = self.engine.transcribe(&request)?;
        let text = TextPipeline::new().process(
            transcript.text(),
            self.options.language,
            &TextOptions {
                spoken_punctuation: self.options.spoken_punctuation,
            },
        );
        self.sink.deliver(&text)?;
        self.delivered += 1;
        Ok(())
    }
}

fn audio_runtime(error: odeyoh_audio::AudioError) -> CliError {
    CliError::AudioRuntime(error.to_string())
}

fn listen(args: ListenArgs) -> Result<(), CliError> {
    let mut engine = make_engine(args.engine, args.model, args.fake_transcript)?;
    let mut sink = build_sink(args.sink)?;
    let (capture, receiver) = start_input(args.device.as_deref()).map_err(audio_runtime)?;
    let format = capture.format();
    let options = ListenOptions {
        language: args.lang,
        spoken_punctuation: args.spoken_punctuation,
    };
    let stop_after = args.once.then_some(1);

    let mut processor = ListenProcessor::new(
        format.sample_rate,
        SegmenterConfig::default(),
        &mut *engine,
        &mut sink,
        options,
        stop_after,
    )?;

    eprintln!(
        "listening on {} Hz, {} channel(s); {}",
        format.sample_rate,
        format.channels,
        if args.once {
            "will stop after one utterance"
        } else {
            "press Ctrl-C to stop"
        }
    );

    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&interrupted);
    ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))
        .map_err(|error| CliError::Config(format!("failed to install Ctrl-C handler: {error}")))?;

    run_capture_loop(
        &mut processor,
        || receiver.recv_timeout(Duration::from_millis(50)),
        || interrupted.load(Ordering::SeqCst),
    )
}

fn run_capture_loop(
    processor: &mut ListenProcessor<'_>,
    mut recv: impl FnMut() -> Result<Vec<f32>, RecvTimeoutError>,
    should_stop: impl Fn() -> bool,
) -> Result<(), CliError> {
    loop {
        if should_stop() {
            break;
        }

        match recv() {
            Ok(chunk) => {
                processor.push(&chunk)?;
                if processor.is_done() {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    processor.flush()?;
    Ok(())
}

enum OutputSink {
    Stdout(odeyoh_input::StdoutSink),
    Wayland(WaylandTextDelivery),
    Ibus(IbusTextDelivery),
    Fcitx(FcitxTextDelivery),
    Portal(PortalTextDelivery),
}

impl TextSink for OutputSink {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        match self {
            Self::Stdout(sink) => sink.deliver(text),
            Self::Wayland(sink) => sink.deliver(text),
            Self::Ibus(sink) => sink.deliver(text),
            Self::Fcitx(sink) => sink.deliver(text),
            Self::Portal(sink) => sink.deliver(text),
        }
    }
}

fn build_sink(choice: SinkChoice) -> Result<OutputSink, CliError> {
    match choice {
        SinkChoice::Stdout => Ok(OutputSink::Stdout(odeyoh_input::stdout())),
        SinkChoice::Wayland => WaylandTextDelivery::connect()
            .map(OutputSink::Wayland)
            .map_err(|error| {
                CliError::Config(format!("Wayland text delivery is unavailable: {error}"))
            }),
        SinkChoice::Ibus => IbusTextDelivery::connect()
            .map(OutputSink::Ibus)
            .map_err(|error| {
                CliError::Config(format!("IBus text delivery is unavailable: {error}"))
            }),
        SinkChoice::Fcitx => FcitxTextDelivery::bind()
            .map(OutputSink::Fcitx)
            .map_err(|error| {
                CliError::Config(format!("Fcitx5 text delivery is unavailable: {error}"))
            }),
        SinkChoice::Portal => PortalTextDelivery::connect()
            .map(OutputSink::Portal)
            .map_err(|error| {
                CliError::Config(format!("Portal text delivery is unavailable: {error}"))
            }),
    }
}

fn deliver(args: DeliverArgs) -> Result<(), CliError> {
    let wait = Duration::from_millis(args.wait_ms);
    let map_error = |error: InputError| CliError::Config(format!("text delivery failed: {error}"));

    match args.method {
        DeliverMethod::Auto => {
            let wayland_error = match WaylandTextDelivery::connect() {
                Ok(mut delivery) => {
                    delivery.commit_text(&args.text, wait).map_err(map_error)?;
                    None
                }
                Err(error) => Some(error.to_string()),
            };
            if let Some(wayland_error) = wayland_error {
                let ibus_error = match IbusTextDelivery::connect() {
                    Ok(mut delivery) => {
                        delivery.deliver(&args.text).map_err(|error| {
                            CliError::Config(format!("text delivery failed: {error}"))
                        })?;
                        None
                    }
                    Err(error) => Some(error.to_string()),
                };
                if let Some(ibus_error) = ibus_error {
                    let fcitx_wait = wait.min(Duration::from_millis(300));
                    let fcitx_error = match FcitxTextDelivery::bind() {
                        Ok(mut delivery) => match delivery.wait_for_addon(fcitx_wait) {
                            Ok(()) => {
                                delivery.deliver(&args.text).map_err(|error| {
                                    CliError::Config(format!("text delivery failed: {error}"))
                                })?;
                                None
                            }
                            Err(error) => Some(error.to_string()),
                        },
                        Err(error) => Some(error.to_string()),
                    };
                    if let Some(fcitx_error) = fcitx_error {
                        let portal_error = match PortalTextDelivery::connect() {
                            Ok(mut delivery) => {
                                delivery.deliver(&args.text).map_err(|error| {
                                    CliError::Config(format!("text delivery failed: {error}"))
                                })?;
                                None
                            }
                            Err(error) => Some(error.to_string()),
                        };
                        if let Some(portal_error) = portal_error {
                            return Err(CliError::Config(format!(
                                "text delivery is unavailable: Wayland: {wayland_error}; IBus: {ibus_error}; Fcitx: {fcitx_error}; Portal: {portal_error}"
                            )));
                        }
                    }
                }
            }
        }
        DeliverMethod::InputMethod => {
            let mut delivery = WaylandInputMethod::connect().map_err(|error| {
                CliError::Config(format!("Wayland text delivery is unavailable: {error}"))
            })?;
            delivery.commit_text(&args.text, wait).map_err(map_error)?;
        }
        DeliverMethod::VirtualKeyboard => {
            let mut delivery = WaylandVirtualKeyboard::connect().map_err(|error| {
                CliError::Config(format!("Wayland text delivery is unavailable: {error}"))
            })?;
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
            delivery
                .type_text(&args.text, Duration::from_millis(2))
                .map_err(map_error)?;
        }
        DeliverMethod::Ibus => {
            let mut delivery = IbusTextDelivery::connect().map_err(|error| {
                CliError::Config(format!("IBus text delivery is unavailable: {error}"))
            })?;
            delivery
                .deliver(&args.text)
                .map_err(|error| CliError::Config(format!("text delivery failed: {error}")))?;
        }
        DeliverMethod::Fcitx => {
            let mut delivery = FcitxTextDelivery::bind().map_err(|error| {
                CliError::Config(format!("Fcitx5 text delivery is unavailable: {error}"))
            })?;
            delivery.wait_for_addon(wait).map_err(|error| {
                CliError::Config(format!("Fcitx5 text delivery is unavailable: {error}"))
            })?;
            delivery
                .deliver(&args.text)
                .map_err(|error| CliError::Config(format!("text delivery failed: {error}")))?;
        }
        DeliverMethod::Portal => {
            let mut delivery = PortalTextDelivery::connect().map_err(|error| {
                CliError::Config(format!("Portal text delivery is unavailable: {error}"))
            })?;
            delivery
                .deliver(&args.text)
                .map_err(|error| CliError::Config(format!("text delivery failed: {error}")))?;
        }
    }

    let mut stdout = odeyoh_input::stdout();
    stdout.deliver("delivered")?;
    Ok(())
}

fn devices() -> Result<(), CliError> {
    let devices = list_input_devices().map_err(audio_runtime)?;
    if devices.is_empty() {
        return Err(CliError::Config("no input devices found".to_owned()));
    }

    let lines = devices
        .iter()
        .map(|device| {
            format!(
                "{} {} {}",
                if device.is_default { "*" } else { " " },
                device.id,
                device.name
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let mut sink = odeyoh_input::stdout();
    sink.deliver(&lines)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::f32::consts::TAU;
    use std::sync::mpsc::RecvTimeoutError;

    use super::*;
    use odeyoh_audio::SegmenterConfig;
    use odeyoh_core::{
        AsrEngine, AsrError, PcmAudio, SinkError, TextSink, Transcript, TranscriptionRequest,
    };

    struct RecordingEngine {
        reply: String,
        requests: Vec<TranscriptionRequest>,
    }

    impl AsrEngine for RecordingEngine {
        fn name(&self) -> &str {
            "recording"
        }

        fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
            self.requests.push(request.clone());
            Ok(Transcript::new(
                self.reply.clone(),
                Some(request.language()),
            ))
        }
    }

    #[derive(Default)]
    struct RecordingSink {
        delivered: Vec<String>,
    }

    impl TextSink for RecordingSink {
        fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
            self.delivered.push(text.to_owned());
            Ok(())
        }
    }

    fn config() -> SegmenterConfig {
        SegmenterConfig {
            frame_ms: 20,
            pre_roll_ms: 100,
            start_threshold: 0.05,
            end_threshold: 0.02,
            min_speech_ms: 100,
            min_silence_ms: 200,
            max_segment_ms: 2_000,
        }
    }

    fn sine(sample_rate: u32, ms: u32, amplitude: f32) -> Vec<f32> {
        let count = (sample_rate as u64 * ms as u64 / 1_000) as usize;
        (0..count)
            .map(|i| {
                let t = i as f32 / sample_rate as f32;
                (t * 440.0 * TAU).sin() * amplitude
            })
            .collect()
    }

    fn silence(sample_rate: u32, ms: u32) -> Vec<f32> {
        vec![0.0; (sample_rate as u64 * ms as u64 / 1_000) as usize]
    }

    fn join(parts: &[Vec<f32>]) -> Vec<f32> {
        parts.iter().flatten().copied().collect()
    }

    fn options(language: Language) -> ListenOptions {
        ListenOptions {
            language,
            spoken_punctuation: false,
        }
    }

    #[test]
    fn listen_processor_segments_audio_and_delivers_processed_text() {
        let mut engine = RecordingEngine {
            reply: "hola mundo signo de interrogación".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            ListenOptions {
                language: Language::Spanish,
                spoken_punctuation: true,
            },
            None,
        )
        .unwrap();

        let input = join(&[
            silence(16_000, 300),
            sine(16_000, 300, 0.5),
            silence(16_000, 300),
        ]);
        for chunk in input.chunks(160) {
            processor.push(chunk).unwrap();
        }
        processor.flush().unwrap();

        assert_eq!(processor.delivered, 1);
        assert_eq!(sink.delivered, vec!["¿hola mundo?"]);
        assert_eq!(engine.requests.len(), 1);
        assert_eq!(engine.requests[0].language(), Language::Spanish);
        assert_eq!(engine.requests[0].audio().sample_rate(), 16_000);
        assert!(!engine.requests[0].audio().is_empty());
    }

    #[test]
    fn listen_processor_once_stops_after_the_first_utterance() {
        let mut engine = RecordingEngine {
            reply: "hello".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::English),
            Some(1),
        )
        .unwrap();

        let two_bursts = join(&[
            silence(16_000, 300),
            sine(16_000, 300, 0.5),
            silence(16_000, 300),
            sine(16_000, 300, 0.5),
            silence(16_000, 300),
        ]);
        processor.push(&two_bursts).unwrap();
        assert!(processor.is_done());
        assert_eq!(processor.delivered, 1);

        // Further pushes and flush do nothing once the requested count is reached.
        processor.push(&two_bursts).unwrap();
        processor.flush().unwrap();
        assert_eq!(processor.delivered, 1);
        drop(processor);

        assert_eq!(engine.requests.len(), 1);
        assert_eq!(sink.delivered, vec!["hello"]);
    }

    #[test]
    fn listen_processor_flushes_speech_without_trailing_silence() {
        let mut engine = RecordingEngine {
            reply: "adiós".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::Spanish),
            None,
        )
        .unwrap();

        let input = join(&[silence(16_000, 300), sine(16_000, 300, 0.5)]);
        assert_eq!(processor.push(&input).unwrap(), 0);
        assert_eq!(processor.delivered, 0);

        assert_eq!(processor.flush().unwrap(), 1);
        assert_eq!(sink.delivered, vec!["adiós"]);
        assert_eq!(engine.requests.len(), 1);
    }

    #[test]
    fn listen_processor_resamples_a_48k_capture_to_16k_before_asr() {
        let mut engine = RecordingEngine {
            reply: "hola".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            48_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::Spanish),
            None,
        )
        .unwrap();

        let input = join(&[
            silence(48_000, 300),
            sine(48_000, 300, 0.5),
            silence(48_000, 300),
        ]);
        processor.push(&input).unwrap();
        processor.flush().unwrap();

        assert_eq!(engine.requests.len(), 1);
        let audio = engine.requests[0].audio();
        assert_eq!(audio.sample_rate(), 16_000);
        assert_eq!(audio.samples().len(), 6_400);
    }

    #[test]
    fn listen_processor_ignores_silence() {
        let mut engine = RecordingEngine {
            reply: "never".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::English),
            None,
        )
        .unwrap();

        processor.push(&silence(16_000, 1_000)).unwrap();
        processor.flush().unwrap();

        assert_eq!(processor.delivered, 0);
        assert!(engine.requests.is_empty());
        assert!(sink.delivered.is_empty());
    }

    #[test]
    fn listen_processor_uses_pcm_audio_type_from_core() {
        // Compile-time check that the processor's canonical audio is the shared core type.
        fn assert_pcm(_: &PcmAudio) {}
        let mut engine = RecordingEngine {
            reply: "x".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::English),
            None,
        )
        .unwrap();
        processor
            .push(&join(&[
                silence(16_000, 200),
                sine(16_000, 200, 0.5),
                silence(16_000, 300),
            ]))
            .unwrap();
        assert_pcm(engine.requests[0].audio());
    }

    #[test]
    fn capture_loop_flushes_active_speech_when_interrupted() {
        let mut engine = RecordingEngine {
            reply: "final words".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::English),
            None,
        )
        .unwrap();

        let speech = join(&[silence(16_000, 300), sine(16_000, 300, 0.5)]);
        let served = Cell::new(false);
        let interrupted = Cell::new(false);

        run_capture_loop(
            &mut processor,
            || {
                if served.replace(true) {
                    interrupted.set(true);
                    Err(RecvTimeoutError::Timeout)
                } else {
                    Ok(speech.clone())
                }
            },
            || interrupted.get(),
        )
        .unwrap();

        assert!(interrupted.get());
        assert!(served.get());
        drop(processor);
        assert_eq!(engine.requests.len(), 1);
        assert_eq!(sink.delivered, vec!["final words"]);
    }

    #[test]
    fn capture_loop_flushes_when_the_audio_stream_disconnects() {
        let mut engine = RecordingEngine {
            reply: "hola".to_owned(),
            requests: Vec::new(),
        };
        let mut sink = RecordingSink::default();
        let mut processor = ListenProcessor::new(
            16_000,
            config(),
            &mut engine,
            &mut sink,
            options(Language::Spanish),
            None,
        )
        .unwrap();

        let speech = join(&[silence(16_000, 300), sine(16_000, 300, 0.5)]);
        let sent = Cell::new(false);
        run_capture_loop(
            &mut processor,
            || {
                if sent.replace(true) {
                    Err(RecvTimeoutError::Disconnected)
                } else {
                    Ok(speech.clone())
                }
            },
            || false,
        )
        .unwrap();

        drop(processor);
        assert_eq!(engine.requests.len(), 1);
        assert_eq!(sink.delivered, vec!["hola"]);
    }
}

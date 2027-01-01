use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use odeyoh_asr::ParakeetEngine;
use odeyoh_audio::load_wav;
use odeyoh_core::{
    AsrEngine, AsrError, Language, SinkError, TextSink, Transcript, TranscriptionRequest,
};
use odeyoh_text::{TextOptions, TextPipeline};
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Parser)]
#[command(name = "odeyoh", version, about = "Local speech-to-text for Linux")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Transcribe a WAV file locally
    Transcribe(TranscribeArgs),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum EngineChoice {
    /// Use Parakeet when a model directory is configured
    Auto,
    /// NVIDIA Parakeet TDT 0.6B v3 (int8, ONNX)
    Parakeet,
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
    match cli.command {
        Command::Transcribe(args) => transcribe(args),
    }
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

fn build_engine(args: &TranscribeArgs) -> Result<Box<dyn AsrEngine>, CliError> {
    match args.engine {
        EngineChoice::Fake => {
            let transcript = args.fake_transcript.clone().ok_or_else(|| {
                CliError::Config("--engine fake requires --fake-transcript <TEXT>".to_owned())
            })?;
            Ok(Box::new(FakeEngine { transcript }))
        }
        EngineChoice::Parakeet | EngineChoice::Auto => {
            let model_dir = args
                .model
                .clone()
                .or_else(|| env::var_os("ODEYOH_MODEL_DIR").map(PathBuf::from));

            let Some(model_dir) = model_dir else {
                return Err(CliError::Config(
                    "no model directory configured: pass --model <DIR> or set ODEYOH_MODEL_DIR (or use --engine fake for pipeline tests)"
                        .to_owned(),
                ));
            };

            Ok(Box::new(ParakeetEngine::load(model_dir)?))
        }
    }
}

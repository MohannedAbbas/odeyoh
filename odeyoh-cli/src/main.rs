use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use odeyoh_asr::ParakeetEngine;
use odeyoh_audio::load_wav;
use odeyoh_core::{
    AsrEngine, AsrError, Language, SinkError, TextSink, Transcript, TranscriptionRequest,
};
use odeyoh_eval::{Fixture, FixtureManifest, FixtureVerdict, ManifestError, Metrics};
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
    /// Evaluate fixtures against predictions or a local Parakeet model
    Report(ReportArgs),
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
    Manifest(#[from] ManifestError),

    #[error("predictions error: {0}")]
    Predictions(String),

    #[error("{0} fixture(s) failed evaluation thresholds")]
    ReportFailed(usize),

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
    match cli.command {
        Command::Transcribe(args) => transcribe(args),
        Command::Report(args) => report(args),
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
        let model_dir = args
            .model
            .clone()
            .or_else(|| env::var_os("ODEYOH_MODEL_DIR").map(PathBuf::from))
            .ok_or_else(|| {
                CliError::Config(
                    "report needs either --predictions <FILE> or a Parakeet model: pass --model <DIR> or set ODEYOH_MODEL_DIR"
                        .to_owned(),
                )
            })?;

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

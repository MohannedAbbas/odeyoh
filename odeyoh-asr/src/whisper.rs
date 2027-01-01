use std::path::Path;

use odeyoh_core::{AsrEngine, AsrError, Transcript, TranscriptionRequest};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const ENGINE_NAME: &str = "whisper";

/// A whisper.cpp GGML model running locally through `whisper-rs`.
///
/// `WhisperContext` is loaded once and reused; one inference state is created
/// per utterance. The `whisper` feature must be enabled at compile time.
pub struct WhisperEngine {
    context: WhisperContext,
}

impl WhisperEngine {
    /// Load a whisper.cpp GGML model file (for example
    /// `ggml-large-v3-turbo-q5_0.bin`).
    pub fn load(model_path: impl AsRef<Path>) -> Result<Self, AsrError> {
        let model_path = model_path.as_ref();

        if !model_path.is_file() {
            return Err(AsrError::Model(format!(
                "failed to load Whisper model from {}: file not found or not a file",
                model_path.display()
            )));
        }

        let context =
            WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
                .map_err(|error| {
                    AsrError::Model(format!(
                        "failed to load Whisper model from {}: {error}",
                        model_path.display()
                    ))
                })?;

        Ok(Self { context })
    }
}

impl AsrEngine for WhisperEngine {
    fn name(&self) -> &str {
        ENGINE_NAME
    }

    fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
        let audio = request.audio();
        crate::validate_audio(audio, ENGINE_NAME)?;

        let mut state = self
            .context
            .create_state()
            .map_err(|error| AsrError::backend(ENGINE_NAME, error.to_string()))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(request.language().code()));
        params.set_translate(false);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        let threads = std::thread::available_parallelism()
            .map(|count| count.get().min(i32::MAX as usize) as i32)
            .unwrap_or(4);
        params.set_n_threads(threads);

        state
            .full(params, audio.samples())
            .map_err(|error| AsrError::backend(ENGINE_NAME, error.to_string()))?;

        let mut text = String::new();
        for segment in state.as_iter() {
            text.push_str(&segment.to_string());
        }

        Ok(Transcript::new(
            text.trim().to_owned(),
            Some(request.language()),
        ))
    }
}

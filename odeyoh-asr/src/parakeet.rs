use std::path::Path;

use odeyoh_core::{AsrEngine, AsrError, Transcript, TranscriptionRequest};
use transcribe_rs::onnx::Quantization;
use transcribe_rs::onnx::parakeet::{ParakeetModel, ParakeetParams};

const ENGINE_NAME: &str = "parakeet";

/// NVIDIA Parakeet TDT 0.6B v3 (int8) running locally through ONNX Runtime.
///
/// The model directory must contain the int8 ONNX files and `vocab.txt` from
/// the Parakeet v3 export (`encoder-model.int8.onnx`, `decoder_joint-model.int8.onnx`,
/// `nemo128.onnx`, `vocab.txt`).
pub struct ParakeetEngine {
    model: ParakeetModel,
}

impl ParakeetEngine {
    /// Load a Parakeet int8 model directory.
    pub fn load(model_dir: impl AsRef<Path>) -> Result<Self, AsrError> {
        let model_dir = model_dir.as_ref();
        let model = ParakeetModel::load(model_dir, &Quantization::Int8).map_err(|error| {
            AsrError::Model(format!(
                "failed to load Parakeet model from {}: {error}",
                model_dir.display()
            ))
        })?;
        Ok(Self { model })
    }
}

impl AsrEngine for ParakeetEngine {
    fn name(&self) -> &str {
        ENGINE_NAME
    }

    fn transcribe(&mut self, request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
        let audio = request.audio();
        crate::validate_audio(audio, ENGINE_NAME)?;

        let params = ParakeetParams {
            language: Some(request.language().code().to_owned()),
            ..Default::default()
        };

        let result = self
            .model
            .transcribe_with(audio.samples(), &params)
            .map_err(|error| AsrError::backend(ENGINE_NAME, error.to_string()))?;

        Ok(Transcript::new(
            result.text.trim().to_owned(),
            Some(request.language()),
        ))
    }
}

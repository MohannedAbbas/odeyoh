use std::path::Path;

use odeyoh_core::{AsrEngine, AsrError, PcmAudio, Transcript, TranscriptionRequest};
use transcribe_rs::onnx::Quantization;
use transcribe_rs::onnx::parakeet::{ParakeetModel, ParakeetParams};

const ENGINE_NAME: &str = "parakeet";
const REQUIRED_SAMPLE_RATE: u32 = 16_000;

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
        validate_audio(audio)?;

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

fn validate_audio(audio: &PcmAudio) -> Result<(), AsrError> {
    if audio.is_empty() {
        return Err(AsrError::EmptyAudio);
    }
    if audio.sample_rate() != REQUIRED_SAMPLE_RATE {
        return Err(AsrError::backend(
            ENGINE_NAME,
            format!(
                "expected {REQUIRED_SAMPLE_RATE} Hz mono audio, got {} Hz",
                audio.sample_rate()
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_audio_rejects_empty_and_non_canonical_rates() {
        let empty = PcmAudio::new(16_000, Vec::new()).unwrap();
        assert_eq!(validate_audio(&empty), Err(AsrError::EmptyAudio));

        let wrong_rate = PcmAudio::new(48_000, vec![0.0; 8]).unwrap();
        assert!(matches!(
            validate_audio(&wrong_rate),
            Err(AsrError::Backend { .. })
        ));

        let canonical = PcmAudio::new(16_000, vec![0.0; 8]).unwrap();
        assert_eq!(validate_audio(&canonical), Ok(()));
    }
}

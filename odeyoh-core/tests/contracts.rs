use std::str::FromStr;

use odeyoh_core::{
    AsrEngine, AsrError, AudioError, Language, PcmAudio, SinkError, TextSink, Transcript,
    TranscriptionRequest,
};

struct EchoSink {
    delivered: Vec<String>,
}

impl TextSink for EchoSink {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        self.delivered.push(text.to_owned());
        Ok(())
    }
}

struct OneShotEngine {
    reply: Transcript,
}

impl AsrEngine for OneShotEngine {
    fn name(&self) -> &str {
        "one-shot"
    }

    fn transcribe(&mut self, _request: &TranscriptionRequest) -> Result<Transcript, AsrError> {
        Ok(self.reply.clone())
    }
}

#[test]
fn language_codes_round_trip() {
    for (language, code) in [(Language::English, "en"), (Language::Spanish, "es")] {
        assert_eq!(language.code(), code);
        assert_eq!(Language::from_str(code).unwrap(), language);
    }
}

#[test]
fn language_parsing_accepts_region_suffixes_and_case() {
    assert_eq!(Language::parse_code("en-US").unwrap(), Language::English);
    assert_eq!(Language::parse_code("EN_gb").unwrap(), Language::English);
    assert_eq!(Language::parse_code("es-MX").unwrap(), Language::Spanish);
    assert_eq!(Language::parse_code("ES_419").unwrap(), Language::Spanish);
}

#[test]
fn language_parsing_rejects_unknown_codes() {
    let error = Language::from_str("fr-FR").unwrap_err();
    assert!(error.to_string().contains("fr-FR"));

    let error = Language::from_str("fr").unwrap_err();
    assert!(error.to_string().contains("fr"));
}

#[test]
fn pcm_audio_validates_sample_rate_and_samples() {
    let audio = PcmAudio::new(16_000, vec![0.0, 0.5, -0.5]).unwrap();
    assert_eq!(audio.sample_rate(), 16_000);
    assert_eq!(audio.samples(), &[0.0, 0.5, -0.5]);
    assert!((audio.duration_secs() - 3.0 / 16_000.0).abs() < 1e-12);
    assert!(!audio.is_empty());

    assert_eq!(
        PcmAudio::new(0, vec![0.0]).unwrap_err(),
        AudioError::ZeroSampleRate
    );
    assert_eq!(
        PcmAudio::new(16_000, vec![0.0, f32::NAN]).unwrap_err(),
        AudioError::NonFiniteSample { index: 1 }
    );
}

#[test]
fn empty_audio_is_allowed_at_the_type_level() {
    let audio = PcmAudio::new(16_000, Vec::new()).unwrap();
    assert!(audio.is_empty());
    assert_eq!(audio.duration_secs(), 0.0);
}

#[test]
fn transcript_exposes_text_and_language() {
    let transcript = Transcript::new("hola mundo", Some(Language::Spanish));
    assert_eq!(transcript.text(), "hola mundo");
    assert_eq!(transcript.language(), Some(Language::Spanish));
    assert_eq!(transcript.into_text(), "hola mundo");
}

#[test]
fn request_carries_canonical_audio_and_language() {
    let audio = PcmAudio::new(16_000, vec![0.25; 160]).unwrap();
    let request = TranscriptionRequest::new(audio.clone(), Language::Spanish);
    assert_eq!(request.language(), Language::Spanish);
    assert_eq!(request.audio(), &audio);
    let (audio, language) = request.into_parts();
    assert_eq!(language, Language::Spanish);
    assert_eq!(audio.samples().len(), 160);
}

#[test]
fn engine_and_sink_are_object_safe_and_usable() {
    let audio = PcmAudio::new(16_000, vec![0.1; 16]).unwrap();
    let request = TranscriptionRequest::new(audio, Language::English);

    let mut engine: Box<dyn AsrEngine> = Box::new(OneShotEngine {
        reply: Transcript::new("hello", Some(Language::English)),
    });
    let transcript = engine.transcribe(&request).unwrap();

    let mut sink: Box<dyn TextSink> = Box::new(EchoSink {
        delivered: Vec::new(),
    });
    sink.deliver(transcript.text()).unwrap();

    let mut direct = EchoSink {
        delivered: Vec::new(),
    };
    direct.deliver(transcript.text()).unwrap();

    assert_eq!(engine.name(), "one-shot");
    assert_eq!(transcript.text(), "hello");
    assert_eq!(direct.delivered, vec!["hello"]);
}

#[test]
fn errors_have_useful_messages() {
    assert_eq!(
        AsrError::backend("fake", "script exhausted").to_string(),
        "backend fake failed: script exhausted"
    );
    assert_eq!(
        SinkError::failed("disk full").to_string(),
        "sink failed: disk full"
    );
}

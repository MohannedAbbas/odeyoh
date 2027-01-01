# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) with the
usual `0.x` caveat: APIs may change between minor versions until 1.0.

## [Unreleased]

### Added

- Initial workspace scaffold, each crate in its own top-level subfolder.
- `odeyoh-core`: languages, canonical `PcmAudio`, transcripts, `AsrEngine`,
  `TextSink`, and `ScriptedAsrEngine` behind `test-util`.
- `odeyoh-audio`: WAV decode (PCM16/24/32, float32), stereo downmix, sinc
  resampling to canonical 16 kHz mono.
- `odeyoh-audio::Segmenter`: energy VAD/endpointer with pre-roll, hysteresis,
  minimum speech duration, trailing-silence finalization, max-length splitting
  and flush-at-end-of-stream.
- `odeyoh-audio` capture: CPAL input enumeration (`list_input_devices`) and
  default/named input capture (`start_input`) with downmix callback,
  `downmix_interleaved`, and `CaptureHandle`/`CaptureFormat`.
- `odeyoh-asr`: `ParakeetEngine` adapter (int8 ONNX via `transcribe-rs`) with
  model/threshold tests and a real-model test gated by `ODEYOH_MODEL_CACHE`.
- `odeyoh-text`: English/Spanish deterministic pipeline, spoken punctuation,
  Spanish `¿`/`¡` openers, vocabulary replacements.
- `odeyoh-eval`: normalized WER/CER metrics, `FixtureManifest` TOML parsing
  and `Fixture::evaluate` (thresholds + key-term checks).
- `odeyoh-input`: `WriterSink`/stdout sinks; desktop delivery backends pending.
- `odeyoh-cli`: `odeyoh transcribe <wav>` with fake and Parakeet engines,
  plain/JSON output, English/Spanish language parsing.
- `odeyoh report`: evaluates all manifest fixtures with `--predictions <JSON>`
  or real Parakeet (`--model`), prints PASS/FAIL lines or JSON, and exits 1 on
  any threshold/key-term failure.
- `odeyoh listen`: captures the microphone, segments speech with pre-roll/VAD,
  resamples each utterance to 16 kHz mono, transcribes and prints processed
  text; `--once` stops after one utterance. `odeyoh devices` lists input
  devices. Loop tested with synthetic chunks + recording engine.
- WAV fixtures with provenance in `fixtures/manifest.toml`: English JFK clip
  (public domain) and Spanish Lingua Libre clip (CC0-1.0, 48 kHz resample case).
- TDD-style SDLC in `AGENTS.md` and `PLAN.md`; T0/T1 CI workflow and audit job.

### Verified

- Fast suite passes without models, network, microphone or sleeps.
- Real Parakeet TDT 0.6B v3 int8 run on 2026-12-31: WER 0.0 / CER 0.0 on both
  fixtures; 268 ms (English) and 112 ms (Spanish) inference on the dev machine.

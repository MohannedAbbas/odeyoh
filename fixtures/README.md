# Fixtures

Small, owned, license-clean WAV inputs for `odeyoh` TDD. Every measured speech
clip has an entry in [`manifest.toml`](manifest.toml) with its transcript, key
terms, initial WER/CER ceilings, license and source.

- `audio/en/jfk.wav` — 16 kHz mono PCM16, public domain excerpt distributed with
  [whisper.cpp](https://github.com/ggml-org/whisper.cpp).
- `audio/es/lingualibre_buen_entendedor.wav` — 48 kHz mono PCM16, CC0-1.0,
  speaker Rodrigo5260 via [Lingua Libre / Wikimedia Commons](https://commons.wikimedia.org/wiki/File:LL-Q1321_(spa)-Rodrigo5260-a_buen_entendedor,_pocas_palabras_bastan.wav).

Fast tests use these files as real WAV bytes with a scripted fake ASR engine.
Real Parakeet/Whisper tests are marked `#[ignore = "requires model"]` and run
with `ODEYOH_MODEL_CACHE` populated.

Synthetic WAVs (silence, tones, noise, malformed headers, 48 kHz/stereo
variants) are generated inside tests and are not checked in.

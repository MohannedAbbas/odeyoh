# odeyoh-audio

WAV decoding and canonicalization to **16 kHz mono `f32`** audio. Supports
16/24/32-bit integer PCM and 32-bit float WAV, averages channels for stereo
downmix, and uses `rubato` sinc resampling for non-16 kHz inputs.

```rust,no_run
use odeyoh_audio::load_wav;

let audio = load_wav("fixtures/audio/es/lingualibre_buen_entendedor.wav")?;
assert_eq!(audio.sample_rate(), 16_000);
# Ok::<(), odeyoh_audio::AudioError>(())
```

In-memory decoding is available through `decode_wav(&[u8])`; the lower-level
`canonicalize_pcm` handles already-decoded interleaved samples.

```sh
cargo test -p odeyoh-audio
```

Not yet: microphone capture, VAD, compressed formats.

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

## Streaming VAD / segmentation

`Segmenter` is a deterministic energy-based endpointer for mono streams:
20 ms analysis frames, pre-roll so the first syllable is not lost, hysteresis
(`start_threshold` > `end_threshold`), minimum speech duration, trailing-silence
finalization and a maximum segment length. It emits native-rate `PcmAudio`
segments; `canonicalize_pcm` then produces canonical 16 kHz mono for ASR.

```rust,no_run
use odeyoh_audio::{Segmenter, SegmenterConfig};

let mut segmenter = Segmenter::new(16_000, SegmenterConfig::default())?;
let finalized = segmenter.push(&mono_samples);
if let Some(last) = segmenter.flush() {
    // transcribe the final utterance
}
# Ok::<(), odeyoh_audio::AudioError>(())
```

## Microphone capture

`list_input_devices()` and `start_input(device_id: Option<&str>)` use CPAL
(ALSA on Linux). The default input device is marked; the returned callback
downmixes interleaved samples to mono at the device's native rate and sends
chunks over an `mpsc::Receiver`. Keep the `CaptureHandle` alive while
capturing; dropping it stops the stream.

`Segmenter` accepts that native rate and `canonicalize_pcm` resamples each
finalized utterance to 16 kHz mono for ASR. Capture hardware is available in
`odeyoh devices` / `odeyoh listen`.

```sh
cargo test -p odeyoh-audio
```

Not yet: compressed formats, model-based VAD, native PipeWire capture.

use std::f32::consts::TAU;
use std::io::Cursor;
use std::path::PathBuf;

use odeyoh_audio::{
    AudioError, TARGET_SAMPLE_RATE, canonicalize_pcm, decode_wav, downmix_interleaved, load_wav,
};

fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join(relative)
}

fn wav_bytes(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
        for sample in samples {
            writer.write_sample(*sample).unwrap();
        }
        writer.finalize().unwrap();
    }
    cursor.into_inner()
}

fn tone(sample_rate: u32, seconds: f32, frequency: f32, amplitude: f32) -> Vec<i16> {
    let count = (sample_rate as f32 * seconds) as usize;
    (0..count)
        .map(|i| {
            let t = i as f32 / sample_rate as f32;
            ((t * frequency * TAU).sin() * amplitude * i16::MAX as f32) as i16
        })
        .collect()
}

#[test]
fn decodes_16k_mono_pcm16_fixture() {
    let audio = load_wav(fixture("audio/en/jfk.wav")).unwrap();
    assert_eq!(audio.sample_rate(), TARGET_SAMPLE_RATE);
    assert!(!audio.is_empty());
    assert!(
        (audio.duration_secs() - 11.0).abs() < 0.1,
        "duration {}",
        audio.duration_secs()
    );
}

#[test]
fn decodes_48k_spanish_fixture_to_canonical_16k() {
    let audio = load_wav(fixture("audio/es/lingualibre_buen_entendedor.wav")).unwrap();
    assert_eq!(audio.sample_rate(), TARGET_SAMPLE_RATE);
    assert!(!audio.is_empty());
    assert!(
        (audio.duration_secs() - 2.8).abs() < 0.2,
        "duration {}",
        audio.duration_secs()
    );
}

#[test]
fn decodes_in_memory_wav_and_preserves_samples() {
    let bytes = wav_bytes(16_000, 1, &[0, 16_384, -16_384, 32_767, -32_768]);
    let audio = decode_wav(&bytes).unwrap();
    assert_eq!(audio.sample_rate(), 16_000);
    assert_eq!(audio.samples().len(), 5);
    assert!((audio.samples()[0] - 0.0).abs() < 1e-4);
    assert!((audio.samples()[1] - 0.5).abs() < 1e-4);
    assert!((audio.samples()[2] + 0.5).abs() < 1e-4);
    assert!((audio.samples()[3] - 1.0).abs() < 1e-4);
    assert!((audio.samples()[4] + 1.0).abs() < 1e-4);
}

#[test]
fn downmixes_stereo_by_averaging_channels() {
    // left = 0.8, right = 0.4 (interleaved) => mono 0.6
    let bytes = wav_bytes(16_000, 2, &[26_214, 13_107, 26_214, 13_107]);
    let audio = decode_wav(&bytes).unwrap();
    assert_eq!(audio.sample_rate(), 16_000);
    assert_eq!(audio.samples().len(), 2);
    for sample in audio.samples() {
        assert!((sample - 0.6).abs() < 1e-4, "sample {sample}");
    }
}

#[test]
fn resamples_48k_tone_to_16k_with_expected_length_and_energy() {
    let bytes = wav_bytes(48_000, 1, &tone(48_000, 1.0, 440.0, 0.5));
    let audio = decode_wav(&bytes).unwrap();
    assert_eq!(audio.sample_rate(), TARGET_SAMPLE_RATE);
    assert!(
        (audio.samples().len() as isize - 16_000).abs() <= 64,
        "len {}",
        audio.samples().len()
    );
    let rms =
        (audio.samples().iter().map(|s| s * s).sum::<f32>() / audio.samples().len() as f32).sqrt();
    let expected = 0.5 / 2.0_f32.sqrt();
    assert!(
        (rms - expected).abs() < 0.05,
        "rms {rms}, expected {expected}"
    );
}

#[test]
fn canonicalize_pcm_downmixes_and_resamples() {
    let input: Vec<f32> = (0..48_000)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            (t * 440.0 * TAU).sin() * 0.25
        })
        .collect();
    let audio = canonicalize_pcm(&input, 48_000, 1).unwrap();
    assert_eq!(audio.sample_rate(), TARGET_SAMPLE_RATE);
    assert!((audio.samples().len() as isize - 16_000).abs() <= 64);
}

#[test]
fn downmixes_interleaved_f32_samples_and_rejects_zero_channels() {
    assert_eq!(
        downmix_interleaved(&[0.8, 0.4, -0.8, -0.4, 0.2, 0.2], 2).unwrap(),
        vec![0.6, -0.6, 0.2]
    );
    assert_eq!(
        downmix_interleaved(&[0.1, 0.2, 0.3], 1).unwrap(),
        vec![0.1, 0.2, 0.3]
    );
    assert!(matches!(
        downmix_interleaved(&[0.1, 0.2], 0),
        Err(AudioError::InvalidChannels(0))
    ));
}

#[test]
fn rejects_zero_channels() {
    let error = canonicalize_pcm(&[0.1, 0.2], 16_000, 0).unwrap_err();
    assert!(matches!(error, AudioError::InvalidChannels(0)));
}

#[test]
fn rejects_malformed_wav_bytes() {
    let error = decode_wav(b"not a wav file").unwrap_err();
    assert!(matches!(error, AudioError::Wav(_)));
}

#[test]
fn rejects_zero_sample_rate() {
    let error = canonicalize_pcm(&[0.1], 0, 1).unwrap_err();
    assert!(matches!(error, AudioError::Core(_)));
}

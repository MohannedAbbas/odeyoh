use std::f32::consts::TAU;

use odeyoh_audio::{AudioError, Segmenter, SegmenterConfig};

const RATE: u32 = 16_000;

fn config() -> SegmenterConfig {
    SegmenterConfig {
        frame_ms: 20,
        pre_roll_ms: 100,
        start_threshold: 0.05,
        end_threshold: 0.02,
        min_speech_ms: 100,
        min_silence_ms: 200,
        max_segment_ms: 2_000,
    }
}

fn sine(sample_rate: u32, ms: u32, amplitude: f32) -> Vec<f32> {
    let count = (sample_rate as u64 * ms as u64 / 1_000) as usize;
    (0..count)
        .map(|i| {
            let t = i as f32 / sample_rate as f32;
            (t * 440.0 * TAU).sin() * amplitude
        })
        .collect()
}

fn silence(sample_rate: u32, ms: u32) -> Vec<f32> {
    vec![0.0; (sample_rate as u64 * ms as u64 / 1_000) as usize]
}

fn join(parts: &[Vec<f32>]) -> Vec<f32> {
    parts.iter().flatten().copied().collect()
}

#[test]
fn silence_produces_no_segments() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    let segments = segmenter.push(&silence(RATE, 1_000));
    assert!(segments.is_empty());
    assert!(segmenter.flush().is_none());
    assert!(!segmenter.is_speech_active());
}

#[test]
fn speech_burst_produces_one_segment_with_pre_roll_and_without_trailing_silence() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    let input = join(&[silence(RATE, 400), sine(RATE, 300, 0.5), silence(RATE, 400)]);

    let segments = segmenter.push(&input);
    assert_eq!(segments.len(), 1, "expected one finalized utterance");

    let segment = &segments[0];
    assert_eq!(segment.sample_rate(), 16_000);
    // 100 ms pre-roll + 300 ms speech; trailing silence is trimmed.
    assert_eq!(segment.samples().len(), 6_400);
    assert!(!segment.is_empty());
    assert!(!segmenter.is_speech_active());
}

#[test]
fn chunked_pushes_produce_the_same_segment() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    let input = join(&[silence(RATE, 400), sine(RATE, 300, 0.5), silence(RATE, 400)]);

    let mut segments = Vec::new();
    for chunk in input.chunks(137) {
        segments.extend(segmenter.push(chunk));
    }
    segments.extend(segmenter.flush());

    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].samples().len(), 6_400);
}

#[test]
fn short_burst_is_discarded() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    // 60 ms is below the 100 ms minimum speech duration.
    let input = join(&[silence(RATE, 300), sine(RATE, 60, 0.5), silence(RATE, 300)]);
    let segments = segmenter.push(&input);
    assert!(segments.is_empty());
    assert!(segmenter.flush().is_none());
}

#[test]
fn flush_finalizes_speech_still_in_progress() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    let input = join(&[silence(RATE, 300), sine(RATE, 300, 0.5)]);
    assert!(segmenter.push(&input).is_empty());
    assert!(segmenter.is_speech_active());

    let segment = segmenter
        .flush()
        .expect("active speech is finalized on flush");
    assert_eq!(segment.samples().len(), 6_400);
    assert!(!segmenter.is_speech_active());
    assert!(segmenter.flush().is_none());
}

#[test]
fn hysteresis_keeps_quiet_speech_going_after_a_loud_start() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    let input = join(&[
        silence(RATE, 300),
        sine(RATE, 120, 0.5),  // above start threshold
        sine(RATE, 180, 0.03), // above end threshold, below start threshold
        silence(RATE, 300),
    ]);

    let segments = segmenter.push(&input);
    assert_eq!(
        segments.len(),
        1,
        "quiet continuation must not split the utterance"
    );
    // 100 ms pre-roll + 300 ms total speech.
    assert_eq!(segments[0].samples().len(), 6_400);
}

#[test]
fn quiet_signal_below_start_threshold_does_not_trigger() {
    let mut segmenter = Segmenter::new(RATE, config()).unwrap();
    let input = join(&[
        sine(RATE, 300, 0.03),
        silence(RATE, 300),
        sine(RATE, 300, 0.03),
    ]);
    assert!(segmenter.push(&input).is_empty());
    assert!(!segmenter.is_speech_active());
}

#[test]
fn continuous_speech_is_split_at_the_maximum_segment_length() {
    let mut cfg = config();
    cfg.max_segment_ms = 200;
    let mut segmenter = Segmenter::new(RATE, cfg).unwrap();

    let input = join(&[silence(RATE, 200), sine(RATE, 500, 0.5)]);
    let segments = segmenter.push(&input);

    assert_eq!(
        segments.len(),
        3,
        "500 ms of speech at 200 ms max => 3 segments"
    );
    assert_eq!(segments[0].samples().len(), 3_200);
    assert_eq!(segments[1].samples().len(), 3_200);
    assert_eq!(segments[2].samples().len(), 3_200);
}

#[test]
fn invalid_configurations_are_rejected() {
    let mut cfg = config();
    cfg.frame_ms = 0;
    assert!(matches!(
        Segmenter::new(RATE, cfg),
        Err(AudioError::InvalidConfig(_))
    ));

    let mut cfg = config();
    cfg.end_threshold = cfg.start_threshold + 0.1;
    assert!(matches!(
        Segmenter::new(RATE, cfg),
        Err(AudioError::InvalidConfig(_))
    ));

    let mut cfg = config();
    cfg.min_speech_ms = 0;
    assert!(matches!(
        Segmenter::new(RATE, cfg),
        Err(AudioError::InvalidConfig(_))
    ));

    let mut cfg = config();
    cfg.max_segment_ms = 10;
    assert!(matches!(
        Segmenter::new(RATE, cfg),
        Err(AudioError::InvalidConfig(_))
    ));

    assert!(matches!(
        Segmenter::new(0, config()),
        Err(AudioError::InvalidConfig(_))
    ));
}

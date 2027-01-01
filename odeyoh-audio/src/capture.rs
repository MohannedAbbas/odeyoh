use std::sync::mpsc::{self, Receiver};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, Stream, StreamConfig};

use crate::AudioError;

/// A selectable audio input device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Native format of an open capture stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

/// Keeps a capture stream alive. Dropping it stops the microphone.
pub struct CaptureHandle {
    _stream: Stream,
    format: CaptureFormat,
}

impl CaptureHandle {
    /// Native sample rate and channel count delivered by the callback.
    pub fn format(&self) -> CaptureFormat {
        self.format
    }
}

/// List input devices from the default CPAL host. The default input device is
/// marked with `is_default`.
pub fn list_input_devices() -> Result<Vec<InputDeviceInfo>, AudioError> {
    let host = cpal::default_host();
    let default_id = host
        .default_input_device()
        .and_then(|device| device.id().ok())
        .map(|id| id.to_string());

    let devices = host.input_devices().map_err(capture_error)?;
    let mut infos = Vec::new();

    for device in devices {
        let Ok(id) = device.id() else {
            continue;
        };
        let id = id.to_string();
        let name = device
            .description()
            .map(|description| description.to_string())
            .unwrap_or_else(|_| "Unknown input device".to_owned());
        infos.push(InputDeviceInfo {
            is_default: default_id.as_deref() == Some(id.as_str()),
            id,
            name,
        });
    }

    Ok(infos)
}

/// Open the system default input device.
pub fn start_default_input() -> Result<(CaptureHandle, Receiver<Vec<f32>>), AudioError> {
    start_input(None)
}

/// Open a named input device, or the default input device when `device_id` is
/// `None`.
///
/// The callback downmixes interleaved input to mono at the device's native
/// sample rate and sends chunks over the returned channel.
pub fn start_input(
    device_id: Option<&str>,
) -> Result<(CaptureHandle, Receiver<Vec<f32>>), AudioError> {
    let host = cpal::default_host();

    let device = if let Some(wanted) = device_id {
        host.input_devices()
            .map_err(capture_error)?
            .find(|device| {
                device
                    .id()
                    .map(|id| id.to_string() == wanted)
                    .unwrap_or(false)
            })
            .ok_or_else(|| AudioError::Capture(format!("input device `{wanted}` was not found")))?
    } else {
        host.default_input_device()
            .ok_or_else(|| AudioError::Capture("no default input device is available".to_owned()))?
    };

    let supported = device.default_input_config().map_err(capture_error)?;
    let format = CaptureFormat {
        sample_rate: supported.sample_rate(),
        channels: supported.channels(),
    };
    let stream_config = supported.config();

    let (sender, receiver) = mpsc::channel();
    let error_callback = |error: cpal::Error| {
        eprintln!("audio input stream error: {error}");
    };

    let stream = match supported.sample_format() {
        SampleFormat::I8 => build_stream::<i8>(&device, &stream_config, sender, error_callback)?,
        SampleFormat::I16 => build_stream::<i16>(&device, &stream_config, sender, error_callback)?,
        SampleFormat::I32 => build_stream::<i32>(&device, &stream_config, sender, error_callback)?,
        SampleFormat::F32 => build_stream::<f32>(&device, &stream_config, sender, error_callback)?,
        other => {
            return Err(AudioError::Capture(format!(
                "unsupported input sample format: {other}"
            )));
        }
    };

    stream.play().map_err(capture_error)?;

    Ok((
        CaptureHandle {
            _stream: stream,
            format,
        },
        receiver,
    ))
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    sender: mpsc::Sender<Vec<f32>>,
    error_callback: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<Stream, AudioError>
where
    T: cpal::SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &_| {
                let _ = sender.send(to_mono(data, channels));
            },
            error_callback,
            None,
        )
        .map_err(capture_error)
}

fn to_mono<T>(samples: &[T], channels: usize) -> Vec<f32>
where
    T: Sample,
    f32: FromSample<T>,
{
    if channels == 0 {
        return Vec::new();
    }

    samples
        .chunks_exact(channels)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|sample| f32::from_sample(*sample)).sum();
            sum / channels as f32
        })
        .collect()
}

fn capture_error(error: cpal::Error) -> AudioError {
    AudioError::Capture(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_mono_averages_frames_and_ignores_a_partial_trailing_frame() {
        assert_eq!(
            to_mono(&[0.8_f32, 0.4, -0.8, -0.4, 0.2, 0.2, 0.99], 2),
            vec![0.6, -0.6, 0.2]
        );
        assert_eq!(to_mono(&[0.1_f32, 0.2, 0.3], 1), vec![0.1, 0.2, 0.3]);
    }

    #[test]
    fn to_mono_returns_empty_for_zero_channels() {
        assert!(to_mono(&[0.1_f32, 0.2], 0).is_empty());
    }
}

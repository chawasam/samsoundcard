//! cpal output (WASAPI shared on Windows). The callback renders stereo into a
//! preallocated scratch buffer and spreads it over the device channels.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::{new, Controller};

const SCRATCH_FRAMES: usize = 8192;

/// Keeps the device stream alive; drop it to stop audio. Not `Send` on every platform,
/// so the app owns it on a dedicated thread.
pub struct OutputStream(#[allow(dead_code)] cpal::Stream);

pub fn list_output_devices() -> Vec<String> {
    cpal::default_host()
        .output_devices()
        .map(|it| it.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// The opened device's name, and a flag the stream's error callback raises when the device
/// disappears (unplugged headset, driver reset) so the app can rebuild the stream.
pub struct OutputInfo {
    pub device_name: String,
    pub lost: Arc<AtomicBool>,
}

/// Name of the current system default output device.
pub fn default_output_name() -> Option<String> {
    cpal::default_host().default_output_device().and_then(|d| d.name().ok())
}

pub fn start_output(device: Option<&str>, buffer_frames: u32) -> Result<(OutputStream, Controller, u32, OutputInfo), String> {
    let host = cpal::default_host();
    let dev = match device {
        Some(name) => host
            .output_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().map(|n| n == name).unwrap_or(false))
            .or_else(|| host.default_output_device()),
        None => host.default_output_device(),
    }
    .ok_or("no output device")?;

    let supported = dev.default_output_config().map_err(|e| e.to_string())?;
    if supported.sample_format() != SampleFormat::F32 {
        return Err(format!("unsupported sample format {:?}", supported.sample_format()));
    }
    let rate = supported.sample_rate().0;
    let channels = supported.channels() as usize;
    let mut config: StreamConfig = supported.config();
    let device_name = dev.name().unwrap_or_default();
    let lost = Arc::new(AtomicBool::new(false));

    let build = |config: &StreamConfig| -> Result<(cpal::Stream, Controller), String> {
        let (mut engine, controller) = new(rate);
        let mut scratch = vec![0.0f32; SCRATCH_FRAMES * 2];
        let lost_cb = lost.clone();
        let stream = dev
            .build_output_stream(
                config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let ch = channels.max(1);
                    for out in data.chunks_mut(SCRATCH_FRAMES * ch) {
                        let frames = out.len() / ch;
                        let buf = &mut scratch[..frames * 2];
                        engine.render(buf);
                        for (f, frame) in out.chunks_exact_mut(ch).enumerate() {
                            let (l, r) = (buf[f * 2], buf[f * 2 + 1]);
                            if ch == 1 {
                                frame[0] = (l + r) * 0.5;
                            } else {
                                frame[0] = l;
                                frame[1] = r;
                                for s in frame.iter_mut().skip(2) {
                                    *s = 0.0;
                                }
                            }
                        }
                    }
                },
                move |_err| lost_cb.store(true, Ordering::Relaxed),
                None,
            )
            .map_err(|e| e.to_string())?;
        Ok((stream, controller))
    };

    config.buffer_size = BufferSize::Fixed(buffer_frames);
    let (stream, controller) = match build(&config) {
        Ok(ok) => ok,
        Err(_) => {
            config.buffer_size = BufferSize::Default;
            build(&config)?
        }
    };
    stream.play().map_err(|e| e.to_string())?;
    Ok((OutputStream(stream), controller, rate, OutputInfo { device_name, lost }))
}

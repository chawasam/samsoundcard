use std::f64::consts::PI;
use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const PEAK_BUCKETS: usize = 2048;
/// Largest stored sample value (+6 dBFS), see `Sample::from_interleaved`.
const HEADROOM: f32 = 2.0;

/// Decoded audio, immutable after construction, shared as `Arc<Sample>`.
pub struct Sample {
    pub rate: u32,
    /// Interleaved stereo, 16-bit: half the RAM of f32, and 16 bits already cover playback
    /// (96 dB; https://people.xiph.org/~xiphmont/demo/neil-young.html). One of those bits is
    /// headroom above 0 dBFS, which leaves ~90 dB. Read with `frame`.
    pub data: Vec<i16>,
    pub frames: usize,
    /// [min, max] of the mono sum per bucket, for the waveform UI.
    pub peaks: Vec<[f32; 2]>,
    /// Integrated loudness (EBU R128), None when silent or too short.
    pub lufs: Option<f64>,
}

impl Sample {
    pub fn from_interleaved(data: Vec<f32>, rate: u32) -> Sample {
        let frames = data.len() / 2;
        let peaks = compute_peaks(&data, frames);
        let lufs = measure_lufs(&data, rate);
        // Stored at half scale: decoded mp3/resampled peaks can go a little over 0 dBFS, and
        // the key's gain may turn them down again, so they must not be clipped here.
        let data = data.iter().map(|&v| (v.clamp(-HEADROOM, HEADROOM) * (32767.0 / HEADROOM)).round() as i16).collect();
        Sample { rate, data, frames, peaks, lufs }
    }

    /// Frame `i` as (left, right), full scale = 1.0.
    #[inline]
    pub fn frame(&self, i: usize) -> (f32, f32) {
        const SCALE: f32 = HEADROOM / 32767.0;
        (self.data[i * 2] as f32 * SCALE, self.data[i * 2 + 1] as f32 * SCALE)
    }

    pub fn duration(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }
}

fn compute_peaks(data: &[f32], frames: usize) -> Vec<[f32; 2]> {
    let mut peaks = vec![[0.0f32; 2]; PEAK_BUCKETS];
    if frames == 0 {
        return peaks;
    }
    for (i, p) in peaks.iter_mut().enumerate() {
        let a = i * frames / PEAK_BUCKETS;
        let b = ((i + 1) * frames / PEAK_BUCKETS).max(a + 1).min(frames);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for f in a..b {
            let m = (data[f * 2] + data[f * 2 + 1]) * 0.5;
            lo = lo.min(m);
            hi = hi.max(m);
        }
        *p = [lo, hi];
    }
    peaks
}

fn measure_lufs(data: &[f32], rate: u32) -> Option<f64> {
    let mut meter = ebur128::EbuR128::new(2, rate, ebur128::Mode::I).ok()?;
    meter.add_frames_f32(data).ok()?;
    let l = meter.loudness_global().ok()?;
    l.is_finite().then_some(l)
}

/// Decode any supported file to interleaved stereo at `target_rate`.
/// Longest sound a key can hold. Decoded audio lives in RAM (48 kHz stereo 16-bit is ~11.5 MB a
/// minute); an hour-long stream recording would need GBs and could take the app down.
pub const MAX_DECODE_SECS: u64 = 30 * 60;

/// Decode a whole file into RAM at `target_rate`. A malformed file that makes the decoder
/// panic becomes an error for that one key instead of taking the app down.
pub fn decode_file(path: &Path, target_rate: u32) -> Result<Sample, String> {
    std::panic::catch_unwind(|| decode(path, target_rate)).unwrap_or_else(|_| {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Err(format!("{name}: unreadable file"))
    })
}

fn decode(path: &Path, target_rate: u32) -> Result<Sample, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let err = |e: &dyn std::fmt::Display| format!("{name}: {e}");

    let file = File::open(path).map_err(|e| err(&e))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| err(&e))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && symphonia::default::get_codecs().get_codec(t.codec_params.codec).is_some())
        .ok_or_else(|| err(&"no audio track"))?;
    let track_id = track.id;
    let mut src_rate = track.codec_params.sample_rate.unwrap_or(target_rate);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| err(&e))?;

    // Reserve the whole file up front when its length is known: growing by doubling would hold
    // up to twice the data during the decode.
    let known = track.codec_params.n_frames.unwrap_or(0).min(MAX_DECODE_SECS * src_rate as u64);
    let mut stereo: Vec<f32> = Vec::with_capacity(known as usize * 2);
    let mut buf: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(err(&e)),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(err(&e)),
        };
        let spec = *decoded.spec();
        src_rate = spec.rate;
        if !(8_000..=384_000).contains(&src_rate) {
            return Err(err(&format!("unsupported sample rate {src_rate}")));
        }
        let ch = spec.channels.count().max(1);
        let need = decoded.capacity() as u64;
        if buf.as_ref().is_none_or(|b| b.capacity() < need as usize * ch) {
            buf = Some(SampleBuffer::<f32>::new(need, spec));
        }
        let b = buf.as_mut().unwrap();
        b.copy_interleaved_ref(decoded);
        push_stereo(&mut stereo, b.samples(), ch);
        if stereo.len() as u64 / 2 > MAX_DECODE_SECS * src_rate as u64 {
            return Err(err(&format!("longer than {} minutes", MAX_DECODE_SECS / 60)));
        }
    }
    if stereo.is_empty() {
        return Err(err(&"no audio decoded"));
    }
    let data = if src_rate == target_rate { stereo } else { resample(&stereo, src_rate, target_rate) };
    Ok(Sample::from_interleaved(data, target_rate))
}

/// Mono → duplicated, stereo → as is, more channels → odd channels average into L, even into R.
fn push_stereo(out: &mut Vec<f32>, s: &[f32], ch: usize) {
    for frame in s.chunks_exact(ch) {
        match ch {
            1 => out.extend_from_slice(&[frame[0], frame[0]]),
            2 => out.extend_from_slice(frame),
            _ => {
                let (mut l, mut r, mut nl, mut nr) = (0.0, 0.0, 0.0, 0.0);
                for (i, v) in frame.iter().enumerate() {
                    if i % 2 == 0 {
                        l += v;
                        nl += 1.0;
                    } else {
                        r += v;
                        nr += 1.0;
                    }
                }
                out.extend_from_slice(&[l / nl, r / nr]);
            }
        }
    }
}

/// Offline windowed-sinc resampler (Blackman window, 16 zero crossings per side).
/// The kernel is read from a table with linear interpolation between entries instead of
/// computing sin/cos for every tap (J. O. Smith, "Digital Audio Resampling",
/// https://ccrma.stanford.edu/~jos/resample/Implementation.html).
pub fn resample(input: &[f32], src: u32, dst: u32) -> Vec<f32> {
    if src == dst || src == 0 {
        return input.to_vec();
    }
    const HALF: i64 = 16;
    // Table entries per input sample; 4096 keeps the interpolation error far below 16-bit.
    const STEPS: usize = 4096;
    let ratio = dst as f64 / src as f64;
    let in_frames = (input.len() / 2) as i64;
    let out_frames = (in_frames as f64 * ratio).round() as usize;
    let cutoff = ratio.min(1.0);
    let table: Vec<f64> = (0..=HALF as usize * STEPS + 1)
        .map(|n| {
            let x = n as f64 / STEPS as f64;
            let u = x / HALF as f64;
            if u >= 1.0 {
                return 0.0;
            }
            let window = 0.42 + 0.5 * (PI * u).cos() + 0.08 * (2.0 * PI * u).cos();
            cutoff * sinc(cutoff * x) * window
        })
        .collect();
    let kernel = |x: f64| {
        let pos = x.abs() * STEPS as f64;
        let n = pos as usize;
        let f = pos - n as f64;
        table[n] + (table[n + 1] - table[n]) * f
    };
    let mut out = Vec::with_capacity(out_frames * 2);
    for o in 0..out_frames {
        let t = o as f64 / ratio;
        let center = t.floor() as i64;
        let (mut l, mut r, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
        for k in (center - HALF + 1)..=(center + HALF) {
            if k < 0 || k >= in_frames {
                continue;
            }
            let x = t - k as f64;
            if x.abs() >= HALF as f64 {
                continue;
            }
            let w = kernel(x);
            l += w * input[(k * 2) as usize] as f64;
            r += w * input[(k * 2 + 1) as usize] as f64;
            wsum += w;
        }
        if wsum.abs() > 1e-9 {
            l /= wsum;
            r /= wsum;
        }
        out.push(l as f32);
        out.push(r as f32);
    }
    out
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

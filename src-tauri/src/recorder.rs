// recorder.rs — WAV output tap writer and microphone input recorder.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use rtrb::{Consumer, Producer, RingBuffer};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devices) => devices.filter_map(|d| d.name().ok()).collect(),
        Err(_) => Vec::new(),
    }
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y as i32 + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86400) as i64);
    let rem = secs % 86400;
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// A WAV file stores its length in 32 bits, so it cannot pass 4 GiB (about 3 hours of
/// 48 kHz stereo float). A long live recording continues in a new file before that.
const PART_BYTES: u64 = 3_500_000_000;

pub struct OutputRecorder {
    writer: Option<hound::WavWriter<BufWriter<File>>>,
    path: String,
    rate: u32,
    stem: PathBuf,
    part: u32,
    bytes: u64,
    part_bytes: u64,
    error: Option<String>,
    reported: bool,
}

fn wav_writer(path: &Path, rate: u32) -> Result<hound::WavWriter<BufWriter<File>>, String> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    hound::WavWriter::create(path, spec).map_err(|e| e.to_string())
}

impl OutputRecorder {
    pub fn create(dir: &Path, rate: u32) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let stem = dir.join(format!("output-{}", timestamp()));
        let path = stem.with_extension("wav");
        let writer = wav_writer(&path, rate)?;
        Ok(Self {
            writer: Some(writer),
            path: path.to_string_lossy().to_string(),
            rate,
            stem,
            part: 1,
            bytes: 0,
            part_bytes: PART_BYTES,
            error: None,
            reported: false,
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn dir(&self) -> std::path::PathBuf {
        std::path::Path::new(&self.path).parent().map(|p| p.to_path_buf()).unwrap_or_default()
    }

    /// Append samples. The first failure (disk full, drive gone) stops the recording and is
    /// reported once through `take_error`; the file keeps what was flushed before it.
    pub fn write(&mut self, samples: &[f32]) {
        if self.error.is_some() {
            return;
        }
        if let Err(e) = self.try_write(samples) {
            self.error = Some(e);
            self.writer = None;
        }
    }

    fn try_write(&mut self, samples: &[f32]) -> Result<(), String> {
        let Some(w) = self.writer.as_mut() else { return Ok(()) };
        for s in samples {
            w.write_sample(*s).map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
        self.bytes += samples.len() as u64 * 4;
        if self.bytes >= self.part_bytes {
            if let Some(w) = self.writer.take() {
                w.finalize().map_err(|e| e.to_string())?;
            }
            self.part += 1;
            let mut name = self.stem.as_os_str().to_os_string();
            name.push(format!("-{}.wav", self.part));
            let path = PathBuf::from(name);
            self.writer = Some(wav_writer(&path, self.rate)?);
            self.path = path.to_string_lossy().to_string();
            self.bytes = 0;
        }
        Ok(())
    }

    /// The write error, once.
    pub fn take_error(&mut self) -> Option<String> {
        if self.reported {
            return None;
        }
        self.reported = self.error.is_some();
        self.error.clone()
    }

    pub fn finish(mut self) -> Result<String, String> {
        if let Some(w) = self.writer.take() {
            w.finalize().map_err(|e| e.to_string())?;
        }
        Ok(self.path)
    }
}

pub struct InputRecorder {
    stop: Option<SyncSender<()>>,
    join: Option<std::thread::JoinHandle<()>>,
    writer_stop: Option<Arc<AtomicBool>>,
    writer_join: Option<std::thread::JoinHandle<Result<(), String>>>,
    dropped: Arc<AtomicU64>,
    rate: u32,
    channels: u16,
    part: PathBuf,
    path: PathBuf,
}

const SCRATCH_SAMPLES: usize = 8192;

fn ring_push_mono(producer: &mut Producer<f32>, dropped: &AtomicU64, data: &[f32], src: usize) {
    if src == 0 {
        return;
    }
    for frame in data.chunks(src) {
        if producer.slots() > 0 {
            let sum: f32 = frame.iter().sum();
            let _ = producer.push(sum / src as f32);
        } else {
            dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn ring_push_stereo(producer: &mut Producer<f32>, dropped: &AtomicU64, data: &[f32], src: usize) {
    if src == 0 {
        return;
    }
    for frame in data.chunks(src) {
        if producer.slots() >= 2 {
            let l = frame[0];
            let r = if src > 1 { frame[1] } else { l };
            let _ = producer.push(l);
            let _ = producer.push(r);
        } else {
            dropped.fetch_add(2, Ordering::Relaxed);
        }
    }
}

impl InputRecorder {
    pub fn start(device: Option<&str>, stereo: bool, dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("input-{}.wav", timestamp()));
        let (rtx, rrx) = std::sync::mpsc::channel::<Result<(u32, u16, Consumer<f32>), String>>();
        let (stx, srx) = sync_channel::<()>(1);
        let wanted = if stereo { 2 } else { 1 };
        let dropped = Arc::new(AtomicU64::new(0));
        let thread_dropped = dropped.clone();
        let dev_name = device.map(|s| s.to_string());
        let join = std::thread::spawn(move || {
            let host = cpal::default_host();
            let dev = match &dev_name {
                Some(name) => host
                    .input_devices()
                    .ok()
                    .and_then(|mut it| it.find(|d| d.name().map(|n| &n == name).unwrap_or(false))),
                None => host.default_input_device(),
            };
            let dev = match dev {
                Some(d) => d,
                None => {
                    let _ = rtx.send(Err("no input device".into()));
                    return;
                }
            };
            let config = match dev.default_input_config() {
                Ok(c) => c,
                Err(e) => {
                    let _ = rtx.send(Err(e.to_string()));
                    return;
                }
            };
            let rate = config.sample_rate().0;
            let src = config.channels() as usize;
            let channels: u16 = if wanted == 1 || src == 1 { 1 } else { 2 };
            let capacity = rate as usize * channels as usize * 2;
            let (mut producer, consumer) = RingBuffer::<f32>::new(capacity);
            let stream_config: cpal::StreamConfig = config.clone().into();
            let err_fn = |e| eprintln!("input stream error: {e}");
            let stream = match config.sample_format() {
                SampleFormat::F32 => {
                    let d = thread_dropped.clone();
                    dev.build_input_stream(
                        &stream_config,
                        move |data: &[f32], _| {
                            if channels == 1 {
                                ring_push_mono(&mut producer, &d, data, src)
                            } else {
                                ring_push_stereo(&mut producer, &d, data, src)
                            }
                        },
                        err_fn,
                        None,
                    )
                }
                SampleFormat::I16 => {
                    let d = thread_dropped.clone();
                    let step = (SCRATCH_SAMPLES / src.max(1)).max(1) * src.max(1);
                    let mut scratch = [0f32; SCRATCH_SAMPLES];
                    dev.build_input_stream(
                        &stream_config,
                        move |data: &[i16], _| {
                            for chunk in data.chunks(step) {
                                let buf = &mut scratch[..chunk.len()];
                                for (dst, s) in buf.iter_mut().zip(chunk.iter()) {
                                    *dst = *s as f32 / 32768.0;
                                }
                                if channels == 1 {
                                    ring_push_mono(&mut producer, &d, buf, src)
                                } else {
                                    ring_push_stereo(&mut producer, &d, buf, src)
                                }
                            }
                        },
                        err_fn,
                        None,
                    )
                }
                SampleFormat::U16 => {
                    let d = thread_dropped.clone();
                    let step = (SCRATCH_SAMPLES / src.max(1)).max(1) * src.max(1);
                    let mut scratch = [0f32; SCRATCH_SAMPLES];
                    dev.build_input_stream(
                        &stream_config,
                        move |data: &[u16], _| {
                            for chunk in data.chunks(step) {
                                let buf = &mut scratch[..chunk.len()];
                                for (dst, s) in buf.iter_mut().zip(chunk.iter()) {
                                    *dst = (*s as f32 - 32768.0) / 32768.0;
                                }
                                if channels == 1 {
                                    ring_push_mono(&mut producer, &d, buf, src)
                                } else {
                                    ring_push_stereo(&mut producer, &d, buf, src)
                                }
                            }
                        },
                        err_fn,
                        None,
                    )
                }
                other => {
                    let _ = rtx.send(Err(format!("unsupported sample format {other:?}")));
                    return;
                }
            };
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    let _ = rtx.send(Err(e.to_string()));
                    return;
                }
            };
            if let Err(e) = stream.play() {
                let _ = rtx.send(Err(e.to_string()));
                return;
            }
            let _ = rtx.send(Ok((rate, channels, consumer)));
            let _ = srx.recv();
            drop(stream);
        });
        let (rate, channels, mut consumer) = rrx.recv().map_err(|_| "input thread died".to_string())??;
        let part = path.with_extension("part.wav");
        let writer_stop = Arc::new(AtomicBool::new(false));
        let flag = writer_stop.clone();
        let writer_path = part.clone();
        let writer_join = std::thread::spawn(move || -> Result<(), String> {
            let spec = hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut writer =
                hound::WavWriter::create(&writer_path, spec).map_err(|e| e.to_string())?;
            loop {
                let mut wrote = false;
                while let Ok(sample) = consumer.pop() {
                    writer.write_sample(sample).map_err(|e| e.to_string())?;
                    wrote = true;
                }
                if wrote {
                    writer.flush().map_err(|e| e.to_string())?;
                }
                if flag.load(Ordering::Relaxed) && consumer.slots() == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            writer.finalize().map_err(|e| e.to_string())?;
            Ok(())
        });
        Ok(Self {
            stop: Some(stx),
            join: Some(join),
            writer_stop: Some(writer_stop),
            writer_join: Some(writer_join),
            dropped,
            rate,
            channels,
            part,
            path,
        })
    }

    pub fn stop(&mut self, save: bool) -> Result<Option<String>, String> {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
        if let Some(flag) = self.writer_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        let writer = match self.writer_join.take() {
            Some(h) => h.join().map_err(|_| "writer thread panicked".to_string())?,
            None => Ok(()),
        };
        self.dropped.store(0, Ordering::Relaxed);
        if !save {
            let _ = std::fs::remove_file(&self.part);
            return Ok(None);
        }
        writer?;
        write_trimmed(&self.part, &self.path, self.channels, self.rate)?;
        let _ = std::fs::remove_file(&self.part);
        Ok(Some(self.path.to_string_lossy().to_string()))
    }
}

fn trim_offset(part: &Path, channels: u16, rate: u32) -> Result<usize, String> {
    let ch = channels.max(1) as usize;
    let threshold = 10f32.powf(-50.0 / 20.0);
    let mut reader = hound::WavReader::open(part).map_err(|e| e.to_string())?;
    let mut first_frame = None;
    for (index, sample) in reader.samples::<f32>().enumerate() {
        let s = sample.map_err(|e| e.to_string())?;
        if s.abs() > threshold {
            first_frame = Some(index / ch);
            break;
        }
    }
    Ok(match first_frame {
        Some(frame) => frame.saturating_sub((0.05 * rate as f64) as usize) * ch,
        None => 0,
    })
}

fn write_trimmed(part: &Path, path: &Path, channels: u16, rate: u32) -> Result<(), String> {
    let start = trim_offset(part, channels, rate)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut reader = hound::WavReader::open(part).map_err(|e| e.to_string())?;
    let mut writer = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    let mut skip = start;
    for sample in reader.samples::<f32>() {
        let s = sample.map_err(|e| e.to_string())?;
        if skip > 0 {
            skip -= 1;
            continue;
        }
        writer.write_sample(s).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_recording_continues_in_a_new_valid_file() {
        let dir = std::env::temp_dir().join(format!("ssc-rec-{}", std::process::id()));
        let mut rec = OutputRecorder::create(&dir, 48_000).unwrap();
        rec.part_bytes = 4000; // 500 stereo frames per file
        for _ in 0..3 {
            rec.write(&[0.25f32; 800]);
        }
        let last = rec.finish().unwrap();
        assert!(last.ends_with("-2.wav"), "{last}");
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        assert_eq!(files.len(), 2);
        let total: u32 = files.iter().map(|f| hound::WavReader::open(f).unwrap().duration()).sum();
        assert_eq!(total, 1200);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

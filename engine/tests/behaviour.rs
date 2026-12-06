use std::sync::Arc;

use engine::*;

const RATE: u32 = 48_000;
const BLOCK: usize = 480; // 10 ms

fn tone(secs: f64, level: f32) -> Arc<Sample> {
    let frames = (secs * RATE as f64) as usize;
    Arc::new(Sample::from_interleaved(vec![level; frames * 2], RATE))
}

fn sine(freq: f32, secs: f64, amp: f32) -> Arc<Sample> {
    let frames = (secs * RATE as f64) as usize;
    let mut data = Vec::with_capacity(frames * 2);
    for n in 0..frames {
        let x = (2.0 * std::f32::consts::PI * freq * n as f32 / RATE as f32).sin() * amp;
        data.push(x);
        data.push(x);
    }
    Arc::new(Sample::from_interleaved(data, RATE))
}

struct Rig {
    e: Engine,
    c: Controller,
    events: Vec<Event>,
    last: Vec<f32>,
}

impl Rig {
    fn new() -> Rig {
        let (e, c) = engine::new(RATE);
        Rig { e, c, events: Vec::new(), last: Vec::new() }
    }
    fn slot(&mut self, key: KeyId, s: Arc<Sample>, p: KeyParams) {
        assert!(self.c.send(Cmd::SetSlot { key, sample: Some(s), params: p }));
    }
    fn cmd(&mut self, cmd: Cmd) {
        assert!(self.c.send(cmd));
    }
    /// Render `ms` milliseconds; keeps the last block for level checks.
    fn run(&mut self, ms: usize) {
        for _ in 0..(ms / 10).max(1) {
            let mut buf = vec![0.0f32; BLOCK * 2];
            self.e.render(&mut buf);
            self.last = buf;
            let ev = &mut self.events;
            self.c.poll(|e| ev.push(e));
        }
    }
    fn level(&self) -> f32 {
        self.last.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }
    fn right(&self) -> f32 {
        self.last.chunks(2).fold(0.0f32, |m, f| m.max(f[1].abs()))
    }
    fn count(&self, f: impl Fn(&Event) -> bool) -> usize {
        self.events.iter().filter(|e| f(e)).count()
    }
    fn started(&self) -> usize {
        self.count(|e| matches!(e, Event::Started { .. }))
    }
    fn ended(&self) -> usize {
        self.count(|e| matches!(e, Event::Ended { .. }))
    }
    fn press(&mut self, key: KeyId) {
        self.cmd(Cmd::Press { key, shift: false });
    }
}

fn mode(m: Keymode) -> KeyParams {
    KeyParams { keymode: m, ..KeyParams::default() }
}

#[test]
fn sustain_layers() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.2), KeyParams::default());
    r.press(1);
    r.run(10);
    r.press(1);
    r.run(10);
    assert_eq!(r.started(), 2);
    assert!((r.level() - 0.4).abs() < 0.01);
}

#[test]
fn restart_retriggers() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.2), mode(Keymode::Restart));
    r.press(1);
    r.run(10);
    r.press(1);
    r.run(20);
    assert_eq!(r.started(), 2);
    assert_eq!(r.ended(), 1);
}

#[test]
fn kill_toggles() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), mode(Keymode::Kill));
    r.press(1);
    r.run(10);
    r.press(1);
    r.run(20);
    assert_eq!(r.started(), 1);
    assert_eq!(r.ended(), 1);
    assert_eq!(r.level(), 0.0);
}

#[test]
fn fade_toggles_fade_out() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.5), KeyParams { fade_out: 0.2, ..mode(Keymode::Fade) });
    r.press(1);
    r.run(10);
    r.press(1);
    r.run(100);
    assert!(r.level() > 0.0 && r.level() < 0.5, "mid-fade level {}", r.level());
    r.run(150);
    assert_eq!(r.ended(), 1);
}

#[test]
fn mute_toggles() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.5), mode(Keymode::Mute));
    r.press(1);
    r.run(10);
    r.press(1);
    r.run(20);
    assert_eq!(r.level(), 0.0);
    r.press(1);
    r.run(20);
    assert!((r.level() - 0.5).abs() < 0.01);
    assert_eq!(r.started(), 1);
}

#[test]
fn pause_toggles() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.5), mode(Keymode::Pause));
    r.press(1);
    r.run(10);
    r.press(1);
    r.run(10);
    assert_eq!(r.level(), 0.0);
    assert_eq!(r.count(|e| matches!(e, Event::Paused { paused: true, .. })), 1);
    r.press(1);
    r.run(10);
    assert!(r.level() > 0.4);
    assert_eq!(r.started(), 1);
}

#[test]
fn kill_hold_stops_on_release() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.5), mode(Keymode::KillHold));
    r.press(1);
    r.run(30);
    r.cmd(Cmd::Release { key: 1 });
    r.run(20);
    assert_eq!(r.ended(), 1);
}

#[test]
fn mute_hold_resumes_on_next_press() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.5), mode(Keymode::MuteHold));
    r.press(1);
    r.run(10);
    r.cmd(Cmd::Release { key: 1 });
    r.run(20);
    assert_eq!(r.level(), 0.0);
    r.press(1);
    r.run(20);
    assert!(r.level() > 0.4);
    assert_eq!(r.started(), 1);
}

#[test]
fn pause_hold_resumes_on_next_press() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.5), mode(Keymode::PauseHold));
    r.press(1);
    r.run(10);
    r.cmd(Cmd::Release { key: 1 });
    r.run(10);
    assert_eq!(r.level(), 0.0);
    r.press(1);
    r.run(10);
    assert!(r.level() > 0.4);
    assert_eq!(r.started(), 1);
}

#[test]
fn shift_kill_on_idle_does_nothing() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams::default());
    r.cmd(Cmd::Press { key: 1, shift: true });
    r.run(10);
    assert_eq!(r.started(), 0);
}

#[test]
fn shift_uses_shift_keymode() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams::default());
    r.press(1);
    r.run(10);
    r.cmd(Cmd::Press { key: 1, shift: true });
    r.run(20);
    assert_eq!(r.ended(), 1);
}

#[test]
fn choke_group_kills_same_group() {
    let mut r = Rig::new();
    let p = KeyParams { choke_group: Some(7), ..KeyParams::default() };
    r.slot(1, tone(1.0, 0.3), p);
    r.slot(2, tone(1.0, 0.3), p);
    r.press(1);
    r.run(10);
    r.press(2);
    r.run(20);
    assert_eq!(r.ended(), 1);
    assert!((r.level() - 0.3).abs() < 0.01);
}

#[test]
fn autokill_kills_normal_not_high() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.1), KeyParams::default());
    r.slot(2, tone(1.0, 0.1), KeyParams { priority: Priority::High, ..KeyParams::default() });
    r.slot(3, tone(1.0, 0.1), KeyParams { priority: Priority::Autokill, ..KeyParams::default() });
    r.press(1);
    r.press(2);
    r.run(10);
    r.press(3);
    r.run(20);
    assert_eq!(r.ended(), 1);
    assert!((r.level() - 0.2).abs() < 0.01);
}

#[test]
fn autofade_fades_normal() {
    let mut r = Rig::new();
    r.slot(1, tone(2.0, 0.1), KeyParams::default());
    r.slot(3, tone(2.0, 0.1), KeyParams { priority: Priority::Autofade, ..KeyParams::default() });
    r.press(1);
    r.run(10);
    r.press(3);
    r.run(100);
    assert_eq!(r.ended(), 1);
}

#[test]
fn duck_reduces_others_and_restores() {
    let mut r = Rig::new();
    r.slot(1, tone(3.0, 0.4), KeyParams::default());
    r.slot(2, tone(0.5, 0.0), KeyParams { priority: Priority::Duck, duck_percent: 50.0, ..KeyParams::default() });
    r.press(1);
    r.run(10);
    r.press(2);
    r.run(300);
    assert!((r.level() - 0.2).abs() < 0.01, "ducked {}", r.level());
    r.run(600);
    assert!((r.level() - 0.4).abs() < 0.01, "restored {}", r.level());
}

#[test]
fn limit_one_play_and_reset() {
    let mut r = Rig::new();
    r.slot(1, tone(0.05, 0.5), KeyParams { limit_one_play: true, ..KeyParams::default() });
    r.press(1);
    r.run(100);
    r.press(1);
    r.run(10);
    assert_eq!(r.started(), 1);
    r.cmd(Cmd::ResetLimitOnePlay);
    r.press(1);
    r.run(10);
    assert_eq!(r.started(), 2);
}

#[test]
fn stop_all_spares_highest() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.1), KeyParams { priority: Priority::High, ..KeyParams::default() });
    r.slot(2, tone(1.0, 0.1), KeyParams { priority: Priority::Highest, ..KeyParams::default() });
    r.press(1);
    r.press(2);
    r.run(10);
    r.cmd(Cmd::StopAll { fade: false });
    r.run(20);
    assert_eq!(r.ended(), 1);
}

#[test]
fn stop_normal_spares_high() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.1), KeyParams::default());
    r.slot(2, tone(1.0, 0.1), KeyParams { priority: Priority::High, ..KeyParams::default() });
    r.press(1);
    r.press(2);
    r.run(10);
    r.cmd(Cmd::StopNormal { fade: false });
    r.run(20);
    assert_eq!(r.ended(), 1);
}

#[test]
fn panic_kills_everything() {
    let mut r = Rig::new();
    r.slot(2, tone(1.0, 0.1), KeyParams { priority: Priority::Highest, ..KeyParams::default() });
    r.press(2);
    r.run(10);
    r.cmd(Cmd::Panic);
    r.run(10);
    assert_eq!(r.ended(), 1);
    assert_eq!(r.level(), 0.0);
}

#[test]
fn loop_wraps_at_end() {
    let mut r = Rig::new();
    r.slot(1, tone(0.05, 0.5), KeyParams { looped: true, ..KeyParams::default() });
    r.press(1);
    r.run(500);
    assert_eq!(r.ended(), 0);
    assert!(r.level() > 0.4);
}

#[test]
fn start_end_offsets() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams { start: 0.2, end: Some(0.3), ..KeyParams::default() });
    r.press(1);
    r.run(90);
    assert_eq!(r.ended(), 0);
    r.run(30);
    assert_eq!(r.ended(), 1);
}

#[test]
fn fade_in_ramps() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams { fade_in: 0.1, ..KeyParams::default() });
    r.press(1);
    r.run(10);
    assert!(r.level() < 0.1);
    r.run(200);
    assert!((r.level() - 0.5).abs() < 0.01);
}

#[test]
fn fade_out_to_end() {
    let mut r = Rig::new();
    r.slot(1, tone(0.5, 0.5), KeyParams { fade_out: 0.2, fade_out_to_end: true, ..KeyParams::default() });
    r.press(1);
    r.run(200);
    assert!((r.level() - 0.5).abs() < 0.01);
    r.run(250);
    assert!(r.level() < 0.2);
}

#[test]
fn speed_12_semitones_halves_duration() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams { speed: 12.0, ..KeyParams::default() });
    r.press(1);
    r.run(480);
    assert_eq!(r.ended(), 0);
    r.run(40);
    assert_eq!(r.ended(), 1);
}

#[test]
fn pan_hard_left_silences_right() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams { pan: -1.0, ..KeyParams::default() });
    r.press(1);
    r.run(10);
    assert_eq!(r.right(), 0.0);
    assert!(r.level() > 0.4);
}

#[test]
fn master_gain_applies() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams::default());
    r.cmd(Cmd::SetMaster { gain: 0.5 });
    r.press(1);
    r.run(10);
    assert!((r.level() - 0.25).abs() < 0.01);
}

#[test]
fn limiter_off_hard_clips_at_one() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.8), KeyParams { gain: 3.0, ..KeyParams::default() });
    r.press(1);
    r.run(10);
    assert_eq!(r.level(), 1.0);
}

#[test]
fn limiter_on_reduces_peak() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.9), KeyParams::default());
    r.cmd(Cmd::SetLimiter(LimiterParams { on: true, threshold_db: -12.0, ..LimiterParams::default() }));
    r.press(1);
    r.run(100);
    assert!(r.level() < 0.35, "limited {}", r.level());
}

#[test]
fn voice_pool_steals_oldest_when_full() {
    let mut r = Rig::new();
    r.slot(1, tone(5.0, 0.001), KeyParams::default());
    for _ in 0..(MAX_VOICES + 1) {
        r.press(1);
    }
    r.run(10);
    assert_eq!(r.started(), MAX_VOICES + 1);
    assert_eq!(r.ended(), 1);
}

#[test]
fn garbage_returned_not_dropped_in_render() {
    let mut r = Rig::new();
    let s = tone(0.05, 0.5);
    r.slot(1, s.clone(), KeyParams::default());
    r.press(1);
    r.run(10);
    r.cmd(Cmd::SetSlot { key: 1, sample: None, params: KeyParams::default() });
    r.run(100);
    assert_eq!(r.ended(), 1);
    // Slot + voice references are now parked in the garbage queue, not freed.
    assert_eq!(Arc::strong_count(&s), 3);
    r.c.collect_garbage();
    assert_eq!(Arc::strong_count(&s), 1);
}

#[test]
fn tap_records_output() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams::default());
    r.cmd(Cmd::SetTap(true));
    r.press(1);
    r.run(10);
    let mut n = 0;
    r.c.read_tap(|s| n += s.len());
    assert_eq!(n, BLOCK * 2);
}

#[test]
fn zero_randomization_is_deterministic() {
    let mut r = Rig::new();
    r.slot(1, tone(0.2, 0.5), KeyParams { keymode: Keymode::Restart, ..KeyParams::default() });
    r.press(1);
    r.run(20);
    let first = r.level();
    r.press(1);
    r.run(20);
    let second = r.level();
    assert!((first - second).abs() < 1e-6, "{first} vs {second}");
}

#[test]
fn random_gain_varies_each_press() {
    let mut r = Rig::new();
    r.slot(
        1,
        tone(0.2, 0.1),
        KeyParams { keymode: Keymode::Restart, rand_gain_db: 12.0, ..KeyParams::default() },
    );
    let mut levels = Vec::new();
    for _ in 0..8 {
        r.press(1);
        r.run(20);
        levels.push(r.level());
    }
    let first = levels[0];
    assert!(levels.iter().any(|l| (*l - first).abs() > 1e-4), "levels {levels:?}");
}

#[test]
fn decode_wav_roundtrip() {
    // 16-bit mono 44.1 kHz WAV, 4410 frames of a constant value.
    let frames: u32 = 4410;
    let mut bytes = Vec::new();
    let data_len = frames * 2;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&44_100u32.to_le_bytes());
    bytes.extend_from_slice(&(44_100u32 * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for _ in 0..frames {
        bytes.extend_from_slice(&8192i16.to_le_bytes());
    }
    let path = std::env::temp_dir().join("ssc_engine_test.wav");
    std::fs::write(&path, &bytes).unwrap();
    let s = decode_file(&path, RATE).unwrap();
    assert_eq!(s.data.len(), s.frames * 2);
    let expect = (frames as f64 * RATE as f64 / 44_100.0).round() as usize;
    assert!((s.frames as i64 - expect as i64).abs() <= 1);
    let mid = s.frames / 2;
    let (l, r) = s.frame(mid);
    assert!((l - 0.25).abs() < 0.01);
    assert_eq!(l, r);
    assert_eq!(s.peaks.len(), PEAK_BUCKETS);
    // The cache keeps samples for the session: no spare capacity, on either decode path.
    assert_eq!(s.data.capacity(), s.data.len());
    let same = decode_file(&path, 44_100).unwrap();
    assert_eq!(same.frames, frames as usize);
    assert_eq!(same.data.capacity(), same.data.len());
}

#[test]
fn stored_samples_keep_peaks_above_full_scale() {
    // Decoded mp3s and resampled masters go a little over 1.0; the key's gain may turn them
    // down, so storing them must not clip.
    let s = Sample::from_interleaved(vec![1.5, -1.5, 0.001, -0.001], RATE);
    let (l, r) = s.frame(0);
    assert!((l - 1.5).abs() < 1e-3 && (r + 1.5).abs() < 1e-3);
    let (l, r) = s.frame(1);
    assert!((l - 0.001).abs() < 1e-4 && (r + 0.001).abs() < 1e-4);
}

#[test]
fn zero_filters_are_bit_identical() {
    let mut plain = Rig::new();
    plain.slot(1, tone(1.0, 0.5), KeyParams::default());
    plain.press(1);
    plain.run(50);
    let base = plain.last.clone();

    let mut zeroed = Rig::new();
    zeroed.slot(1, tone(1.0, 0.5), KeyParams { lowpass_hz: 0.0, highpass_hz: 0.0, ..KeyParams::default() });
    zeroed.press(1);
    zeroed.run(50);
    assert_eq!(base, zeroed.last);
}

#[test]
fn lowpass_muffles_high_tone() {
    let mut r = Rig::new();
    r.slot(1, sine(8_000.0, 1.0, 0.5), KeyParams { lowpass_hz: 500.0, ..KeyParams::default() });
    r.press(1);
    r.run(100);
    assert!(r.level() < 0.2, "level {}", r.level());
}

#[test]
fn highpass_removes_dc() {
    let mut r = Rig::new();
    r.slot(1, tone(1.0, 0.5), KeyParams { highpass_hz: 200.0, ..KeyParams::default() });
    r.press(1);
    r.run(300);
    assert!(r.level() < 0.05, "level {}", r.level());
}

#[test]
fn loop_with_start_at_end_does_not_read_past_sample() {
    // Trim start dragged to the very end with Loop on used to index past the data and abort.
    let mut r = Rig::new();
    r.slot(1, tone(0.5, 0.3), KeyParams { start: 0.5, looped: true, ..KeyParams::default() });
    r.press(1);
    r.run(100);
    r.slot(2, tone(0.5, 0.3), KeyParams { start: 9.0, looped: true, ..KeyParams::default() });
    r.press(2);
    r.run(100);
    assert_eq!(r.started(), 2);
}
fn click() -> Arc<Sample> {
    tone(0.01, 0.5)
}

#[test]
fn zero_sends_are_bit_identical() {
    let mut plain = Rig::new();
    plain.slot(1, tone(1.0, 0.5), KeyParams::default());
    plain.press(1);
    plain.run(50);
    let base = plain.last.clone();

    let mut fx = Rig::new();
    fx.cmd(Cmd::SetFx(FxParams { reverb_size: 1.0, echo_secs: 0.02, echo_feedback: 0.9, ..FxParams::default() }));
    fx.slot(1, tone(1.0, 0.5), KeyParams { reverb: 0.0, echo: 0.0, ..KeyParams::default() });
    fx.press(1);
    fx.run(50);
    assert_eq!(base, fx.last);
}

#[test]
fn reverb_rings_after_the_sound_ends() {
    let mut r = Rig::new();
    r.slot(1, click(), KeyParams { reverb: 1.0, ..KeyParams::default() });
    r.press(1);
    r.run(200);
    assert_eq!(r.ended(), 1);
    assert!(r.level() > 0.001, "tail {}", r.level());
}

#[test]
fn echo_repeats_at_the_set_delay() {
    let mut r = Rig::new();
    r.cmd(Cmd::SetFx(FxParams { echo_secs: 0.1, echo_feedback: 0.0, ..FxParams::default() }));
    r.slot(1, click(), KeyParams { echo: 1.0, ..KeyParams::default() });
    r.press(1);
    r.run(50);
    assert!(r.level() < 1e-6, "gap {}", r.level());
    r.run(60); // 100..110 ms: the repeat
    assert!(r.level() > 0.3, "repeat {}", r.level());
    r.run(100); // no feedback: one repeat only
    assert!(r.level() < 1e-6, "after {}", r.level());
}

#[test]
fn max_feedback_echo_dies_out() {
    let mut r = Rig::new();
    r.cmd(Cmd::SetFx(FxParams { echo_secs: 0.05, echo_feedback: 5.0, ..FxParams::default() }));
    r.slot(1, click(), KeyParams { echo: 1.0, reverb: 1.0, ..KeyParams::default() });
    r.press(1);
    let mut peak = 0.0f32;
    for _ in 0..1000 {
        r.run(10);
        peak = peak.max(r.level());
    }
    assert!(peak <= 1.0, "peak {}", peak);
    assert!(r.level() < 1e-4, "still {}", r.level());
}

#[test]
fn panic_silences_tails_at_once() {
    let mut r = Rig::new();
    r.cmd(Cmd::SetFx(FxParams { echo_secs: 0.05, echo_feedback: 0.8, ..FxParams::default() }));
    r.slot(1, click(), KeyParams { reverb: 1.0, echo: 1.0, ..KeyParams::default() });
    r.press(1);
    r.run(100);
    assert!(r.level() > 0.001);
    r.cmd(Cmd::Panic);
    r.run(10);
    assert_eq!(r.level(), 0.0);
}

#[test]
fn hard_stop_all_ramps_tails_out() {
    let mut r = Rig::new();
    r.cmd(Cmd::SetFx(FxParams { echo_secs: 0.05, echo_feedback: 0.8, ..FxParams::default() }));
    r.slot(1, click(), KeyParams { reverb: 1.0, echo: 1.0, ..KeyParams::default() });
    r.press(1);
    r.run(100);
    r.cmd(Cmd::StopAll { fade: false });
    r.run(10);
    let mid = r.level();
    assert!(mid > 0.0, "ramp, not a cut");
    r.run(30);
    assert_eq!(r.level(), 0.0);
}

#[test]
fn fx_goes_idle_to_true_zero() {
    let mut r = Rig::new();
    r.cmd(Cmd::SetFx(FxParams { reverb_size: 1.0, echo_secs: 2.0, echo_feedback: 0.5, ..FxParams::default() }));
    r.slot(1, click(), KeyParams { reverb: 1.0, echo: 1.0, ..KeyParams::default() });
    r.press(1);
    r.run(60_000);
    assert!(r.last.iter().all(|&s| s == 0.0));
}

#[test]
fn many_voices_with_fx_stay_bounded() {
    let mut r = Rig::new();
    for k in 0..64u16 {
        r.slot(k, sine(200.0 + k as f32 * 37.0, 0.5, 0.2), KeyParams { reverb: 1.0, echo: 1.0, ..KeyParams::default() });
        r.press(k);
    }
    for _ in 0..100 {
        r.run(10);
        assert!(r.last.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}

#[test]
fn stop_all_keeps_the_tail_of_a_surviving_highest_voice() {
    // 50 ms of sound, then silence: the voice lives on, so its reverb tail is all we hear.
    let frames = 5 * RATE as usize;
    let mut data = vec![0.0f32; frames * 2];
    data[..(RATE as usize / 20) * 2].fill(0.5);
    let mut r = Rig::new();
    r.slot(2, Arc::new(Sample::from_interleaved(data, RATE)), KeyParams { priority: Priority::Highest, reverb: 1.0, ..KeyParams::default() });
    r.press(2);
    r.run(100);
    r.cmd(Cmd::StopAll { fade: false });
    r.run(40);
    assert!(r.level() > 0.001, "tail cut: {}", r.level());
}

//! SamSoundCard audio engine. `Engine::render` runs in the audio callback and is
//! real-time safe: no allocation, locks, IO or logging. Everything crosses threads
//! through `rtrb` ring buffers; samples dropped by the engine go back through the
//! garbage queue so their memory is freed on the app side.

pub mod dsp;
pub mod output;
mod sample;

use std::sync::Arc;

use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};

pub use dsp::{FadeCurve, FxParams, LimiterParams};
pub use sample::{decode_file, resample, Sample, PEAK_BUCKETS};

use dsp::{pan_gains, Biquad, BiquadState, Echo, Limiter, Reverb};

pub const SLOTS: usize = 512;
pub const MAX_VOICES: usize = 256;
pub type KeyId = u16;

const KILL_FADE_SECS: f32 = 0.003;
const MIN_FADE_SECS: f32 = 0.05;
const MUTE_RAMP_SECS: f32 = 0.005;
const PENDING_GARBAGE: usize = 64;
const FILTER_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Hard stop-all ramps the FX tails out over this long, then clears them.
const FX_KILL_SECS: f32 = 0.02;
/// The FX buses stop processing after this long with no input and silent output
/// (longer than the longest echo, so nothing audible is left in the buffers).
const FX_IDLE_SECS: f32 = dsp::ECHO_MAX_SECS + 0.5;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Keymode {
    #[default]
    Sustain,
    Restart,
    Kill,
    KillHold,
    Fade,
    FadeHold,
    Mute,
    MuteHold,
    Pause,
    PauseHold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Priority {
    #[default]
    Normal,
    High,
    Highest,
    Autokill,
    Autofade,
    Duck,
}

impl Priority {
    /// Highest > High > Normal; autokill/autofade/duck keys sit at Normal.
    pub fn level(self) -> u8 {
        match self {
            Priority::High => 1,
            Priority::Highest => 2,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyParams {
    pub gain: f32,
    pub pan: f32,
    pub speed: f32,
    pub start: f64,
    pub end: Option<f64>,
    pub fade_in: f32,
    pub fade_out: f32,
    pub fade_out_to_end: bool,
    pub looped: bool,
    pub keymode: Keymode,
    pub shift_keymode: Keymode,
    pub priority: Priority,
    pub choke_group: Option<u32>,
    pub duck_percent: f32,
    pub limit_one_play: bool,
    pub rand_pitch: f32,
    pub rand_gain_db: f32,
    /// Lowpass cutoff in Hz; 0 = off.
    pub lowpass_hz: f32,
    /// Highpass cutoff in Hz; 0 = off.
    pub highpass_hz: f32,
    /// Send to the shared reverb bus, 0..1.
    pub reverb: f32,
    /// Send to the shared echo bus, 0..1.
    pub echo: f32,
}

impl Default for KeyParams {
    fn default() -> Self {
        KeyParams {
            gain: 1.0,
            pan: 0.0,
            speed: 0.0,
            start: 0.0,
            end: None,
            fade_in: 0.0,
            fade_out: 0.0,
            fade_out_to_end: false,
            looped: false,
            keymode: Keymode::Sustain,
            shift_keymode: Keymode::Kill,
            priority: Priority::Normal,
            choke_group: None,
            duck_percent: 0.0,
            limit_one_play: false,
            rand_pitch: 0.0,
            rand_gain_db: 0.0,
            lowpass_hz: 0.0,
            highpass_hz: 0.0,
            reverb: 0.0,
            echo: 0.0,
        }
    }
}

pub enum Cmd {
    SetSlot { key: KeyId, sample: Option<Arc<Sample>>, params: KeyParams },
    SetParams { key: KeyId, params: KeyParams },
    Press { key: KeyId, shift: bool },
    Release { key: KeyId },
    StopAll { fade: bool },
    StopNormal { fade: bool },
    /// Stop every voice of one key, whatever its keymode (Release is a no-op for most modes).
    StopKey { key: KeyId, fade: bool },
    /// Stop one voice (the ✕ on a card in the channels strip).
    StopVoice { voice: u32, fade: bool },
    Panic,
    ResetLimitOnePlay,
    SetMaster { gain: f32 },
    SetLimiter(LimiterParams),
    SetFx(FxParams),
    SetFadeCurve(FadeCurve),
    SetDuckRamp { secs: f32 },
    Seek { key: KeyId, secs: f64 },
    SetTap(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Started { key: KeyId, voice: u32 },
    Ended { key: KeyId, voice: u32 },
    Paused { key: KeyId, voice: u32, paused: bool },
    Progress { key: KeyId, voice: u32, pos: f64, len: f64 },
    Meter { peak_l: f32, peak_r: f32 },
}

struct Slot {
    sample: Option<Arc<Sample>>,
    params: KeyParams,
    played: bool,
}

struct Voice {
    key: KeyId,
    id: u32,
    sample: Arc<Sample>,
    p: KeyParams,
    /// Position in sample frames.
    pos: f64,
    /// Output frames since start (drives fade-in).
    age: u64,
    /// Fade-out multiplier 1 → 0 once `fading`.
    fade: f32,
    fade_step: f32,
    fading: bool,
    muted: bool,
    mute_gain: f32,
    paused: bool,
    duck: f32,
    done: bool,
    lp_coef: Option<Biquad>,
    hp_coef: Option<Biquad>,
    lp_state: [BiquadState; 2],
    hp_state: [BiquadState; 2],
}

impl Voice {
    /// Recompute filter coefficients from the current params, keeping the states' memory.
    fn set_filters(&mut self, rate: f32) {
        self.lp_coef = filter_cutoff(self.p.lowpass_hz, rate).map(|hz| Biquad::lowpass(hz, FILTER_Q, rate));
        self.hp_coef = filter_cutoff(self.p.highpass_hz, rate).map(|hz| Biquad::highpass(hz, FILTER_Q, rate));
        if let Some(c) = self.lp_coef {
            self.lp_state[0].set(c);
            self.lp_state[1].set(c);
        } else {
            self.lp_state = [BiquadState::default(); 2];
        }
        if let Some(c) = self.hp_coef {
            self.hp_state[0].set(c);
            self.hp_state[1].set(c);
        } else {
            self.hp_state = [BiquadState::default(); 2];
        }
    }

    fn bounds(&self) -> (f64, f64) {
        let frames = self.sample.frames as f64;
        let rate = self.sample.rate as f64;
        // Start must be a readable frame: start == frames with loop on read past the data.
        let start = (self.p.start * rate).clamp(0.0, (frames - 1.0).max(0.0));
        let end = self.p.end.map_or(frames, |e| (e * rate).clamp(0.0, frames));
        if end <= start {
            (start, frames)
        } else {
            (start, end)
        }
    }

    fn start_fade(&mut self, secs: f32, rate: f32) {
        let frames = (secs.max(KILL_FADE_SECS) * rate).max(1.0);
        let step = (self.fade / frames).max(1e-6);
        if !self.fading || step > self.fade_step {
            self.fade_step = step;
        }
        self.fading = true;
        // A paused voice must still be able to finish its fade.
        self.paused = false;
    }

    fn active(&self) -> bool {
        !self.done && !self.fading
    }
}

pub struct Engine {
    rate: u32,
    slots: Vec<Slot>,
    voices: Vec<Voice>,
    next_id: u32,
    cmd_rx: Consumer<Cmd>,
    ev_tx: Producer<Event>,
    garbage_tx: Producer<Arc<Sample>>,
    tap_tx: Producer<f32>,
    pending: Vec<Arc<Sample>>,
    master: f32,
    limiter: Limiter,
    reverb: Reverb,
    echo: Echo,
    /// FX buses skipped: no input and silent long enough that the buffers hold nothing audible.
    fx_idle: bool,
    fx_quiet: u32,
    /// Wet multiplier during a hard stop-all; `None` when not fading.
    fx_kill: Option<f32>,
    curve: FadeCurve,
    duck_step: f32,
    tap: bool,
    report_every: u32,
    report_count: u32,
    peak_l: f32,
    peak_r: f32,
    rng: u64,
}

pub struct Controller {
    cmd_tx: Producer<Cmd>,
    ev_rx: Consumer<Event>,
    garbage_rx: Consumer<Arc<Sample>>,
    tap_rx: Consumer<f32>,
}

pub fn new(rate: u32) -> (Engine, Controller) {
    let (cmd_tx, cmd_rx) = RingBuffer::new(4096);
    let (ev_tx, ev_rx) = RingBuffer::new(8192);
    let (garbage_tx, garbage_rx) = RingBuffer::new(1024);
    let (tap_tx, tap_rx) = RingBuffer::new(48_000 * 2 * 2);
    let slots = (0..SLOTS).map(|_| Slot { sample: None, params: KeyParams::default(), played: false }).collect();
    let engine = Engine {
        rate,
        slots,
        voices: Vec::with_capacity(MAX_VOICES),
        next_id: 1,
        cmd_rx,
        ev_tx,
        garbage_tx,
        tap_tx,
        pending: Vec::with_capacity(PENDING_GARBAGE),
        master: 1.0,
        limiter: Limiter::new(rate),
        reverb: Reverb::new(rate),
        echo: Echo::new(rate),
        fx_idle: true,
        fx_quiet: 0,
        fx_kill: None,
        curve: FadeCurve::Linear,
        duck_step: 1.0 / (0.15 * rate as f32),
        tap: false,
        report_every: (rate / 30).max(1),
        report_count: 0,
        peak_l: 0.0,
        peak_r: 0.0,
        rng: 0x9E37_79B9_7F4A_7C15,
    };
    (engine, Controller { cmd_tx, ev_rx, garbage_rx, tap_rx })
}

impl Controller {
    pub fn send(&mut self, cmd: Cmd) -> bool {
        self.cmd_tx.push(cmd).is_ok()
    }

    pub fn poll(&mut self, mut f: impl FnMut(Event)) {
        while let Ok(e) = self.ev_rx.pop() {
            f(e);
        }
    }

    pub fn collect_garbage(&mut self) {
        while let Ok(s) = self.garbage_rx.pop() {
            drop(s);
        }
    }

    pub fn read_tap(&mut self, mut f: impl FnMut(&[f32])) {
        let n = self.tap_rx.slots();
        if n == 0 {
            return;
        }
        if let Ok(chunk) = self.tap_rx.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            if !a.is_empty() {
                f(a);
            }
            if !b.is_empty() {
                f(b);
            }
            chunk.commit_all();
        }
    }
}

impl Engine {
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Fill `out` (interleaved stereo) with the next block.
    pub fn render(&mut self, out: &mut [f32]) {
        self.flush_pending();
        while let Ok(cmd) = self.cmd_rx.pop() {
            self.apply(cmd);
        }
        let duck = self.duck_targets();
        let rate = self.rate as f32;
        let mute_step = 1.0 / (MUTE_RAMP_SECS * rate);
        let curve = self.curve;
        let duck_step = self.duck_step;
        let fx_idle_frames = (FX_IDLE_SECS * rate) as u32;
        let fx_kill_step = 1.0 / (FX_KILL_SECS * rate);

        let (frames, _) = out.as_chunks_mut::<2>();
        for frame in frames {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            let (mut rev_l, mut rev_r, mut echo_l, mut echo_r) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for v in self.voices.iter_mut() {
                if v.done || v.paused {
                    continue;
                }
                if v.sample.frames == 0 {
                    v.done = true;
                    continue;
                }
                let (start, end) = v.bounds();
                let data = &v.sample.data;
                let last = v.sample.frames - 1;
                let i = (v.pos as usize).min(last);
                let frac = (v.pos - i as f64) as f32;
                let j = if (i + 1) < end as usize {
                    i + 1
                } else if v.p.looped {
                    start as usize
                } else {
                    i
                }
                .min(last);
                let (al, ar) = (data[i * 2], data[i * 2 + 1]);
                let (bl, br) = (data[j * 2], data[j * 2 + 1]);
                let mut sl = al + (bl - al) * frac;
                let mut sr = ar + (br - ar) * frac;
                if v.hp_coef.is_some() {
                    sl = v.hp_state[0].process(sl);
                    sr = v.hp_state[1].process(sr);
                }
                if v.lp_coef.is_some() {
                    sl = v.lp_state[0].process(sl);
                    sr = v.lp_state[1].process(sr);
                }

                let step = 2f64.powf(v.p.speed as f64 / 12.0);
                let mut env = 1.0f32;
                if v.p.fade_in > 0.0 {
                    env *= curve.apply(v.age as f32 / (v.p.fade_in * rate));
                }
                if v.p.fade_out_to_end && !v.p.looped && v.p.fade_out > 0.0 {
                    let remaining = ((end - v.pos) / step / rate as f64) as f32;
                    env *= curve.apply(remaining / v.p.fade_out);
                }
                if v.fading {
                    env *= curve.apply(v.fade);
                    v.fade -= v.fade_step;
                    if v.fade <= 0.0 {
                        v.done = true;
                    }
                }
                let mute_target = if v.muted { 0.0 } else { 1.0 };
                v.mute_gain += (mute_target - v.mute_gain).clamp(-mute_step, mute_step);
                v.duck += (duck.for_key(v.key) - v.duck).clamp(-duck_step, duck_step);

                let (pl, pr) = pan_gains(v.p.pan);
                let g = env * v.mute_gain * v.duck * v.p.gain;
                let (vl, vr) = (sl * g * pl, sr * g * pr);
                l += vl;
                r += vr;
                if v.p.reverb > 0.0 {
                    rev_l += vl * v.p.reverb;
                    rev_r += vr * v.p.reverb;
                }
                if v.p.echo > 0.0 {
                    echo_l += vl * v.p.echo;
                    echo_r += vr * v.p.echo;
                }

                v.age += 1;
                v.pos += step;
                if v.pos >= end {
                    if v.p.looped {
                        v.pos = start + (v.pos - end) % (end - start).max(1.0);
                    } else {
                        v.done = true;
                    }
                }
            }
            let fed = rev_l != 0.0 || rev_r != 0.0 || echo_l != 0.0 || echo_r != 0.0;
            if fed {
                self.fx_idle = false;
            }
            if !self.fx_idle {
                let (rl, rr) = self.reverb.process(rev_l, rev_r);
                let (el, er) = self.echo.process(echo_l, echo_r);
                let (mut wl, mut wr) = (rl + el, rr + er);
                if let Some(k) = self.fx_kill.as_mut() {
                    wl *= *k;
                    wr *= *k;
                    *k -= fx_kill_step;
                    if *k <= 0.0 {
                        self.fx_kill = None;
                        self.clear_fx();
                    }
                }
                l += wl;
                r += wr;
                if fed || wl.abs() + wr.abs() > 1e-6 {
                    self.fx_quiet = 0;
                } else {
                    self.fx_quiet += 1;
                    if self.fx_quiet >= fx_idle_frames {
                        // Nothing audible is left, so skip zeroing the buffers (MBs at high rates)
                        // inside the callback; the leftovers are below -120 dB.
                        self.fx_idle = true;
                        self.fx_quiet = 0;
                        self.echo.snap();
                    }
                }
            }
            let (ol, or) = self.limiter.process(l * self.master, r * self.master);
            frame[0] = ol;
            frame[1] = or;
            self.peak_l = self.peak_l.max(ol.abs());
            self.peak_r = self.peak_r.max(or.abs());
            if self.tap {
                let _ = self.tap_tx.push(ol);
                let _ = self.tap_tx.push(or);
            }
            self.report_count += 1;
            if self.report_count >= self.report_every {
                self.report_count = 0;
                self.report();
            }
        }
        self.reap();
    }

    fn report(&mut self) {
        for v in self.voices.iter().filter(|v| !v.done) {
            let rate = v.sample.rate as f64;
            let _ = self.ev_tx.push(Event::Progress {
                key: v.key,
                voice: v.id,
                pos: v.pos / rate,
                len: v.sample.frames as f64 / rate,
            });
        }
        let _ = self.ev_tx.push(Event::Meter { peak_l: self.peak_l, peak_r: self.peak_r });
        self.peak_l = 0.0;
        self.peak_r = 0.0;
    }

    /// Remove finished voices, emit Ended, hand their sample to the garbage queue.
    fn reap(&mut self) {
        let mut i = 0;
        while i < self.voices.len() {
            if self.voices[i].done {
                let v = self.voices.swap_remove(i);
                let _ = self.ev_tx.push(Event::Ended { key: v.key, voice: v.id });
                self.dispose(v.sample);
            } else {
                i += 1;
            }
        }
    }

    fn dispose(&mut self, s: Arc<Sample>) {
        if let Err(rtrb::PushError::Full(s)) = self.garbage_tx.push(s) {
            // Both queues full is not reachable in practice; dropping is the last resort.
            if self.pending.len() < PENDING_GARBAGE {
                self.pending.push(s);
            }
        }
    }

    fn flush_pending(&mut self) {
        while let Some(s) = self.pending.pop() {
            if let Err(rtrb::PushError::Full(s)) = self.garbage_tx.push(s) {
                self.pending.push(s);
                break;
            }
        }
    }

    fn apply(&mut self, cmd: Cmd) {
        let rate = self.rate as f32;
        match cmd {
            Cmd::SetSlot { key, sample, params } => {
                let slot = &mut self.slots[key as usize % SLOTS];
                let old = std::mem::replace(&mut slot.sample, sample);
                slot.params = params;
                if let Some(old) = old {
                    self.dispose(old);
                }
            }
            Cmd::SetParams { key, params } => {
                self.slots[key as usize % SLOTS].params = params;
                for v in self.voices.iter_mut().filter(|v| v.key == key) {
                    v.p = params;
                    v.set_filters(rate);
                }
            }
            Cmd::Press { key, shift } => self.press(key, shift),
            Cmd::Release { key } => self.release(key),
            Cmd::StopAll { fade } => {
                self.stop_where(fade, |v| v.p.priority.level() < 2);
                // The buses are shared: a surviving Highest voice that sends keeps its tail.
                let survivor_sends = self
                    .voices
                    .iter()
                    .any(|v| !v.done && !v.fading && (v.p.reverb > 0.0 || v.p.echo > 0.0));
                if !fade && !self.fx_idle && !survivor_sends {
                    self.fx_kill = Some(1.0);
                }
            }
            Cmd::StopNormal { fade } => self.stop_where(fade, |v| v.p.priority.level() == 0),
            Cmd::StopKey { key, fade } => self.stop_where(fade, |v| v.key == key),
            Cmd::StopVoice { voice, fade } => self.stop_where(fade, |v| v.id == voice),
            Cmd::Panic => {
                for v in self.voices.iter_mut() {
                    v.done = true;
                }
                self.clear_fx();
            }
            Cmd::ResetLimitOnePlay => {
                for s in self.slots.iter_mut() {
                    s.played = false;
                }
            }
            Cmd::SetMaster { gain } => self.master = gain.max(0.0),
            Cmd::SetLimiter(p) => self.limiter.set(p),
            Cmd::SetFx(p) => {
                self.reverb.set(&p);
                self.echo.set(&p);
                if self.fx_idle {
                    self.echo.snap();
                }
            }
            Cmd::SetFadeCurve(c) => self.curve = c,
            Cmd::SetDuckRamp { secs } => self.duck_step = 1.0 / (secs.max(0.001) * rate),
            Cmd::Seek { key, secs } => {
                if let Some(v) = self.voices.iter_mut().filter(|v| v.key == key && !v.done).max_by_key(|v| v.id) {
                    let (start, end) = v.bounds();
                    v.pos = (secs * v.sample.rate as f64).clamp(start, (end - 1.0).max(start));
                }
            }
            Cmd::SetTap(on) => self.tap = on,
        }
    }

    /// Silence the FX buses at once and stop processing them until a send feeds them again.
    fn clear_fx(&mut self) {
        self.reverb.clear();
        self.echo.clear();
        self.fx_idle = true;
        self.fx_quiet = 0;
        self.fx_kill = None;
    }

    fn stop_where(&mut self, fade: bool, pred: impl Fn(&Voice) -> bool) {
        let rate = self.rate as f32;
        for v in self.voices.iter_mut().filter(|v| !v.done && pred(v)) {
            let secs = if fade { v.p.fade_out.max(MIN_FADE_SECS) } else { KILL_FADE_SECS };
            v.start_fade(secs, rate);
        }
    }

    fn kill_key(&mut self, key: KeyId) {
        self.stop_where(false, |v| v.key == key);
    }

    fn fade_key(&mut self, key: KeyId) {
        self.stop_where(true, |v| v.key == key);
    }

    fn press(&mut self, key: KeyId, shift: bool) {
        let slot = &self.slots[key as usize % SLOTS];
        if slot.sample.is_none() {
            return;
        }
        let mode = if shift { slot.params.shift_keymode } else { slot.params.keymode };
        let playing = self.voices.iter().any(|v| v.key == key && v.active());
        let muted = self.voices.iter().any(|v| v.key == key && v.active() && v.muted);
        let paused = self.voices.iter().any(|v| v.key == key && v.active() && v.paused);
        match mode {
            Keymode::Sustain => self.start(key),
            Keymode::Restart => {
                self.kill_key(key);
                self.start(key);
            }
            Keymode::Kill | Keymode::KillHold => {
                if playing {
                    self.kill_key(key);
                } else if !shift {
                    self.start(key);
                }
            }
            Keymode::Fade | Keymode::FadeHold => {
                if playing {
                    self.fade_key(key);
                } else {
                    self.start(key);
                }
            }
            Keymode::Mute | Keymode::MuteHold => {
                if playing {
                    self.set_muted(key, !muted);
                } else {
                    self.start(key);
                }
            }
            Keymode::Pause | Keymode::PauseHold => {
                if playing {
                    self.set_paused(key, !paused);
                } else {
                    self.start(key);
                }
            }
        }
    }

    fn release(&mut self, key: KeyId) {
        match self.slots[key as usize % SLOTS].params.keymode {
            Keymode::KillHold => self.kill_key(key),
            Keymode::FadeHold => self.fade_key(key),
            Keymode::MuteHold => self.set_muted(key, true),
            Keymode::PauseHold => self.set_paused(key, true),
            _ => {}
        }
    }

    fn set_muted(&mut self, key: KeyId, muted: bool) {
        for v in self.voices.iter_mut().filter(|v| v.key == key && v.active()) {
            v.muted = muted;
        }
    }

    fn set_paused(&mut self, key: KeyId, paused: bool) {
        for v in self.voices.iter_mut().filter(|v| v.key == key && v.active() && v.paused != paused) {
            v.paused = paused;
            let _ = self.ev_tx.push(Event::Paused { key: v.key, voice: v.id, paused });
        }
    }

    /// xorshift64 → f32 in [-1, 1]. Audio-thread safe: no allocation.
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let unit = (self.rng >> 40) as f32 / 16_777_216.0;
        unit * 2.0 - 1.0
    }

    fn start(&mut self, key: KeyId) {
        let rate = self.rate as f32;
        let idx = key as usize % SLOTS;
        let mut p = self.slots[idx].params;
        if p.limit_one_play {
            if self.slots[idx].played {
                return;
            }
            self.slots[idx].played = true;
        }
        let Some(sample) = self.slots[idx].sample.clone() else { return };

        if p.rand_pitch > 0.0 {
            p.speed += self.rand() * p.rand_pitch;
        }
        if p.rand_gain_db > 0.0 {
            p.gain *= 10f32.powf(self.rand() * p.rand_gain_db / 20.0);
        }

        if let Some(g) = p.choke_group {
            for v in self.voices.iter_mut().filter(|v| v.key != key && !v.done && v.p.choke_group == Some(g)) {
                v.start_fade(KILL_FADE_SECS, rate);
            }
        }
        match p.priority {
            Priority::Autokill => self.stop_where(false, |v| v.key != key && v.p.priority.level() == 0),
            Priority::Autofade => self.stop_where(true, |v| v.key != key && v.p.priority.level() == 0),
            _ => {}
        }

        if self.voices.len() >= MAX_VOICES {
            let victim = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.p.priority.level() == 0)
                .min_by_key(|(_, v)| v.id)
                .or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.id))
                .map(|(i, _)| i);
            if let Some(i) = victim {
                let v = self.voices.swap_remove(i);
                let _ = self.ev_tx.push(Event::Ended { key: v.key, voice: v.id });
                self.dispose(v.sample);
            }
        }

        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let mut v = Voice {
            key,
            id,
            sample,
            p,
            pos: 0.0,
            age: 0,
            fade: 1.0,
            fade_step: 0.0,
            fading: false,
            muted: false,
            mute_gain: 1.0,
            paused: false,
            duck: 1.0,
            done: false,
            lp_coef: None,
            hp_coef: None,
            lp_state: [BiquadState::default(); 2],
            hp_state: [BiquadState::default(); 2],
        };
        v.set_filters(rate);
        v.pos = v.bounds().0;
        self.voices.push(v);
        let _ = self.ev_tx.push(Event::Started { key, voice: id });
    }

    /// Strongest duck among playing duck voices, and the strongest from a different key,
    /// so a ducking key never ducks itself.
    fn duck_targets(&self) -> DuckTargets {
        let mut best_key: Option<KeyId> = None;
        let mut best = 0.0f32;
        let mut other = 0.0f32;
        for v in self.voices.iter().filter(|v| v.active() && !v.paused && v.p.priority == Priority::Duck) {
            let d = v.p.duck_percent.clamp(0.0, 100.0) / 100.0;
            if best_key == Some(v.key) {
                best = best.max(d);
            } else if d > best {
                other = other.max(best);
                best = d;
                best_key = Some(v.key);
            } else {
                other = other.max(d);
            }
        }
        DuckTargets { key: best_key, best, other }
    }
}

/// Valid cutoff for a filter, clamped to what the biquad can represent at this rate.
fn filter_cutoff(hz: f32, rate: f32) -> Option<f32> {
    if hz > 0.0 {
        Some(hz.clamp(20.0, 0.45 * rate))
    } else {
        None
    }
}

struct DuckTargets {
    key: Option<KeyId>,
    best: f32,
    other: f32,
}

impl DuckTargets {
    #[inline]
    fn for_key(&self, key: KeyId) -> f32 {
        let d = if self.key == Some(key) { self.other } else { self.best };
        1.0 - d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert!(!version().is_empty());
    }

    #[test]
    fn render_silence_when_idle() {
        let (mut e, _c) = new(48_000);
        let mut buf = [1.0f32; 64];
        e.render(&mut buf);
        assert!(buf.iter().all(|&s| s == 0.0));
    }
}

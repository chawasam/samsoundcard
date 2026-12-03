use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FadeCurve {
    #[default]
    Linear,
    Exponential,
}

impl FadeCurve {
    #[inline]
    pub fn apply(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            FadeCurve::Linear => x,
            FadeCurve::Exponential => x * x,
        }
    }
}

/// RBJ cookbook biquad coefficients; plain `f32` math.
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Biquad {
    pub fn lowpass(freq: f32, q: f32, rate: f32) -> Biquad {
        Biquad::new(freq, q, rate, true)
    }

    pub fn highpass(freq: f32, q: f32, rate: f32) -> Biquad {
        Biquad::new(freq, q, rate, false)
    }

    fn new(freq: f32, q: f32, rate: f32, lowpass: bool) -> Biquad {
        let w0 = 2.0 * std::f32::consts::PI * freq / rate;
        let cos = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = if lowpass {
            let k = 1.0 - cos;
            (k * 0.5, k, k * 0.5)
        } else {
            let k = 1.0 + cos;
            (k * 0.5, -k, k * 0.5)
        };
        Biquad {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
        }
    }
}

/// Per-channel biquad state (transposed direct form II), carrying its coefficients.
#[derive(Clone, Copy, Debug, Default)]
pub struct BiquadState {
    c: Biquad,
    z1: f32,
    z2: f32,
}

impl BiquadState {
    pub fn new(c: Biquad) -> BiquadState {
        BiquadState { c, z1: 0.0, z2: 0.0 }
    }

    /// Swap coefficients without discarding the filter's memory.
    pub fn set(&mut self, c: Biquad) {
        self.c = c;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.c.b0 * x + self.z1;
        self.z1 = self.c.b1 * x - self.c.a1 * y + self.z2;
        self.z2 = self.c.b2 * x - self.c.a2 * y;
        y
    }
}

/// Balance pan: unity at centre, the far side attenuates to silence at ±1.
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    if p <= 0.0 {
        (1.0, 1.0 + p)
    } else {
        (1.0 - p, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LimiterParams {
    pub on: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub knee_db: f32,
    pub makeup: f32,
}

impl Default for LimiterParams {
    fn default() -> Self {
        LimiterParams { on: false, threshold_db: -1.0, ratio: 20.0, attack: 0.003, release: 0.01, knee_db: 0.0, makeup: 1.0 }
    }
}

/// Stereo-linked feed-forward peak compressor with soft knee; always hard-clips at ±1.
pub struct Limiter {
    p: LimiterParams,
    rate: f32,
    env: f32,
    att: f32,
    rel: f32,
}

impl Limiter {
    pub fn new(rate: u32) -> Limiter {
        let mut l = Limiter { p: LimiterParams::default(), rate: rate as f32, env: 0.0, att: 0.0, rel: 0.0 };
        l.set(LimiterParams::default());
        l
    }

    pub fn set(&mut self, p: LimiterParams) {
        self.p = p;
        self.att = coef(p.attack, self.rate);
        self.rel = coef(p.release, self.rate);
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.p.on {
            return (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0));
        }
        let peak = l.abs().max(r.abs());
        let c = if peak > self.env { self.att } else { self.rel };
        self.env = c * self.env + (1.0 - c) * peak;
        let level_db = 20.0 * (self.env + 1e-9).log10();
        let over = level_db - self.p.threshold_db;
        let slope = 1.0 / self.p.ratio.max(1.0) - 1.0;
        let knee = self.p.knee_db.max(0.0);
        let gr_db = if knee > 0.0 && 2.0 * over.abs() <= knee {
            slope * (over + knee * 0.5).powi(2) / (2.0 * knee)
        } else if over > 0.0 {
            slope * over
        } else {
            0.0
        };
        let g = 10f32.powf(gr_db / 20.0) * self.p.makeup;
        ((l * g).clamp(-1.0, 1.0), (r * g).clamp(-1.0, 1.0))
    }
}

fn coef(secs: f32, rate: f32) -> f32 {
    if secs <= 0.0 {
        0.0
    } else {
        (-1.0 / (secs * rate)).exp()
    }
}

/// Settings of the shared reverb and echo buses (every key feeds them through its sends).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FxParams {
    /// Reverb room size 0..1.
    pub reverb_size: f32,
    /// Reverb high-frequency damping 0..1.
    pub reverb_damp: f32,
    /// Echo delay in seconds, clamped to `ECHO_MAX_SECS`.
    pub echo_secs: f32,
    /// Echo feedback 0..`ECHO_MAX_FEEDBACK`.
    pub echo_feedback: f32,
}

impl Default for FxParams {
    fn default() -> Self {
        FxParams { reverb_size: 0.7, reverb_damp: 0.5, echo_secs: 0.35, echo_feedback: 0.35 }
    }
}

pub const ECHO_MAX_SECS: f32 = 2.0;
pub const ECHO_MAX_FEEDBACK: f32 = 0.9;

/// Values this small decay into denormals, which are slow on x86; snap them to zero.
#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Comb {
        Comb { buf: vec![0.0; len.max(1)], i: 0, store: 0.0 }
    }

    #[inline]
    fn process(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.i];
        self.store = flush(out * (1.0 - damp) + self.store * damp);
        self.buf[self.i] = flush(x + self.store * feedback);
        self.i += 1;
        if self.i == self.buf.len() {
            self.i = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.store = 0.0;
    }
}

struct Allpass {
    buf: Vec<f32>,
    i: usize,
}

impl Allpass {
    fn new(len: usize) -> Allpass {
        Allpass { buf: vec![0.0; len.max(1)], i: 0 }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        self.buf[self.i] = flush(x + b * 0.5);
        self.i += 1;
        if self.i == self.buf.len() {
            self.i = 0;
        }
        b - x
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNING: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;

/// Freeverb (Jezar at Dreampoint, public domain). Buffers are allocated once in `new`.
pub struct Reverb {
    combs: [Vec<Comb>; 2],
    allpasses: [Vec<Allpass>; 2],
    feedback: f32,
    damp: f32,
}

impl Reverb {
    pub fn new(rate: u32) -> Reverb {
        let scale = |n: usize| (n as f64 * rate as f64 / 44_100.0).round() as usize;
        let side = |spread: usize| {
            (
                COMB_TUNING.iter().map(|&n| Comb::new(scale(n + spread))).collect(),
                ALLPASS_TUNING.iter().map(|&n| Allpass::new(scale(n + spread))).collect(),
            )
        };
        let (cl, al) = side(0);
        let (cr, ar) = side(STEREO_SPREAD);
        let mut r = Reverb { combs: [cl, cr], allpasses: [al, ar], feedback: 0.0, damp: 0.0 };
        r.set(&FxParams::default());
        r
    }

    pub fn set(&mut self, p: &FxParams) {
        self.feedback = p.reverb_size.clamp(0.0, 1.0) * 0.28 + 0.7;
        self.damp = p.reverb_damp.clamp(0.0, 1.0) * 0.4;
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let x = (l + r) * 0.015;
        let mut out = [0.0f32; 2];
        for (ch, o) in out.iter_mut().enumerate() {
            let mut acc = 0.0;
            for c in self.combs[ch].iter_mut() {
                acc += c.process(x, self.feedback, self.damp);
            }
            for a in self.allpasses[ch].iter_mut() {
                acc = a.process(acc);
            }
            *o = acc;
        }
        (out[0] * REVERB_WET, out[1] * REVERB_WET)
    }

    pub fn clear(&mut self) {
        self.combs.iter_mut().flatten().for_each(Comb::clear);
        self.allpasses.iter_mut().flatten().for_each(Allpass::clear);
    }
}

/// Wet level: at a 100% send in the biggest room the reverb peaks near the dry level
/// (measured: a 0.3 sine gives ~0.3 of wet at size 1), so a full send never buries the sound.
const REVERB_WET: f32 = 0.6;

/// Stereo feedback delay with a lowpass in the loop, so repeats darken like a real echo.
pub struct Echo {
    buf: [Vec<f32>; 2],
    w: usize,
    rate: f32,
    /// Delay in frames, slewed toward `target` so a time change glides instead of clicking.
    delay: f32,
    target: f32,
    feedback: f32,
    lp: [f32; 2],
    lp_coef: f32,
}

impl Echo {
    pub fn new(rate: u32) -> Echo {
        let len = (ECHO_MAX_SECS * rate as f32) as usize + 2;
        let mut e = Echo {
            buf: [vec![0.0; len], vec![0.0; len]],
            w: 0,
            rate: rate as f32,
            delay: 0.0,
            target: 0.0,
            feedback: 0.0,
            lp: [0.0; 2],
            lp_coef: (-2.0 * std::f32::consts::PI * 5_000.0 / rate as f32).exp(),
        };
        e.set(&FxParams::default());
        e.delay = e.target;
        e
    }

    pub fn set(&mut self, p: &FxParams) {
        let max = (self.buf[0].len() - 2) as f32;
        self.target = (p.echo_secs * self.rate).clamp(1.0, max);
        self.feedback = p.echo_feedback.clamp(0.0, ECHO_MAX_FEEDBACK);
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        // Glide at most half a frame per frame: a one-octave-down pitch bend at worst, never a jump.
        self.delay += (self.target - self.delay).clamp(-0.5, 0.5);
        let len = self.buf[0].len();
        // f64: at 384 kHz the index reaches ~1.5M, where f32 keeps only 1/8-frame steps.
        let pos = self.w as f64 - self.delay as f64 + len as f64;
        let i = pos as usize % len;
        let j = (i + 1) % len;
        let frac = pos.fract() as f32;
        let mut out = [0.0f32; 2];
        for (ch, x) in [l, r].into_iter().enumerate() {
            let b = &self.buf[ch];
            let y = b[i] + (b[j] - b[i]) * frac;
            self.lp[ch] = flush(y + (self.lp[ch] - y) * self.lp_coef);
            self.buf[ch][self.w] = flush(x + self.lp[ch] * self.feedback);
            out[ch] = y;
        }
        self.w = (self.w + 1) % len;
        (out[0], out[1])
    }

    pub fn clear(&mut self) {
        self.buf[0].fill(0.0);
        self.buf[1].fill(0.0);
        self.lp = [0.0; 2];
        self.snap();
    }

    /// Jump straight to the target delay; only safe while the buffer is silent.
    pub fn snap(&mut self) {
        self.delay = self.target;
    }
}

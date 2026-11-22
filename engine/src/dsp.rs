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

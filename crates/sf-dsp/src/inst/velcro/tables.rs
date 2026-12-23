//! Band-limited wavetables: factory generators, half-octave mips, and the
//! incremental builder that lets a table change while notes are sounding.
use super::util::*;
use std::f32::consts::{PI, TAU};

pub const WT_COUNT: usize = 24;
pub const LEVELS: usize = 18;
/// Highest harmonic kept by each mip.
pub const HARM: [usize; LEVELS] = [512, 362, 256, 181, 128, 90, 64, 45, 32, 23, 16, 11, 8, 6, 4, 3, 2, 1];
const BITS: [u32; LEVELS] = [11, 11, 10, 10, 9, 9, 8, 8, 7, 7, 6, 6, 6, 6, 6, 6, 6, 6];
const fn offs() -> [usize; LEVELS + 1] {
    let mut o = [0; LEVELS + 1];
    let mut i = 0;
    while i < LEVELS {
        o[i + 1] = o[i] + (1 << BITS[i]) + 3;
        i += 1;
    }
    o
}
const OFFS: [usize; LEVELS + 1] = offs();
/// Floats per frame, all mips.
pub const FRAME: usize = OFFS[LEVELS];
pub const FACTORY_FRAMES: usize = 32;
pub const MAX_FRAMES: usize = 256;

pub struct Table {
    pub data: Vec<f32>,
    pub frames: usize,
}
impl Table {
    pub fn new() -> Self {
        Self { data: vec![0.0; FRAME * FACTORY_FRAMES], frames: 1 }
    }
    pub fn reserve(&mut self, frames: usize) {
        if self.data.len() < frames * FRAME {
            self.data.resize(frames * FRAME, 0.0);
        }
    }
    /// (slice of N+3 samples starting one before sample 0, log2 N)
    #[inline]
    pub fn level(&self, frame: usize, lv: usize) -> (&[f32], u32) {
        let o = frame * FRAME;
        (&self.data[o + OFFS[lv]..o + OFFS[lv + 1]], BITS[lv])
    }
    /// Cubic read of frame `k` + `f` at mip `lv`.
    #[inline]
    pub fn read(&self, k: usize, f: f32, lv: usize, ph: u32) -> f32 {
        let (a, b) = self.level(k, lv);
        let i = (ph >> (32 - b)) as usize;
        let t = (ph << b) as f32 * (1.0 / 4_294_967_296.0);
        let x = herm(a[i], a[i + 1], a[i + 2], a[i + 3], t);
        if f <= 0.0 || k + 1 >= self.frames {
            return x;
        }
        let (a, _) = self.level(k + 1, lv);
        lerp(x, herm(a[i], a[i + 1], a[i + 2], a[i + 3], t), f)
    }
}
/// Mip for a phase increment (cycles/sample): (level, weight of level + 1).
#[inline]
pub fn mip(inc: f32) -> (usize, f32) {
    let x = 0.5 / inc.max(1e-9);
    let mut l = 0;
    while l + 1 < LEVELS && HARM[l] as f32 > x {
        l += 1;
    }
    let r = HARM[l] as f32 / x;
    (l, if l + 1 < LEVELS { ((r - 0.85) * (1.0 / 0.15)).clamp(0.0, 1.0) } else { 0.0 })
}

/// Working memory for building frames.
pub struct Work {
    pub fft: Fft,
    re: Vec<f32>,
    im: Vec<f32>,
    xr: Vec<f32>,
    xi: Vec<f32>,
}
impl Work {
    pub fn new() -> Self {
        let z = || vec![0.0; 2048];
        Self { fft: Fft::new(), re: z(), im: z(), xr: z(), xi: z() }
    }
    /// Turn the spectrum in xr/xi (bins 1..=512, "Σ X e^{+}" scaling) into frame `k`.
    fn emit(&mut self, t: &mut Table, k: usize, normalise: bool) {
        let mut g = 1.0;
        for lv in 0..LEVELS {
            let n = 1usize << BITS[lv];
            let (re, im) = (&mut self.re[..n], &mut self.im[..n]);
            re.fill(0.0);
            im.fill(0.0);
            for h in 1..=HARM[lv] {
                re[h] = self.xr[h];
                im[h] = self.xi[h];
                re[n - h] = self.xr[h];
                im[n - h] = -self.xi[h];
            }
            self.fft.run(re, im, true);
            if lv == 0 && normalise {
                let p = re.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                g = if p > 1e-9 { 1.0 / p } else { 0.0 };
            }
            let o = k * FRAME + OFFS[lv];
            let d = &mut t.data[o..o + n + 3];
            for i in 0..n {
                d[i + 1] = fin(re[i] * g);
            }
            d[0] = d[n];
            d[n + 1] = d[1];
            d[n + 2] = d[2];
        }
    }
    /// Spectrum of the waveform currently in `re`.
    fn analyse(&mut self) {
        self.im.fill(0.0);
        self.fft.run(&mut self.re, &mut self.im, false);
        for h in 1..=512 {
            self.xr[h] = self.re[h] / 2048.0;
            self.xi[h] = self.im[h] / 2048.0;
        }
    }
    pub fn factory(&mut self, t: &mut Table, id: usize, k: usize) {
        let m = k as f32 / (FACTORY_FRAMES - 1) as f32;
        if spectral(id, m, &mut self.xr, &mut self.xi) {
            self.emit(t, k, true);
            return;
        }
        for i in 0..2048 {
            self.re[i] = fin(wave(id, m, i as f32 / 2048.0, i));
        }
        self.analyse();
        self.emit(t, k, true);
    }
    /// Cycle `k` of `src`, each `len` source frames long (may be fractional).
    pub fn custom(&mut self, t: &mut Table, l: &[f32], r: &[f32], len: f64, k: usize) {
        let n = l.len() as isize;
        let at = |i: isize| {
            let i = i.clamp(0, n - 1) as usize;
            if r.len() == l.len() {
                0.5 * (l[i] + r[i])
            } else {
                l[i]
            }
        };
        for i in 0..2048 {
            let p = k as f64 * len + i as f64 * len / 2048.0;
            let b = p.floor();
            let f = (p - b) as f32;
            let b = b as isize;
            let v = if f < 1e-4 { at(b) } else { herm(at(b - 1), at(b), at(b + 1), at(b + 2), f) };
            self.re[i] = fin(v).clamp(-4.0, 4.0);
        }
        self.analyse();
        self.emit(t, k, false);
    }
}

fn bump(h: f32, c: f32, w: f32) -> f32 {
    let x = (h - c) / w;
    (-x * x).exp()
}
const VOW: [[f32; 3]; 5] = [[730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [270.0, 2290.0, 3010.0], [570.0, 840.0, 2410.0], [300.0, 870.0, 2240.0]];

/// Tables defined by their harmonics. Sine series (amplitude a → X = −i·a).
fn spectral(id: usize, m: f32, xr: &mut [f32], xi: &mut [f32]) -> bool {
    if !matches!(id, 0 | 1 | 4 | 5 | 6 | 7 | 8 | 14 | 15 | 16 | 17 | 19 | 20) {
        return false;
    }
    let vow = |hz: f32, m: f32| {
        let p = m * 3.999;
        let (i, t) = (p as usize, p.fract());
        let mut s = 0.02;
        for f in 0..3 {
            let c = lerp(VOW[i][f], VOW[i + 1][f], t);
            s += bump(hz, c, 60.0 + c * 0.09) * [1.0, 0.6, 0.35][f];
        }
        s
    };
    for h in 1..=512usize {
        let hf = h as f32;
        let odd = h % 2 == 1;
        let mut ph = 0.0; // cycles
        let a = match id {
            0 => {
                // sine → triangle → saw → square
                let b = |w: usize| match w {
                    0 => f32::from(h == 1),
                    1 => {
                        if odd {
                            0.81 / (hf * hf) * if h % 4 == 1 { 1.0 } else { -1.0 }
                        } else {
                            0.0
                        }
                    }
                    2 => 0.6 / hf,
                    _ => {
                        if odd {
                            1.0 / hf
                        } else {
                            0.0
                        }
                    }
                };
                let p = (m * 3.0).min(2.9999);
                let i = p as usize;
                lerp(b(i), b(i + 1), if m >= 1.0 { 1.0 } else { p.fract() })
            }
            1 => {
                let mut s = 1.0 / hf;
                for (j, w) in [(2, 1.0f32), (3, 0.9), (5, 0.8), (8, 0.7)].into_iter().enumerate() {
                    if h % w.0 == 0 {
                        let on = (m * 4.0 - j as f32).clamp(0.0, 1.0);
                        s += on * w.1 * w.0 as f32 / hf * 0.7 * if j % 2 == 0 { -1.0 } else { 1.0 };
                    }
                }
                s
            }
            4 => {
                let c = 1.0 + 40.0 * m * m;
                f32::from(h == 1) * 0.5 + bump(hf, c, 1.0 + c * 0.18)
            }
            5 => {
                if h == 1 {
                    1.0
                } else if odd {
                    (1.0 - m) / hf
                } else {
                    m * 1.3 / hf
                }
            }
            6 => vow(hf * 110.0, m) / hf.powf(0.35),
            7 => {
                const BAR: [usize; 9] = [1, 2, 3, 4, 6, 8, 10, 12, 16];
                match BAR.iter().position(|b| *b == h) {
                    Some(j) => (0.5 + 0.5 * (TAU * (m * 1.7 - j as f32 * 0.17)).cos()) * if j < 2 { 1.0 } else { 0.75 },
                    None => 0.0,
                }
            }
            8 => {
                const BELL: [(usize, f32); 12] =
                    [(2, 0.7), (4, 1.0), (5, 0.8), (6, 0.6), (8, 0.7), (11, 0.5), (15, 0.45), (19, 0.4), (25, 0.33), (32, 0.28), (41, 0.22), (53, 0.18)];
                ph = hash01(h as u32, 8);
                BELL.iter().find(|b| b.0 == h).map_or(0.0, |b| b.1 * (-(1.0 - m) * hf * 0.12).exp()) + f32::from(h == 1) * 0.35
            }
            14 => {
                let p = m * 4.0;
                let (i, t) = (p as u32, p.fract());
                let r = |s: u32| hash01(h as u32, 100 + s).powi(3);
                ph = hash01(h as u32, 99);
                lerp(r(i), r(i + 1), t) / hf.sqrt() * (-hf / 260.0).exp()
            }
            15 => (PI * hf * (0.02 + m * 0.48)).cos().powi(2) / hf.powf(0.75),
            16 => hf.powf(-(3.0 - 2.65 * m)),
            17 => {
                let c = 2.0 * 40f32.powf(m);
                (if hf < c { 1.0 / hf } else { (c / hf).powi(3) / hf }) + 1.4 * bump(hf, c, 0.6 + c * 0.07) / c.sqrt()
            }
            19 => {
                ph = hash01(h as u32, 19);
                let star = if h.is_power_of_two() || h % 6 == 0 || h == 3 { 1.0 } else { 0.12 };
                star * (vow(hf * 180.0, 1.0 - m) + 0.1 * m) / hf.powf(0.3)
            }
            _ => {
                // plate: modal cluster positions sweep with m
                ph = hash01(h as u32, 20);
                let j = (hf * (1.0 + 0.35 * m)).powf(0.62);
                let near = 1.0 - 2.0 * (j - j.round()).abs();
                near.max(0.0).powi(4) / hf.powf(0.9 - 0.5 * m)
            }
        };
        let (s, c) = (TAU * ph).sin_cos();
        // a·sin(θ+ph): X = a/2·(sin ph − i·cos ph)
        xr[h] = 0.5 * a * s;
        xi[h] = -0.5 * a * c;
    }
    true
}
/// Tables defined by their waveform.
fn wave(id: usize, m: f32, x: f32, i: usize) -> f32 {
    let s = |p: f32| (TAU * p).sin();
    match id {
        2 => {
            if x < 0.5 - 0.47 * m {
                1.0
            } else {
                -1.0
            }
        }
        3 => {
            let r = 1.0 + 7.0 * m;
            1.0 - 2.0 * (x * r).fract()
        }
        9 => {
            // ratio walks through integers, crossfaded
            let p = 1.0 + m * 11.0;
            let (a, t) = (p.floor(), p.fract());
            lerp(s(x + 0.35 * s(a * x)), s(x + 0.35 * s((a + 1.0) * x)), t)
        }
        10 => s(x + 1.3 * m * m * s(2.0 * x) + 0.12 * m * s(x)),
        11 => {
            let k = 0.5 - 0.47 * m;
            let p = if x < k { 0.5 * x / k } else { 0.5 + 0.5 * (x - k) / (1.0 - k) };
            -(TAU * p).cos()
        }
        12 => (s(x) * PI * (0.5 + 3.5 * m) + m * 0.6).sin() - (m * 0.6).sin(),
        13 => {
            let q = 1.0 + 15.0 * (1.0 - m) * (1.0 - m);
            (s(x) * q + 0.001).round() / q + 0.15 * m * s(x * 16.0).signum() * s(x)
        }
        18 => {
            let a = (i >> 3) as u32;
            let k = 1.0 + m * 30.0;
            let v = |k: u32| ((a ^ (a.wrapping_mul(k) >> 2)) & 255) as f32 / 127.5 - 1.0;
            lerp(v(k as u32), v(k as u32 + 1), k.fract())
        }
        21 => {
            let n = 16;
            let j = (x * n as f32) as u32 % n;
            let thr = hash01(j, 21);
            (((thr + m) * 2.0).fract() * 4.0).floor() / 1.5 - 1.0 + if j < n / 2 { 0.5 } else { -0.5 }
        }
        22 => {
            let n = 1.0 + 15.0 * m;
            s(n * x.powf(1.0 + 1.5 * m)) * if m > 0.0 { (1.0 - x).powf(0.4 * m).min(1.0) } else { 1.0 }
        }
        _ => {
            // growler: folded FM with a moving formant
            let f = 2.0 + 10.0 * (0.5 - 0.5 * (PI * m).cos());
            let g = s(x + 0.22 * s(x * 2.0) * (1.0 + 2.0 * m));
            let w = 0.5 - 0.5 * (TAU * x).cos();
            tanh(1.8 * g + 1.6 * w * (TAU * (f * x)).sin() * (0.4 + m))
        }
    }
}

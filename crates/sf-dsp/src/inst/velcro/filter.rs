//! The 79 filter types. Each type maps (cutoff, resonance, var) to eight
//! coefficients at control rate; the sample loop ramps them linearly, so
//! modulation never steps.
use super::util::*;
use std::f32::consts::FRAC_1_SQRT_2;

pub const FILTER_COUNT: usize = 79;
/// Samples per delay line (4 per filter).
const LN: usize = 4096;

const LP: usize = 0;
const HP: usize = 1;
const BP: usize = 2;
const PK: usize = 3;
const NT: usize = 4;
/// (first, second, parallel) of the dual types 18–30.
const DUAL: [(usize, usize, bool); 13] = [
    (LP, HP, true),
    (LP, BP, true),
    (LP, PK, false),
    (LP, NT, false),
    (HP, BP, true),
    (HP, PK, false),
    (HP, NT, false),
    (BP, PK, true),
    (BP, NT, false),
    (PK, PK, false),
    (PK, NT, false),
    (NT, NT, false),
    (LP, LP, false),
];
/// Formants (Hz) of the three vowel sets, five vowels each.
const VOWEL: [[[f32; 3]; 5]; 3] = [
    [[730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [270.0, 2290.0, 3010.0], [570.0, 840.0, 2410.0], [300.0, 870.0, 2240.0]],
    [[850.0, 1610.0, 2850.0], [610.0, 2330.0, 2990.0], [310.0, 2790.0, 3310.0], [590.0, 920.0, 2710.0], [370.0, 950.0, 2670.0]],
    [[300.0, 2290.0, 3010.0], [390.0, 1990.0, 2550.0], [660.0, 1720.0, 2410.0], [440.0, 1020.0, 2240.0], [490.0, 1350.0, 1690.0]],
];

#[derive(Clone)]
pub struct Filter {
    ty: usize,
    s: [[f32; 14]; 2],
    c: [f32; 8],
    t: [f32; 8],
    d: [f32; 8],
    drv: [f32; 2], // current, step
    drv_t: f32,
    mix: [f32; 2],
    mix_t: f32,
    ph: [f32; 2],
    lines: Vec<f32>,
    w: usize,
    /// how much of the lines has been written since the last clear
    used: usize,
    fresh: bool,
}

#[inline]
fn pick(m: usize, x: f32, (lp, bp, hp): (f32, f32, f32), k: f32) -> f32 {
    match m {
        LP => lp,
        HP => hp,
        BP => bp * k.max(0.35),
        PK => x + bp * k * (5.0 - 2.0 * k),
        _ => x - bp * k,
    }
}
fn is_line(ty: usize) -> bool {
    matches!(ty, 35..=40 | 53..=55 | 63..=66 | 76)
}
/// Audio-taper resonance → SVF damping.
#[inline]
fn damp(res: f32) -> f32 {
    2.0 * (1.0 - res).powf(1.4).max(0.015)
}

/// The per-type coefficients.
fn coefs(ty: usize, hz: f32, res: f32, var: f32, sr: f32) -> [f32; 8] {
    let hz = hz.clamp(16.0, 20000.0);
    let g = tpt(hz, sr);
    let k = damp(res);
    let mut c = [g, k, var, 0.0, 0.0, 0.0, 0.0, 0.0];
    let dl = |hz: f32| (sr / hz.max(1.0)).clamp(2.0, LN as f32 - 4.0);
    match ty {
        0..=3 | 72..=75 | 77 | 78 => {
            c[0] = g / (1.0 + g);
            c[1] = res * if ty == 73 { 9.0 } else { 4.15 };
            c[3] = tpt(120.0, sr);
            c[3] /= 1.0 + c[3];
            c[4] = tpt((hz * 3.0).max(400.0), sr);
            c[4] /= 1.0 + c[4];
        }
        18..=30 => c[2] = tpt(hz * exp2(var * 6.0), sr),
        // combs: delay, feedback, damping low-pass, damping high-pass
        35..=43 | 53 | 54 | 76 => {
            let kind = if (41..=43).contains(&ty) { ty - 41 } else { (ty - 35) % 3 };
            let (lo, hi) = match (ty, kind) {
                (53..=54, _) | (_, 0) => (0.0, 20000.0 * exp2(-7.0 * var)),
                (76, _) => (0.0, 20000.0),
                (_, 1) => (20.0 * exp2(7.5 * var), 20000.0),
                _ => (20.0 * exp2(5.0 * (1.0 - var)), 20000.0 * exp2(-4.0 * (1.0 - var))),
            };
            c[0] = if (41..=43).contains(&ty) { g / (1.0 + g) } else { dl(hz) };
            c[1] = res * if (41..=43).contains(&ty) { 0.93 } else { 0.985 };
            c[2] = {
                let g = tpt(hi, sr);
                g / (1.0 + g)
            };
            c[3] = if lo > 0.0 {
                let g = tpt(lo, sr);
                g / (1.0 + g)
            } else {
                0.0
            };
            if ty == 76 {
                c[4] = dl(hz * exp2(var * 3.0));
            }
        }
        44..=48 => {
            let gain = (var * 2.0 - 1.0) * 24.0;
            let kind = match ty {
                44 | 45 => 0,
                46 => 1,
                _ => 2,
            };
            if ty == 44 || ty == 47 {
                c = [g / (1.0 + g), db(gain), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
            } else {
                let e = eq_coef(kind, hz, sr, gain, 0.5 + res * res * 8.0);
                c[..5].copy_from_slice(&e);
            }
        }
        49 | 50 => c = [hz / sr, res * 0.9, var, hz * exp2(var) / sr, 0.0, 0.0, 0.0, 0.0],
        51 | 52 => c = [(hz * 2.0 / sr).min(1.0), res, var, 0.0, 0.0, 0.0, 0.0, 0.0],
        55 => {
            c[0] = dl(hz * 0.5 + 12.0);
            c[1] = 0.3 + res * 0.68;
            c[2] = {
                let g = tpt(16000.0 * exp2(-5.0 * var), sr);
                g / (1.0 + g)
            };
        }
        58 => {
            let g = tpt(hz.min(180.0), sr);
            c[3] = g / (1.0 + g);
        }
        59..=61 => {
            // cutoff walks through the vowels, Var shifts all formants
            let p = ((hz / 20.0).ln() / 6.9078).clamp(0.0, 1.0) * 3.999;
            let (i, t) = (p as usize, p.fract());
            for f in 0..3 {
                let v = &VOWEL[ty - 59];
                c[f] = tpt(lerp(v[i][f], v[i + 1][f], t) * exp2(var * 1.5 - 0.0), sr);
            }
            c[3] = 0.28 - 0.24 * res;
        }
        62 => c[1] = 0.15 + 3.5 * var * var,
        63..=66 => {
            c[2] = dl(20.0 * exp2(var * 7.0));
            c[3] = 0.5 + res * 0.48;
            c[1] = 1.4 - res;
        }
        70 => {
            // centre = open; left closes a low-pass, right opens a high-pass
            let n = (hz / 20.0).ln() / 6.9078;
            c[0] = tpt(if n < 0.5 { 20000.0 * exp2((n - 0.5) * 17.0) } else { 20000.0 }, sr);
            c[3] = tpt(if n > 0.5 { 16.0 * exp2((n - 0.5) * 17.0) } else { 10.0 }, sr);
        }
        71 => {
            c[0] = g / (1.0 + g);
            c[1] = res * 0.8;
            c[2] = 1.0 + var * 10.99;
        }
        _ => {}
    }
    c
}

impl Filter {
    pub fn new() -> Self {
        Self {
            ty: 0,
            s: [[0.0; 14]; 2],
            c: [0.0; 8],
            t: [0.0; 8],
            d: [0.0; 8],
            drv: [0.0; 2],
            drv_t: 0.0,
            mix: [1.0, 0.0],
            mix_t: 1.0,
            ph: [0.0; 2],
            lines: vec![0.0; LN * 4],
            w: 0,
            used: 0,
            fresh: true,
        }
    }
    pub fn clear(&mut self) {
        self.s = [[0.0; 14]; 2];
        self.ph = [0.0; 2];
        self.wipe();
        self.fresh = true;
    }
    fn wipe(&mut self) {
        let n = self.used.min(LN);
        if n > 0 {
            // the last `n` written slots of each line, ending at w
            for l in 0..4 {
                let line = &mut self.lines[l * LN..][..LN];
                if n >= LN {
                    line.fill(0.0);
                } else {
                    for i in 0..n {
                        line[(self.w + LN - 1 - i) & (LN - 1)] = 0.0;
                    }
                }
            }
        }
        self.used = 0;
    }
    /// Targets for the next `n` samples.
    #[allow(clippy::too_many_arguments)]
    pub fn set(&mut self, ty: usize, hz: f32, res: f32, drv: f32, var: f32, mix: f32, sr: f32, n: usize) {
        let ty = ty.min(FILTER_COUNT - 1);
        if ty != self.ty {
            self.ty = ty;
            let keep = self.mix;
            self.clear();
            // fade the new type in from dry
            self.mix = if keep[0] > 0.0 { [0.0, 0.0] } else { keep };
            self.c = coefs(ty, hz, res, var, sr);
            self.drv[0] = drv;
            self.fresh = false;
        }
        self.t = coefs(ty, hz, res, var, sr);
        if self.fresh {
            self.c = self.t;
            self.drv[0] = drv;
            self.mix[0] = mix;
            self.fresh = false;
        }
        self.drv_t = drv;
        self.mix_t = mix;
        let r = 1.0 / n as f32;
        for i in 0..8 {
            self.d[i] = (self.t[i] - self.c[i]) * r;
        }
        self.drv[1] = (drv - self.drv[0]) * r;
        self.mix[1] = (mix - self.mix[0]) * r;
    }
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let driven = self.drv[0] > 1e-4 || self.drv_t > 1e-4;
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let mix = self.mix[0];
            for (ch, io) in [l, r].into_iter().enumerate() {
                let dry = *io;
                let mut x = dry;
                if driven {
                    let g = 1.0 + 20.0 * self.drv[0] * self.drv[0];
                    x = tanh(x * g) * (1.0 + 0.25 * self.drv[0]) / g.sqrt().min(2.2);
                }
                let y = self.one(ch, x + 1e-18);
                *io = dry + (y - dry) * mix;
            }
            self.w = (self.w + 1) & (LN - 1);
            for i in 0..8 {
                self.c[i] += self.d[i];
            }
            self.drv[0] += self.drv[1];
            self.mix[0] += self.mix[1];
        }
        if is_line(self.ty) {
            self.used = (self.used + l.len()).min(LN);
        }
        if !(self.s[0].iter().chain(&self.s[1]).sum::<f32>()).is_finite() {
            self.clear();
        }
    }
    #[inline]
    fn tap(&self, line: usize, d: f32) -> f32 {
        let i = d as usize;
        let f = d - i as f32;
        let b = line * LN;
        let a = self.lines[b + ((self.w + LN - i) & (LN - 1))];
        let c = self.lines[b + ((self.w + LN - i - 1) & (LN - 1))];
        lerp(a, c, f)
    }
    #[inline]
    fn put(&mut self, line: usize, x: f32) {
        self.lines[line * LN + self.w] = fin(x).clamp(-4.0, 4.0);
    }
    /// Four-pole ladder → (saturated input, y1..y4).
    #[inline]
    fn ladder(s: &mut [f32; 14], x: f32, g: f32, k: f32, style: u8, amt: f32) -> [f32; 5] {
        let g2 = g * g;
        let r = 1.0 - g;
        // instantaneous response of the cascade to its stored states
        let fb = r * (s[0] * g2 * g + s[1] * g2 + s[2] * g + s[3]);
        let u = (x * (1.0 + k * 0.35) - k * fb) / (1.0 + k * g2 * g2);
        let u = match style {
            // clean: only the runaway is limited
            1 => {
                if u.abs() < 1.5 {
                    u
                } else {
                    u.signum() * (1.5 + 1.5 * tanh((u.abs() - 1.5) / 1.5))
                }
            }
            2 => tanh(u + 0.15 * u * u.abs().min(1.0)),
            _ => tanh(u),
        };
        let mut y = [u; 5];
        let mut z = u;
        for i in 0..4 {
            if style == 3 {
                z = tanh(z * (1.0 + 3.0 * amt)) / (1.0 + 1.6 * amt);
            }
            let v = (z - s[i]) * g;
            z = v + s[i];
            s[i] = z + v;
            y[i + 1] = z;
        }
        y
    }
    #[inline]
    fn one(&mut self, ch: usize, x: f32) -> f32 {
        let c = self.c;
        let (g, k, v) = (c[0], c[1], c[2]);
        let ty = self.ty;
        match ty {
            0..=3 => {
                let y = Self::ladder(&mut self.s[ch], x, g, k, 0, 0.0)[ty + 1];
                y + v * 0.8 * (tanh(y * 2.5) - y)
            }
            4..=17 => {
                let s = &mut self.s[ch];
                let (fam, stages) = match ty {
                    4..=7 => (LP, ty - 3),
                    8..=11 => (HP, ty - 7),
                    12 | 13 => (BP, (ty - 11) * 2),
                    14 | 15 => (PK, (ty - 13) * 2),
                    _ => (NT, (ty - 15) * 2),
                };
                let mut y = x;
                if stages & 1 == 1 {
                    let g1 = g / (1.0 + g);
                    let lp = pole(&mut s[8], y, g1);
                    let o = if fam == LP { lp } else { y - lp };
                    // a single pole cannot resonate: add a peak at the cutoff
                    let peak = if stages == 1 { svf(&mut s[0..2], y, g, k).1 * k * (1.0 - 0.5 * k) * 1.5 } else { 0.0 };
                    y = o + peak;
                }
                if stages >= 2 {
                    let o = svf(&mut s[0..2], y, g, k);
                    y = pick(fam, y, o, k);
                }
                if stages == 4 {
                    let k2 = if fam == LP || fam == HP { 1.2 } else { k };
                    let o = svf(&mut s[2..4], y, g, k2);
                    y = pick(fam, y, o, k2);
                }
                y + v * 0.8 * (tanh(y * 2.5) - y)
            }
            18..=30 => {
                let (a, b, par) = DUAL[ty - 18];
                let s = &mut self.s[ch];
                let o = svf(&mut s[0..2], x, g, k);
                let y = pick(a, x, o, k);
                let i = if par { x } else { y };
                let o = svf(&mut s[2..4], i, v, k);
                let z = pick(b, i, o, k);
                if par {
                    (y + z) * 0.75
                } else {
                    z
                }
            }
            31..=34 => {
                let o = svf(&mut self.s[ch][0..2], x, g, k);
                let (a, b, d) = match ty {
                    31 => (LP, BP, HP),
                    32 => (LP, PK, HP),
                    33 => (LP, NT, HP),
                    _ => (BP, PK, NT),
                };
                let m = v * 2.0;
                if m < 1.0 {
                    lerp(pick(a, x, o, k), pick(b, x, o, k), m)
                } else {
                    lerp(pick(b, x, o, k), pick(d, x, o, k), m - 1.0)
                }
            }
            35..=40 => {
                let d = self.tap(ch, (g - 1.0).max(1.0));
                let s = &mut self.s[ch];
                let mut f = pole(&mut s[0], d, v);
                if c[3] > 0.0 {
                    f -= pole(&mut s[1], f, c[3]);
                }
                if ty < 38 {
                    let y = x + k * f;
                    self.put(ch, y);
                    y * (1.0 - 0.55 * k)
                } else {
                    let y = x - 0.9 * k * f;
                    self.put(ch, y);
                    0.6 * (x + f)
                }
            }
            41..=43 => {
                let s = &mut self.s[ch];
                let mut y = x - k * s[13];
                for p in &mut s[0..6] {
                    y = 2.0 * pole(p, y, g) - y;
                }
                let mut f = pole(&mut s[7], y, v);
                if c[3] > 0.0 {
                    f -= pole(&mut s[8], f, c[3]);
                }
                s[13] = tanh(f);
                0.6 * (x + y)
            }
            44 => x + (k - 1.0) * pole(&mut self.s[ch][0], x, g),
            47 => x + (k - 1.0) * (x - pole(&mut self.s[ch][0], x, g)),
            45 | 46 | 48 => eq_tick(&mut self.s[ch][0..2], x, &[c[0], c[1], c[2], c[3], c[4]]),
            49 | 50 => {
                if ch == 0 {
                    self.ph[0] = (self.ph[0] + g).fract();
                    self.ph[1] = (self.ph[1] + c[3]).fract();
                }
                let i = x + k * self.s[ch][0];
                let m = sin1(self.ph[0]);
                let y = if ty == 49 { i * lerp(m, tanh(m * 6.0), v) } else { i * 0.5 * (m + sin1(self.ph[1] + 0.25)) };
                self.s[ch][0] = tanh(y);
                y
            }
            51 | 52 => {
                let s = &mut self.s[ch];
                s[1] += g * (1.0 + v * 0.9 * s[3]);
                if s[1] >= 1.0 {
                    s[1] = s[1].fract();
                    s[2] = x;
                    // Var: irregular clock
                    s[3] = (s[3] * 1.93 + 0.37).rem_euclid(2.0) - 1.0;
                }
                s[0] += (s[2] - s[0]) * (1.0 - 0.97 * k_res(k));
                if ty == 51 {
                    s[0]
                } else {
                    x - s[0]
                }
            }
            53 => {
                let d = 0.4 * (self.tap(ch, (g - 1.0).max(1.0)) + self.tap(ch, (g * 0.7491).max(1.0)));
                let e = 0.4 * (self.tap(ch + 2, (g * 0.841).max(1.0)) + self.tap(ch + 2, (g * 0.6299).max(1.0)));
                let s = &mut self.s[ch];
                let (d, e) = (pole(&mut s[0], d, v), pole(&mut s[1], e, v));
                self.put(ch, x + k * d * 1.2);
                self.put(ch + 2, x + k * e * 1.2);
                0.5 * x + d + e
            }
            54 => {
                let a = 0.35 + 0.55 * k;
                let mut y = x;
                for (l, r) in [(ch, 1.0), (ch + 2, 0.618)] {
                    let d = self.tap(l, (g * r - 1.0).max(1.0));
                    let d = pole(&mut self.s[ch][l], d, v);
                    let u = y - a * d;
                    self.put(l, u);
                    y = a * u + d;
                }
                y
            }
            55 => {
                // two cross-coupled lines per side with an allpass each
                let a = self.tap(ch, (g - 1.0).max(1.0));
                let b = self.tap(3 - ch, (g * 0.7319).max(1.0));
                let s = &mut self.s[ch];
                let (a, b) = (pole(&mut s[0], a, v), pole(&mut s[1], b, v));
                let u = x + k * FRAC_1_SQRT_2 * (a + b);
                let w = x + k * FRAC_1_SQRT_2 * (a - b);
                self.put(ch, u);
                self.put(ch + 2, w);
                0.25 * x + 0.7 * (a + b)
            }
            56 => {
                // two-pole with diodes in the resonance path
                let s = &mut self.s[ch];
                let o = svf(&mut s[0..2], x, g, k);
                let h = 1.0 + 5.0 * v;
                s[0] = lerp(s[0], tanh(s[0] * h) / h.sqrt(), 0.25 + 0.5 * v);
                o.0 + v * 0.3 * tanh(o.1 * 2.0)
            }
            57 => {
                let s = &mut self.s[ch];
                let a = svf(&mut s[0..2], x, g, k).0;
                let b = svf(&mut s[2..4], a, g, 1.4).0;
                lerp(b, a, v)
            }
            58 => {
                let s = &mut self.s[ch];
                let a = svf(&mut s[0..2], x, g, k).0;
                let b = svf(&mut s[2..4], a, g, 1.4).0;
                b + (v * 0.9 + 0.1) * pole(&mut s[5], x, c[3])
            }
            59..=61 => {
                let s = &mut self.s[ch];
                let q = c[3];
                let a = svf(&mut s[0..2], x, c[0], q).1;
                let b = svf(&mut s[2..4], x, c[1], q * 0.8).1;
                let d = svf(&mut s[4..6], x, c[2], q * 0.7).1;
                (a + 0.75 * b + 0.45 * d) * (q + 0.12) * 2.2
            }
            62 => {
                let o = svf(&mut self.s[ch][0..2], x, g, k);
                x - k * o.1
            }
            63..=66 => {
                let d = self.tap(ch, (v - 1.0).max(1.0));
                let neg = ty >= 65;
                let s = &mut self.s[ch];
                let i = if neg { x - c[3] * 1.2 * tanh(d * 3.0) * 0.7 } else { x + c[3] * tanh(d * 2.0) * 0.8 };
                let o = svf(&mut s[0..2], i, g, k);
                let y = if ty & 1 == 1 { o.0 } else { o.1 * k };
                self.put(ch, y);
                y * 0.8
            }
            67 | 68 => {
                let s = &mut self.s[ch];
                // the band-pass feeds back through a hard clipper
                let fb = (s[6] * 6.0).clamp(-1.0, 1.0) * v * 1.6;
                let o = svf(&mut s[0..2], x + fb, g, k.max(0.12));
                s[6] = o.1.clamp(-4.0, 4.0);
                tanh(if ty == 67 { o.0 } else { o.1 * k.max(0.4) })
            }
            69 => {
                let s = &mut self.s[ch];
                let z = lerp(tanh(x * 6.0), sin1(x * (0.3 + 2.2 * v)), v);
                svf(&mut s[0..2], z * 0.7, g, k).0
            }
            70 => {
                let s = &mut self.s[ch];
                let a = svf(&mut s[0..2], x, g, k).0;
                let y = svf(&mut s[2..4], a, c[3], k).2;
                y + v * 0.8 * (tanh(y * 2.5) - y)
            }
            71 => {
                let s = &mut self.s[ch];
                let mut y = x - k * s[13];
                let mut out = 0.0;
                let n = v as usize;
                for (i, p) in s[0..12].iter_mut().enumerate() {
                    y = 2.0 * pole(p, y, g) - y;
                    if i + 1 == n {
                        out += y * (1.0 - v.fract());
                    } else if i == n {
                        out += y * v.fract();
                    }
                }
                s[13] = tanh(out);
                0.5 * x + 0.5 * out
            }
            72 | 74 | 75 => {
                let st = [1, 0, 2, 3][ty - 72];
                let s = &mut self.s[ch];
                let y = Self::ladder(s, x, g, k, st, v)[4];
                if ty == 75 {
                    y * (1.0 + 1.5 * v)
                } else {
                    lerp(y, pole(&mut s[6], y, c[4] * 0.4), v)
                }
            }
            73 => {
                // three-pole, high-passed resonance path
                let s = &mut self.s[ch];
                let z = s[5];
                let fb = z - pole(&mut s[4], z, c[3]);
                let u = tanh(x * (1.0 + 0.12 * k) - k * 0.95 * fb);
                let mut z = u;
                for p in &mut s[0..3] {
                    z = pole(p, z, g);
                }
                s[5] = z;
                lerp(z, pole(&mut s[6], z, c[4] * 0.4), v)
            }
            76 => {
                let a = self.tap(ch, (g - 1.0).max(1.0));
                let b = self.tap(ch + 2, (c[4] - 1.0).max(1.0));
                self.put(ch, x + k * a);
                self.put(ch + 2, x + k * b);
                (x + 0.5 * k * (a + b)) * (1.0 - 0.4 * k)
            }
            77 => {
                let y = Self::ladder(&mut self.s[ch], x, g, k, 0, 0.0);
                let lp = y[4];
                let bp = 4.0 * (y[2] - 2.0 * y[3] + y[4]);
                let hp = y[0] - 4.0 * y[1] + 6.0 * y[2] - 4.0 * y[3] + y[4];
                if v < 0.5 {
                    lerp(lp, bp, v * 2.0)
                } else {
                    lerp(bp, hp, v * 2.0 - 1.0)
                }
            }
            _ => {
                let y = Self::ladder(&mut self.s[ch], x, g, k, 0, 0.0);
                let z = 2.6 * (y[2] - y[3]);
                z + v * 0.8 * (tanh(z * 2.5) - z)
            }
        }
    }
}
#[inline]
fn k_res(res: f32) -> f32 {
    res.clamp(0.0, 1.0).sqrt()
}

/// Magnitude response in dB at `out.len()` log-spaced points, 20 Hz–20 kHz,
/// from a small impulse through a scratch filter.
#[allow(clippy::too_many_arguments)]
pub fn response(f: &mut Filter, ty: usize, hz: f32, res: f32, drv: f32, var: f32, mix: f32, sr: f32, fft: &Fft, re: &mut [f32], im: &mut [f32], out: &mut [f32]) {
    const N: usize = FFT_MAX;
    const A: f32 = 0.05;
    f.ty = ty.min(FILTER_COUNT - 1);
    f.clear();
    f.set(ty, hz, res, drv, var, mix, sr, 1);
    let (re, im) = (&mut re[..N], &mut im[..N]);
    re.fill(0.0);
    im.fill(0.0);
    re[0] = A;
    f.process(re, im);
    im.fill(0.0);
    // taper so a ringing filter does not leak across the plot
    for (i, x) in re.iter_mut().enumerate().skip(N / 2) {
        *x *= 0.5 + 0.5 * sin1((i as f32 / N as f32 - 0.5) + 0.25);
    }
    fft.run(re, im, false);
    let n = out.len();
    for (i, o) in out.iter_mut().enumerate() {
        let h = 20.0 * 1000f32.powf(i as f32 / (n - 1) as f32);
        let b = (h / sr * N as f32).clamp(0.5, (N / 2 - 2) as f32);
        if matches!(ty, 51 | 52) {
            // a sampled signal has no impulse response: show the hold's droop
            let x = std::f32::consts::PI * h / (2.0 * hz);
            *o = if ty == 51 { (20.0 * (x.sin() / x).abs().max(1e-4).log10()).max(-80.0) } else { 0.0 };
            continue;
        }
        let k = b as usize;
        let m = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        *o = (20.0 * (lerp(m(k), m(k + 1), b - k as f32) / A).max(1e-6).log10()).clamp(-120.0, 60.0);
    }
}

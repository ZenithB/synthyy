//! Small DSP helpers shared by the Velcro modules.
use super::params::PARAMS;
use std::f32::consts::{PI, TAU};

/// Longest control segment at the output rate; voices may run at 2x.
pub const SEG: usize = 32;
pub const VSEG: usize = SEG * 2;

pub struct Rng(pub u32);
impl Rng {
    #[inline]
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..1
    #[inline]
    pub fn uni(&mut self) -> f32 {
        (self.next() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// −1..1
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.uni() * 2.0 - 1.0
    }
}

pub fn hash01(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
#[inline]
pub fn exp2(x: f32) -> f32 {
    x.exp2()
}
#[inline]
pub fn db(x: f32) -> f32 {
    exp2(x * 0.166_096_4)
}
/// a·(b/a)^n
#[inline]
pub fn logmap(a: f32, b: f32, n: f32) -> f32 {
    a * (b / a).powf(n)
}
#[inline]
pub fn tanh(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let q = x * x;
    x * (27.0 + q) / (27.0 + 9.0 * q)
}
/// sin(2πx), any x; error < 2e-4.
#[inline]
pub fn sin1(x: f32) -> f32 {
    let x = x - x.floor();
    let t = if x < 0.25 {
        x
    } else if x < 0.75 {
        0.5 - x
    } else {
        x - 1.0
    };
    let a = t * TAU;
    let q = a * a;
    a * (1.0 - q * (0.166_666_57 - q * (0.008_332_9 - q * 0.000_195_2)))
}
/// Trapezoidal integrator gain for a cutoff, kept below Nyquist.
#[inline]
pub fn tpt(hz: f32, sr: f32) -> f32 {
    (PI * (hz / sr).clamp(1e-5, 0.49)).tan()
}
/// 0..1 → 0..1 segment curve: c > 0 moves fast first, c < 0 slow first.
#[inline]
pub fn curve(x: f32, c: f32) -> f32 {
    if c.abs() < 0.01 {
        return x;
    }
    let k = c * 7.0;
    (1.0 - (-k * x).exp()) / (1.0 - (-k).exp())
}
/// NaN/inf → 0.
#[inline]
pub fn fin(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

pub fn to_norm(i: usize, v: f32) -> f32 {
    let s = &PARAMS[i];
    if s.flags & 1 != 0 && s.min > 0.0 {
        (v.max(s.min) / s.min).ln() / (s.max / s.min).ln()
    } else {
        (v - s.min) / (s.max - s.min)
    }
}
pub fn from_norm(i: usize, n: f32) -> f32 {
    let s = &PARAMS[i];
    let n = n.clamp(0.0, 1.0);
    let v = if s.flags & 1 != 0 && s.min > 0.0 { s.min * (s.max / s.min).powf(n) } else { s.min + (s.max - s.min) * n };
    if s.flags & 2 != 0 {
        v.round()
    } else {
        v
    }
}

/// "x,y,c;…" → sorted-as-given points.
pub fn parse_rows(s: &str) -> impl Iterator<Item = [f32; 6]> + '_ {
    s.split(';').filter(|r| !r.trim().is_empty()).map(|r| {
        let mut o = [f32::NAN; 6];
        for (d, t) in o.iter_mut().zip(r.split(',')) {
            *d = t.trim().parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(f32::NAN);
        }
        o
    })
}
pub const LUT: usize = 512;
/// Drawn graph → LUT+1 values (0..1). None when there are no usable points.
pub fn graph(s: &str) -> Option<Vec<f32>> {
    let mut pts: Vec<[f32; 3]> = parse_rows(s)
        .filter(|r| r[0].is_finite() && r[1].is_finite())
        .map(|r| [r[0].clamp(0.0, 1.0), r[1].clamp(0.0, 1.0), if r[2].is_finite() { r[2].clamp(-1.0, 1.0) } else { 0.0 }])
        .collect();
    if pts.is_empty() {
        return None;
    }
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out = Vec::with_capacity(LUT + 1);
    let mut k = 0;
    for i in 0..=LUT {
        let x = i as f32 / LUT as f32;
        while k + 1 < pts.len() && pts[k + 1][0] <= x {
            k += 1;
        }
        let a = pts[k];
        out.push(match pts.get(k + 1) {
            Some(b) if x >= a[0] => a[1] + (b[1] - a[1]) * curve((x - a[0]) / (b[0] - a[0]).max(1e-6), a[2]),
            _ => a[1],
        });
    }
    Some(out)
}
/// 2-D path (points in order, equal speed) → x and y tables.
pub fn path(s: &str) -> Option<(Vec<f32>, Vec<f32>)> {
    let p: Vec<[f32; 6]> = parse_rows(s).filter(|r| r[0].is_finite() && r[1].is_finite()).collect();
    if p.len() < 2 {
        return None;
    }
    let mut len = vec![0.0f32];
    for w in p.windows(2) {
        len.push(len.last().unwrap() + ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt().max(1e-5));
    }
    let tot = *len.last().unwrap();
    let (mut xs, mut ys) = (vec![], vec![]);
    let mut k = 0;
    for i in 0..=LUT {
        let d = tot * i as f32 / LUT as f32;
        while k + 2 < len.len() && len[k + 1] <= d {
            k += 1;
        }
        let t = ((d - len[k]) / (len[k + 1] - len[k])).clamp(0.0, 1.0);
        let t = curve(t, if p[k][2].is_finite() { p[k][2].clamp(-1.0, 1.0) } else { 0.0 });
        xs.push(lerp(p[k][0], p[k + 1][0], t).clamp(0.0, 1.0));
        ys.push(lerp(p[k][1], p[k + 1][1], t).clamp(0.0, 1.0));
    }
    Some((xs, ys))
}
#[inline]
pub fn lut(t: &[f32], x: f32) -> f32 {
    let p = x.clamp(0.0, 1.0) * LUT as f32;
    let i = (p as usize).min(LUT - 1);
    lerp(t[i], t[i + 1], p - i as f32)
}

/// Radix-2 complex FFT, sizes 2..=2048 (unnormalised both ways).
pub struct Fft {
    tw: Vec<(f32, f32)>,
}
pub const FFT_MAX: usize = 2048;
impl Fft {
    pub fn new() -> Self {
        let tw = (0..FFT_MAX / 2)
            .map(|i| {
                let a = -core::f64::consts::TAU * i as f64 / FFT_MAX as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        Self { tw }
    }
    pub fn run(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        let n = re.len();
        let im = &mut im[..n];
        let bits = n.trailing_zeros();
        for i in 1..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sg = if inverse { -1.0 } else { 1.0 };
        let mut h = 1;
        while h < n {
            let st = FFT_MAX / (2 * h);
            for (br, bi) in re.chunks_exact_mut(2 * h).zip(im.chunks_exact_mut(2 * h)) {
                let (ar, cr) = br.split_at_mut(h);
                let (ai, ci) = bi.split_at_mut(h);
                for k in 0..h {
                    let (wr, wi) = self.tw[k * st];
                    let wi = wi * sg;
                    let (x, y) = (cr[k] * wr - ci[k] * wi, cr[k] * wi + ci[k] * wr);
                    cr[k] = ar[k] - x;
                    ci[k] = ai[k] - y;
                    ar[k] += x;
                    ai[k] += y;
                }
            }
            h *= 2;
        }
    }
}

/// Polyphase allpass half-band pair: 2x up/down for one channel.
#[derive(Clone, Copy, Default)]
pub struct Half {
    s: [[f32; 2]; 4],
}
const HA: [f32; 2] = [0.079_866_43, 0.545_353_65];
const HB: [f32; 2] = [0.283_829_34, 0.834_411_9];
impl Half {
    #[inline]
    fn ap(s: &mut [f32; 2], a: f32, x: f32) -> f32 {
        let y = s[0] + a * (x - s[1]);
        s[0] = x;
        s[1] = y;
        y
    }
    #[inline]
    pub fn down(&mut self, a: f32, b: f32) -> f32 {
        let p = Self::ap(&mut self.s[0], HA[0], b);
        let p = Self::ap(&mut self.s[1], HA[1], p);
        let q = Self::ap(&mut self.s[2], HB[0], a);
        let q = Self::ap(&mut self.s[3], HB[1], q);
        0.5 * (p + q)
    }
    #[inline]
    pub fn up(&mut self, x: f32) -> (f32, f32) {
        let p = Self::ap(&mut self.s[0], HA[0], x);
        let p = Self::ap(&mut self.s[1], HA[1], p);
        let q = Self::ap(&mut self.s[2], HB[0], x);
        let q = Self::ap(&mut self.s[3], HB[1], q);
        (p, q)
    }
}

/// Trapezoidal state-variable filter step → (lp, bp, hp).
#[inline]
pub fn svf(s: &mut [f32], x: f32, g: f32, k: f32) -> (f32, f32, f32) {
    let a1 = 1.0 / (1.0 + g * (g + k));
    let v3 = x - s[1];
    let v1 = a1 * (s[0] + g * v3);
    let v2 = s[1] + g * v1;
    s[0] = (2.0 * v1 - s[0]).clamp(-8.0, 8.0);
    s[1] = (2.0 * v2 - s[1]).clamp(-8.0, 8.0);
    (v2, v1, x - k * v1 - v2)
}
/// One-pole TPT step → lp (hp = x − lp).
#[inline]
pub fn pole(s: &mut f32, x: f32, g1: f32) -> f32 {
    let v = (x - *s) * g1;
    let y = v + *s;
    *s = y + v;
    y
}
/// SVF shelf/bell coefficients: (g, k, m0, m1, m2). kind 0 low, 1 bell, 2 high.
pub fn eq_coef(kind: u8, hz: f32, sr: f32, gain_db: f32, q: f32) -> [f32; 5] {
    let a = db(gain_db * 0.5);
    let g = tpt(hz, sr);
    match kind {
        0 => [g / a.sqrt(), 1.0 / q, 1.0, (a - 1.0) / q, a * a - 1.0],
        1 => [g, 1.0 / (q * a), 1.0, (a * a - 1.0) / (q * a), 0.0],
        _ => [g * a.sqrt(), 1.0 / q, a * a, (1.0 - a) * a / q, 1.0 - a * a],
    }
}
#[inline]
pub fn eq_tick(s: &mut [f32], x: f32, c: &[f32; 5]) -> f32 {
    let (lp, bp, _) = svf(s, x, c[0], c[1]);
    c[2] * x + c[3] * bp + c[4] * lp
}

/// Cubic Hermite.
#[inline(always)]
pub fn herm(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);
    ((c3 * t + c2) * t + c1) * t + b
}

/// Waveshaper bank shared by the osc warps and the Distortion effect.
/// 0 Tube 1 Soft Clip 2 Hard Clip 3 Diode 1 4 Diode 2 5 Linear Fold 6 Sine Fold
/// 7 Zero-Square 8 Asym Shape 9 Rectify 10 Sine Shaper 11 Stomp Box 12 Tape 13 Soft Sat
/// `x` is already driven by `g`; returns about ±1.
#[inline]
pub fn shape(kind: usize, x: f32, g: f32) -> f32 {
    match kind {
        0 => {
            // tube: soft knee, earlier on the negative side
            let y = x + 0.2 * x.abs().min(4.0);
            tanh(y) - 0.08 * tanh(x * x * 0.2)
        }
        1 => {
            let c = x.clamp(-1.5, 1.5);
            c - c * c * c * (4.0 / 27.0)
        }
        2 => x.clamp(-1.0, 1.0),
        3 => {
            if x > 0.0 {
                1.0 - 1.0 / (1.0 + x + x * x)
            } else {
                0.25 * tanh(x)
            }
        }
        4 => x / (1.0 + x.abs()) + 0.3 * tanh(x * x).min(1.0) * if x > 0.0 { -1.0 } else { 0.0 },
        5 => {
            let p = x * 0.25 + 0.25;
            let p = p - p.floor();
            1.0 - 4.0 * (p - 0.5).abs()
        }
        6 => sin1(x * 0.25),
        7 => {
            // push the wave towards a square through its zero crossings
            let a = x.abs() / g.max(1e-3);
            x.signum() * a.min(4.0).powf(1.0 / g.max(1.0)).min(1.5)
        }
        8 => {
            if x > 0.0 {
                tanh(x * 0.6)
            } else {
                tanh(x * 2.0) * 0.7
            }
        }
        9 => (x.abs() * 2.0 / g.max(1e-3) - 0.6).clamp(-1.0, 1.0),
        10 => sin1(tanh(x) * 0.75),
        11 => {
            let y = tanh(x * 3.0);
            let z = y + 0.25 * y * y;
            z.clamp(-0.9, 0.85)
        }
        12 => {
            let y = x / (1.0 + 0.28 * x * x).sqrt();
            tanh(y * 0.8) * 1.15
        }
        _ => x / (1.0 + x.abs()),
    }
}

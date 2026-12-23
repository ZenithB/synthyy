//! Sample storage (octave-decimated copies), STFT analysis, and the grain and
//! spectral players. The per-unison sample playhead lives in `osc`.
use super::params::*;
use super::util::*;
use crate::sample::SampleBuf;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub struct Smp {
    pub buf: Arc<SampleBuf>,
    /// Half-rate copies for playing far above the root without aliasing.
    dec: Vec<(Vec<f32>, Vec<f32>)>,
}
fn halve(x: &[f32]) -> Vec<f32> {
    // 23-tap Blackman half-band; odd taps only
    let taps: [f32; 6] = core::array::from_fn(|j| {
        let n = (2 * j + 1) as f32;
        let w = 0.42 + 0.5 * (PI * n / 12.0).cos() + 0.08 * (TAU * n / 12.0).cos();
        (PI * n * 0.5).sin() / (PI * n) * w
    });
    let n = x.len();
    let g = |i: isize| if i >= 0 && (i as usize) < n { x[i as usize] } else { 0.0 };
    (0..n / 2)
        .map(|k| {
            let c = 2 * k;
            let mut s = 0.5 * x[c];
            if c >= 11 && c + 11 < n {
                for (j, t) in taps.iter().enumerate() {
                    s += t * (x[c - 2 * j - 1] + x[c + 2 * j + 1]);
                }
            } else {
                for (j, t) in taps.iter().enumerate() {
                    let d = 2 * j as isize + 1;
                    s += t * (g(c as isize - d) + g(c as isize + d));
                }
            }
            s
        })
        .collect()
}
impl Smp {
    pub fn new(buf: Arc<SampleBuf>) -> Self {
        let mut dec: Vec<(Vec<f32>, Vec<f32>)> = vec![];
        for _ in 0..3 {
            let (l, r) = dec.last().map_or((&buf.l[..], &buf.r[..]), |d| (&d.0[..], &d.1[..]));
            if l.len() < 512 {
                break;
            }
            let d = (halve(l), if r.is_empty() { vec![] } else { halve(r) });
            dec.push(d);
        }
        Self { buf, dec }
    }
    #[inline]
    pub fn len(&self) -> usize {
        self.buf.l.len()
    }
    /// Decimation level for a playback rate.
    #[inline]
    pub fn level(&self, rate: f32) -> usize {
        let r = rate.abs();
        (usize::from(r > 1.35) + usize::from(r > 2.7) + usize::from(r > 5.4)).min(self.dec.len())
    }
    /// Cubic read at source frame `pos`; silence outside.
    #[inline]
    pub fn read(&self, lv: usize, pos: f64) -> (f32, f32) {
        let (l, r, p) = if lv == 0 {
            (&self.buf.l[..], &self.buf.r[..], pos)
        } else {
            let d = &self.dec[lv - 1];
            (&d.0[..], &d.1[..], pos / (1u32 << lv) as f64)
        };
        if !(p >= 0.0 && p < l.len() as f64) {
            return (0.0, 0.0);
        }
        let i = p as usize;
        let f = (p - i as f64) as f32;
        let q = |x: &[f32]| {
            let last = x.len() - 1;
            if i >= 1 && i + 2 <= last {
                herm(x[i - 1], x[i], x[i + 1], x[i + 2], f)
            } else {
                herm(x[i.saturating_sub(1)], x[i], x[(i + 1).min(last)], x[(i + 2).min(last)], f)
            }
        };
        let a = q(l);
        (fin(a), if r.len() == l.len() { fin(q(r)) } else { fin(a) })
    }
}

/// Play region in source frames, from the osc params.
#[derive(Clone, Copy, Default)]
pub struct Region {
    pub st: f64,
    pub en: f64,
    pub ls: f64,
    pub le: f64,
}
pub fn region(p: &[f32], n: usize) -> Region {
    let n = n as f64;
    let st = (p[O_ST] as f64 * n).min(n - 1.0).max(0.0);
    let en = (p[O_EN] as f64 * n).clamp(st + 1.0, n.max(st + 1.0));
    let ls = (p[O_LS] as f64 * n).clamp(st, en - 1.0);
    let le = (p[O_LE] as f64 * n).clamp(ls + 1.0, en);
    let sh = if p[O_LOOP] as i32 == 5 { p[O_SPOS] as f64 * (en - le) } else { 0.0 };
    Region { st, en, ls: ls + sh, le: le + sh }
}

/// Scan playhead shared by Granular and Spectral.
#[derive(Clone, Copy, Default)]
pub struct Head {
    pub pos: f64,
    pub dir: f64,
    pub done: bool,
}
impl Head {
    pub fn start(p: &[f32], g: &Region) -> Self {
        let back = p[O_LOOP] as i32 == 2 || (p[O_LOOP] as i32 == 0 && p[O_SCAN] < 0.0);
        Self { pos: if back { g.en - 1.0 } else { g.st }, dir: if p[O_LOOP] as i32 == 2 { -1.0 } else { 1.0 }, done: false }
    }
    pub fn advance(&mut self, p: &[f32], g: &Region, frames: f64, released: bool) {
        let mode = p[O_LOOP] as i32;
        let d = frames * self.dir;
        self.pos += d;
        if mode == 0 || (mode == 4 && released) {
            if self.pos >= g.en || self.pos < g.st {
                self.pos = self.pos.clamp(g.st, g.en - 1.0);
                self.done = true;
            }
            return;
        }
        let len = g.le - g.ls;
        if (d > 0.0 && self.pos >= g.le) || (d < 0.0 && self.pos < g.ls) {
            if mode == 3 {
                self.dir = -self.dir;
                self.pos = self.pos.clamp(g.ls, g.le - 1e-3);
            } else {
                self.pos = g.ls + (self.pos - g.ls).rem_euclid(len);
            }
        }
    }
    /// Playhead with the Scan Position offset, wrapped into start..end.
    pub fn at(&self, p: &[f32], g: &Region) -> f64 {
        if p[O_LOOP] as i32 == 5 {
            return self.pos.clamp(g.st, g.en - 1.0);
        }
        g.st + (self.pos - g.st + p[O_SPOS] as f64 * (g.en - g.st)).rem_euclid(g.en - g.st)
    }
}

// ---------------- granular ----------------

#[derive(Clone, Copy, Default)]
pub struct Grain {
    pos: f64,
    step: f64,
    age: f32,
    len: f32,
    gl: f32,
    gr: f32,
    fade: f32,
    lv: u8,
}
pub const GRAINS: usize = 32;
pub struct Granular {
    g: [Grain; GRAINS],
    n: usize,
    wait: f32,
    pub head: Head,
    norm: f32,
}
impl Granular {
    pub fn new() -> Self {
        Self { g: [Grain::default(); GRAINS], n: 0, wait: 0.0, head: Head::default(), norm: 1.0 }
    }
    pub fn start(&mut self, p: &[f32], n: usize) {
        self.n = 0;
        self.wait = 0.0;
        self.norm = 0.0;
        self.head = Head::start(p, &region(p, n));
    }
    /// `rate`: source frames per output sample at the note's pitch. `uni(i)`
    /// gives a unison voice's (ratio, gain L, gain R).
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, s: &Smp, p: &[f32], rate: f32, sr: f32, fm: &[f32], released: bool, uni: &[(f32, f32, f32)], rng: &mut Rng, l: &mut [f32], r: &mut [f32]) {
        let reg = region(p, s.len());
        let glen = (p[O_GLEN] * sr).max(16.0);
        let gap = sr / p[O_GDEN].max(0.5);
        let target = 1.0 / (glen / gap).max(1.0).sqrt();
        if self.norm == 0.0 {
            self.norm = target;
        }
        for i in 0..l.len() {
            self.wait -= 1.0;
            if self.wait <= 0.0 {
                self.wait += gap;
                if self.n < GRAINS && !self.head.done {
                    let u = uni[(rng.next() as usize) % uni.len()];
                    let pan = rng.bi() * p[O_GRN];
                    let st = rate * u.0 * exp2(rng.bi() * p[O_GRT] / 12.0);
                    let span = reg.en - reg.st;
                    let mut pos = self.head.at(p, &reg) + rng.bi() as f64 * p[O_GRP] as f64 * span * 0.5;
                    pos = reg.st + (pos - reg.st).rem_euclid(span);
                    let mut step = st as f64;
                    if rng.uni() < p[O_GRV] {
                        pos += step * glen as f64;
                        step = -step;
                    }
                    self.g[self.n] = Grain {
                        pos,
                        step,
                        age: 0.0,
                        len: glen,
                        gl: u.1 * (1.0 - pan.max(0.0)),
                        gr: u.2 * (1.0 + pan.min(0.0)),
                        fade: 1.0 / (glen * (0.02 + 0.48 * p[O_GWIN])).max(8.0),
                        lv: s.level(st) as u8,
                    };
                    self.n += 1;
                }
            }
            self.norm += (target - self.norm) * 0.001;
            let (mut a, mut b) = (0.0, 0.0);
            let mut j = 0;
            while j < self.n {
                let g = &mut self.g[j];
                let w = (g.age.min(g.len - g.age) * g.fade).clamp(0.0, 1.0);
                let w = w * w * (3.0 - 2.0 * w);
                let (x, y) = s.read(g.lv as usize, g.pos);
                a += x * w * g.gl;
                b += y * w * g.gr;
                g.pos += g.step * fm[i] as f64;
                g.age += 1.0;
                if g.age >= g.len {
                    self.n -= 1;
                    self.g[j] = self.g[self.n];
                } else {
                    j += 1;
                }
            }
            l[i] += a * self.norm;
            r[i] += b * self.norm;
        }
        let f = p[O_SCAN] as f64 * s.buf.sample_rate as f64 / sr as f64 * l.len() as f64;
        self.head.advance(p, &reg, f, released);
    }
}

// ---------------- spectral ----------------

pub const SN: usize = 2048;
pub const SBINS: usize = SN / 2;
pub const SHOP: usize = 512;
const AFRAMES: usize = 512;
/// Phase advance between the two windows of one analysis frame.
const DLT: usize = 128;

/// Mono STFT of a sample: magnitude and true frequency (in bins) per frame.
pub struct Analysis {
    pub mag: Vec<f32>,
    pub frq: Vec<f32>,
    pub frames: usize,
    pub hop: f64,
    pub done: usize,
}
impl Analysis {
    pub fn new() -> Self {
        Self { mag: vec![], frq: vec![], frames: 0, hop: 1.0, done: 0 }
    }
    pub fn alloc(&mut self, n: usize) {
        self.frames = (n / SHOP + 1).min(AFRAMES);
        self.hop = n as f64 / self.frames as f64;
        self.done = 0;
        self.mag = vec![0.0; self.frames * SBINS];
        self.frq = vec![0.0; self.frames * SBINS];
    }
    /// Analyse the next frame. True when everything is ready.
    pub fn step(&mut self, s: &Smp, fft: &Fft, re: &mut [f32], im: &mut [f32]) -> bool {
        if self.done >= self.frames {
            return true;
        }
        let k = self.done;
        let (l, r) = (&s.buf.l, &s.buf.r);
        let at = |i: isize| {
            if i < 0 || i as usize >= l.len() {
                0.0
            } else if r.len() == l.len() {
                0.5 * (l[i as usize] + r[i as usize])
            } else {
                l[i as usize]
            }
        };
        let c = (k as f64 * self.hop) as isize - (SN / 2) as isize;
        for i in 0..SN {
            let w = 0.5 - 0.5 * (TAU * i as f32 / SN as f32).cos();
            re[i] = fin(at(c + i as isize)) * w;
            im[i] = fin(at(c + i as isize + DLT as isize)) * w;
        }
        fft.run(&mut re[..SN], &mut im[..SN], false);
        for b in 1..SBINS {
            let (a, d) = (b, SN - b);
            // split the two real transforms
            let (xr, xi) = (0.5 * (re[a] + re[d]), 0.5 * (im[a] - im[d]));
            let (yr, yi) = (0.5 * (im[a] + im[d]), 0.5 * (re[d] - re[a]));
            let dph = (yi * xr - yr * xi).atan2(yr * xr + yi * xi);
            let e = dph / TAU - b as f32 * DLT as f32 / SN as f32;
            let e = e - e.round();
            self.mag[k * SBINS + b] = fin((xr * xr + xi * xi).sqrt()) * (1.0 / SN as f32);
            self.frq[k * SBINS + b] = fin(b as f32 + (e * SN as f32 / DLT as f32).clamp(-3.0, 3.0));
        }
        self.done += 1;
        self.done >= self.frames
    }
}

pub struct SpecWork {
    pub re: Vec<f32>,
    pub im: Vec<f32>,
    tmp: Vec<f32>,
}
impl SpecWork {
    pub fn new() -> Self {
        Self { re: vec![0.0; SN], im: vec![0.0; SN], tmp: vec![0.0; SBINS] }
    }
}
pub struct Spectral {
    ring: Vec<f32>, // L then R, SN each
    acc: Vec<f32>,  // phase (cycles) per output bin, L then R
    smooth: Vec<f32>,
    rd: usize,
    left: usize,
    pub head: Head,
    fresh: bool,
}
impl Spectral {
    pub fn new() -> Self {
        Self { ring: vec![0.0; SN * 2], acc: vec![0.0; SBINS * 2], smooth: vec![0.0; SBINS], rd: 0, left: 0, head: Head::default(), fresh: true }
    }
    pub fn start(&mut self, p: &[f32], n: usize) {
        self.ring.fill(0.0);
        self.acc.fill(0.0);
        self.smooth.fill(0.0);
        self.rd = 0;
        self.left = 0;
        self.fresh = true;
        self.head = Head::start(p, &region(p, n));
    }
    #[allow(clippy::too_many_arguments)]
    fn hop(&mut self, a: &Analysis, s: &Smp, p: &[f32], ratio: [f32; 2], sr: f32, rng: &mut Rng, fft: &Fft, w: &mut SpecWork) {
        let reg = region(p, s.len());
        let blur = p[O_SBLR];
        let mut f = (self.head.at(p, &reg) / a.hop) as f32 + rng.bi() * blur * blur * 24.0;
        f = f.clamp(0.0, (a.frames - 1) as f32);
        let (k, t) = (f as usize, f.fract());
        let k2 = (k + 1).min(a.frames - 1);
        let (m0, m1) = (&a.mag[k * SBINS..][..SBINS], &a.mag[k2 * SBINS..][..SBINS]);
        let fr = &a.frq[if t < 0.5 { k } else { k2 } * SBINS..][..SBINS];
        let keep = if self.fresh { 0.0 } else { blur.sqrt() * 0.96 };
        for b in 0..SBINS {
            self.smooth[b] = lerp(lerp(m0[b], m1[b], t), self.smooth[b], keep);
        }
        w.re.fill(0.0);
        w.im.fill(0.0);
        let bin = sr / SN as f32;
        let lo = (20.0 * 1000f32.powf(p[O_SLO]) / bin) as i32;
        let hi = if p[O_SHI] >= 0.999 { SBINS as i32 - 1 } else { (20.0 * 1000f32.powf(p[O_SHI]) / bin) as i32 };
        let mono = ratio[0] == ratio[1];
        for ch in 0..if mono { 1 } else { 2 } {
            let r = ratio[ch] * s.buf.sample_rate / sr;
            let acc = &mut self.acc[ch * SBINS..][..SBINS];
            w.tmp.copy_from_slice(acc);
            let m = &self.smooth;
            let mut start = 1usize; // first bin of the current peak's region
            let mut b = 1usize;
            while b + 1 < SBINS {
                if !(m[b] >= m[b - 1] && m[b] > m[b + 1]) {
                    b += 1;
                    continue;
                }
                // region runs to the valley before the next peak
                let mut e = b + 1;
                while e + 1 < SBINS && m[e + 1] <= m[e] {
                    e += 1;
                }
                let g = fr[b] * r;
                let o = g.round() as i32;
                if m[b] > 1e-6 && o >= 1 && o < SBINS as i32 {
                    let mut ph = w.tmp[o as usize] + g * SHOP as f32 / SN as f32 + rng.bi() * blur * 0.35;
                    ph -= ph.floor();
                    let (sn, cs) = (sin1(ph), sin1(ph + 0.25));
                    for j in start..=e {
                        let q = o + j as i32 - b as i32;
                        if q < 1 || q >= SBINS as i32 {
                            continue;
                        }
                        acc[q as usize] = ph;
                        if q < lo || q > hi {
                            continue;
                        }
                        let amp = m[j] * if q & 1 == 0 { 1.0 } else { -1.0 };
                        let (x, y) = (amp * cs, amp * sn);
                        let (q, n) = (q as usize, SN - q as usize);
                        // L goes in the real part of the inverse, R in the imaginary part
                        if ch == 0 {
                            w.re[q] += x;
                            w.im[q] += y;
                            w.re[n] += x;
                            w.im[n] -= y;
                        } else {
                            w.re[q] -= y;
                            w.im[q] += x;
                            w.re[n] += y;
                            w.im[n] += x;
                        }
                    }
                }
                start = e + 1;
                b = e + 1;
            }
        }
        fft.run(&mut w.re, &mut w.im, true);
        let g = 1.0 / 1.5;
        for i in 0..SN {
            let win = (0.5 - 0.5 * fft_cos(i)) * g;
            let j = (self.rd + i) & (SN - 1);
            let (x, y) = (w.re[i] * win, w.im[i] * win);
            self.ring[j] += fin(x);
            self.ring[SN + j] += fin(if mono { x } else { y });
        }
        self.fresh = false;
    }
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, a: &Analysis, s: &Smp, p: &[f32], ratio: [f32; 2], sr: f32, released: bool, rng: &mut Rng, fft: &Fft, w: &mut SpecWork, l: &mut [f32], r: &mut [f32]) {
        if a.done < a.frames || a.frames == 0 {
            return;
        }
        for i in 0..l.len() {
            if self.left == 0 {
                self.left = SHOP;
                let first = self.fresh;
                // a new note starts with a full overlap instead of a slow fade-in
                for q in 0..if first { 4 } else { 1 } {
                    if q > 0 {
                        self.skip(SHOP);
                    }
                    if !self.head.done {
                        self.hop(a, s, p, ratio, sr, rng, fft, w);
                    }
                }
                let f = p[O_SCAN] as f64 * s.buf.sample_rate as f64 / sr as f64 * SHOP as f64;
                self.head.advance(p, &region(p, s.len()), f, released);
            }
            l[i] += std::mem::take(&mut self.ring[self.rd]);
            r[i] += std::mem::take(&mut self.ring[SN + self.rd]);
            self.rd = (self.rd + 1) & (SN - 1);
            self.left -= 1;
        }
    }
    fn skip(&mut self, n: usize) {
        for _ in 0..n {
            self.ring[self.rd] = 0.0;
            self.ring[SN + self.rd] = 0.0;
            self.rd = (self.rd + 1) & (SN - 1);
        }
    }
}
#[inline]
fn fft_cos(i: usize) -> f32 {
    sin1(i as f32 / SN as f32 + 0.25)
}

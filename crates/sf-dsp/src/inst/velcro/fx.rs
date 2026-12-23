//! The ten effect slots. Every slot owns one preallocated memory arena, so a
//! type can change while audio runs. Effects process ≤ SEG samples in place
//! and return the wet signal.
use super::filter::{Filter, FILTER_COUNT};
use super::params::*;
use super::util::*;
use std::f32::consts::TAU;

const CB: usize = 512; // convolution partition
const CN: usize = CB * 2;
const CS: usize = 2 * (CB + 1); // floats per partition spectrum

pub struct Shared {
    pub fft: Fft,
    pub re: Vec<f32>,
    pub im: Vec<f32>,
}
struct Conv {
    space: usize,
    len: f32,
    parts: usize,
    /// spectra slots available
    cap: usize,
    /// rebuild: 0 idle, 1 measuring energy, 2 filling partitions
    phase: u8,
    at: usize,
    energy: f32,
    gain: f32,
    st: [f32; 12],
    rng: Rng,
    /// wanted space and seconds, partitions being built
    new: (usize, f32, usize),
    fdl: usize,
    pos: usize,
}
pub struct Slot {
    ty: usize,
    band: usize,
    mem: Vec<f32>,
    ln: usize, // reference line length (power of two, ≥ 170 ms)
    w: usize,
    filled: usize,
    q: [f32; 6],
    st: [[f32; 24]; 2],
    xo: [[f32; 14]; 2],
    ph: [f32; 9],
    ramp: [f32; 4],
    d: [f32; 2],
    up: [Half; 2],
    dn: [Half; 2],
    filt: Filter,
    conv: Conv,
    quiet: usize,
    mix: f32,
    on: f32,
    fresh: bool,
}

#[inline]
fn step(n: f32, count: usize) -> usize {
    (n.clamp(0.0, 1.0) * (count - 1) as f32).round() as usize
}
#[inline]
fn g1(hz: f32, sr: f32) -> f32 {
    let g = tpt(hz, sr);
    g / (1.0 + g)
}
/// Fractional read `d` samples behind `w` in a power-of-two line.
#[inline]
fn tap(m: &[f32], w: usize, d: f32) -> f32 {
    let k = m.len() - 1;
    let i = d as usize;
    let a = m[(w + m.len() - i) & k];
    let b = m[(w + m.len() - i - 1) & k];
    lerp(a, b, d - i as f32)
}

impl Slot {
    fn new() -> Self {
        Self {
            ty: 0,
            band: 0,
            mem: vec![],
            ln: 8192,
            w: 0,
            filled: 0,
            q: [0.5; 6],
            st: [[0.0; 24]; 2],
            xo: [[0.0; 14]; 2],
            ph: [0.0; 9],
            ramp: [0.0; 4],
            d: [0.0; 2],
            up: [Half::default(); 2],
            dn: [Half::default(); 2],
            filt: Filter::new(),
            conv: Conv {
                space: 0,
                len: 0.0,
                parts: 0,
                cap: 0,
                phase: 0,
                at: 0,
                energy: 0.0,
                gain: 0.0,
                st: [0.0; 12],
                rng: Rng(1),
                new: (99, 0.0, 0),
                fdl: 0,
                pos: 0,
            },
            quiet: 0,
            mix: 1.0,
            on: 0.0,
            fresh: true,
        }
    }
    fn prepare(&mut self, sr: f32) {
        self.ln = ((sr * 0.17) as usize).next_power_of_two();
        let n = self.ln * 64;
        if self.mem.len() != n {
            self.mem = vec![0.0; n];
        }
        self.conv.cap = (n - self.ln * 6 - 2 * CN) / (4 * CS);
        self.reset();
        self.drop_ir();
    }
    /// The arena is about to be used for something else.
    fn drop_ir(&mut self) {
        self.conv.space = usize::MAX;
        self.conv.phase = 0;
        self.conv.parts = 0;
    }
    fn reset(&mut self) {
        // delays track how much is valid (`filled`); the rest clear a prefix
        let n = match self.ty {
            5..=8 | 11 => self.ln * 2,
            10 => self.ln * 13,
            12 => self.ln * 8,
            13 => {
                // input history only; the impulse response stays
                let c = self.conv.cap;
                self.conv.fdl = 0;
                self.conv.pos = 0;
                let h = self.ln * 6 + 2 * CN;
                let end = (h + 2 * c * CS).min(self.mem.len());
                self.mem[..end].fill(0.0);
                0
            }
            _ => 0,
        };
        let n = n.min(self.mem.len());
        self.mem[..n].fill(0.0);
        self.filled = 0;
        self.w = 0;
        self.st = [[0.0; 24]; 2];
        self.xo = [[0.0; 14]; 2];
        self.ph = [0.0; 9];
        for (i, p) in self.ph.iter_mut().enumerate() {
            *p = hash01(i as u32, 77);
        }
        self.up = [Half::default(); 2];
        self.dn = [Half::default(); 2];
        self.filt.clear();
        self.quiet = 0;
        self.fresh = true;
    }
    fn hold(&self, sr: f32) -> usize {
        // silence needed before the slot may sleep
        (sr * match self.ty {
            9 => 6.0,
            10 | 12 | 13 => 1.5,
            _ => 0.3,
        }) as usize
    }

    #[allow(clippy::too_many_arguments)]
    fn run(&mut self, p: &[f32], gp: &[f32], sr: f32, bpm: f32, sh: &mut Shared, l: &mut [f32], r: &mut [f32]) {
        let ty = p[X_TYPE] as usize;
        let n = l.len();
        if ty != self.ty {
            self.ty = ty;
            self.drop_ir();
            self.reset();
            self.on = 0.0;
        }
        let want = f32::from(p[X_ON] > 0.5);
        if ty == 0 || (want == 0.0 && self.on == 0.0) {
            return;
        }
        if self.on == 0.0 && !self.fresh {
            self.reset();
        }
        if ty == 13 {
            // impulse responses build one small step per 128 samples, asleep or not
            self.conv_target(p, sr);
            if self.ph[7] <= 0.0 {
                self.ph[7] = 128.0;
                self.conv_step(sr, sh);
            }
            self.ph[7] -= n as f32;
        }
        let peak = l.iter().chain(r.iter()).fold(0.0f32, |m, x| m.max(x.abs()));
        if peak < 1e-6 {
            if self.quiet > self.hold(sr) {
                return;
            }
        } else {
            self.quiet = 0;
        }
        for i in 0..6 {
            let t = p[X_P1 + i];
            self.q[i] = if self.fresh { t } else { self.q[i] + (t - self.q[i]) * 0.3 };
            if (self.q[i] - t).abs() < 1e-4 {
                self.q[i] = t;
            }
        }
        let mix1 = p[X_MIX];
        if self.fresh {
            self.mix = mix1;
        }
        let band = p[X_BAND] as usize;
        if band != self.band {
            self.band = band;
            self.xo = [[0.0; 14]; 2];
        }
        // split off the processed band; `rest` passes by
        let (mut rl, mut rr) = ([0.0f32; SEG], [0.0f32; SEG]);
        match band {
            1..=3 => {
                let (glo, ghi) = (tpt(gp[P_X_LO], sr), tpt(gp[P_X_HI].max(gp[P_X_LO] * 1.1), sr));
                for (c, (b, o)) in [(&mut *l, &mut rl), (&mut *r, &mut rr)].into_iter().enumerate() {
                    let s = &mut self.xo[c];
                    for i in 0..n {
                        let [x, y, z] = split3(s, b[i], glo, ghi);
                        (b[i], o[i]) = match band {
                            1 => (x, y + z),
                            2 => (y, x + z),
                            _ => (z, x + y),
                        };
                    }
                }
            }
            4 | 5 => {
                for i in 0..n {
                    let (m, s) = (0.5 * (l[i] + r[i]), 0.5 * (l[i] - r[i]));
                    let (a, b) = if band == 4 { (m, s) } else { (s, m) };
                    (l[i], r[i]) = (a, a);
                    // M rides on both sides equally, S with opposite signs
                    rl[i] = b;
                    rr[i] = b;
                }
            }
            _ => {}
        }
        let (mut wl, mut wr) = ([0.0f32; SEG], [0.0f32; SEG]);
        wl[..n].copy_from_slice(l);
        wr[..n].copy_from_slice(r);
        self.effect(p, sr, bpm, sh, &mut wl[..n], &mut wr[..n]);
        self.fresh = false;
        let dm = (mix1 - self.mix) / n as f32;
        let don = (want - self.on).clamp(-0.1, 0.1) / n as f32;
        let mut out = 0.0f32;
        for i in 0..n {
            let k = ((self.mix + dm * i as f32) * (self.on + don * i as f32)).clamp(0.0, 1.0);
            let a = lerp(l[i], fin(wl[i]).clamp(-16.0, 16.0), k);
            let b = lerp(r[i], fin(wr[i]).clamp(-16.0, 16.0), k);
            out = out.max(a.abs()).max(b.abs());
            (l[i], r[i]) = match band {
                4 => (a + rl[i], b - rr[i]),
                5 => (rl[i] + a, rr[i] - b),
                _ => (a + rl[i], b + rr[i]),
            };
        }
        self.mix = mix1;
        self.on = (self.on + don * n as f32).clamp(0.0, 1.0);
        if out < 1e-6 && peak < 1e-6 {
            self.quiet += n;
        } else {
            self.quiet = 0;
        }
    }

    fn effect(&mut self, p: &[f32], sr: f32, bpm: f32, sh: &mut Shared, l: &mut [f32], r: &mut [f32]) {
        match self.ty {
            1 => self.distortion(sr, l, r),
            2 => {
                let q = &self.q;
                let ty = step(p[X_P1], FILTER_COUNT);
                self.filt.set(ty, logmap(20.0, 20000.0, q[1]), q[2], q[3], q[4], 1.0, sr, l.len());
                self.filt.process(l, r);
            }
            3 => {
                let q = &self.q;
                let c = [
                    eq_coef(0, logmap(30.0, 800.0, q[1]), sr, (q[0] - 0.5) * 36.0, 0.707),
                    eq_coef(1, logmap(200.0, 8000.0, q[3]), sr, (q[2] - 0.5) * 36.0, 0.9),
                    eq_coef(2, logmap(1500.0, 16000.0, q[5]), sr, (q[4] - 0.5) * 36.0, 0.707),
                ];
                for (ch, b) in [&mut *l, &mut *r].into_iter().enumerate() {
                    for x in b.iter_mut() {
                        for (j, c) in c.iter().enumerate() {
                            *x = eq_tick(&mut self.st[ch][j * 2..j * 2 + 2], *x, c);
                        }
                    }
                }
            }
            4 => self.compressor(sr, l, r),
            5 => self.multiband(sr, l, r),
            6 => self.chorus(sr, l, r),
            7 => self.flanger(sr, l, r),
            8 => self.phaser(p, sr, l, r),
            9 => self.delay(p, sr, bpm, l, r),
            10 => self.reverb(p, sr, l, r),
            11 => self.hyper(p, sr, l, r),
            12 => self.bode(sr, l, r),
            13 => self.convolve(sr, sh, l, r),
            _ => self.utility(p, sr, l, r),
        }
        self.filled = (self.filled + l.len()).min(self.mem.len());
    }

    fn distortion(&mut self, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let ty = step(self.q[0], 11);
        let q = self.q;
        let drive = db(q[1] * 48.0);
        let (d0, o0) = if self.fresh { (drive, db((q[4] - 0.5) * 48.0)) } else { (self.ramp[0], self.ramp[1]) };
        let o1 = db((q[4] - 0.5) * 48.0);
        self.ramp = [drive, o1, 0.0, 0.0];
        let rs = 1.0 / l.len() as f32;
        let lp = g1(logmap(200.0, 20000.0, q[2]), sr);
        let hp = g1(logmap(20.0, 2000.0, q[3]), sr);
        let kind = [0, 1, 2, 3, 5, 6, 9, 12, 11, 0, 0][ty];
        for (ch, b) in [l, r].into_iter().enumerate() {
            let s = &mut self.st[ch];
            for (i, x) in b.iter_mut().enumerate() {
                let t = i as f32 * rs;
                let g = lerp(d0, drive, t);
                let mut y = *x;
                if q[3] > 0.0 {
                    y -= pole(&mut s[0], y, hp);
                }
                y = match ty {
                    9 => {
                        // sample-rate reduction
                        s[4] += lerp(1.0, 0.01, q[1].sqrt());
                        if s[4] >= 1.0 {
                            s[4] -= 1.0;
                            s[5] = y;
                        }
                        s[5]
                    }
                    10 => {
                        let k = exp2(12.0 - 11.0 * q[1]);
                        (y * k).round() / k
                    }
                    _ => {
                        let (a, c) = self.up[ch].up(y);
                        let k = g.powf(-0.25);
                        self.dn[ch].down(shape(kind, a * g, g) * k, shape(kind, c * g, g) * k)
                    }
                };
                // rectifiers and tubes push DC
                s[6] += (y - s[6]) * (30.0 / sr);
                y -= s[6];
                if q[2] < 1.0 {
                    y = pole(&mut s[2], y, lp);
                    y = pole(&mut s[3], y, lp);
                }
                *x = y * lerp(o0, o1, t);
            }
        }
    }

    fn compressor(&mut self, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = &self.q;
        let thr = q[0] * 60.0 - 60.0;
        let slope = 1.0 - 1.0 / logmap(1.0, 20.0, q[1]);
        let at = 1.0 - (-1.0 / (logmap(0.0003, 0.2, q[2]) * sr)).exp();
        let re = 1.0 - (-1.0 / (logmap(0.01, 1.0, q[3]) * sr)).exp();
        let mk = q[4] * 30.0;
        let s = &mut self.st[0];
        if self.fresh {
            s[1] = db(mk);
        }
        for (l, r) in l.chunks_mut(8).zip(r.chunks_mut(8)) {
            for (a, b) in l.iter().zip(r.iter()) {
                let e = a.abs().max(b.abs());
                s[0] += (e - s[0]) * if e > s[0] { at } else { re };
            }
            let lev = 20.0 * s[0].max(1e-6).log10();
            let over = lev - thr;
            // 6 dB knee
            let gr = if over < -3.0 {
                0.0
            } else if over < 3.0 {
                (over + 3.0) * (over + 3.0) / 12.0
            } else {
                over
            };
            let g = db(mk - gr * slope);
            let d = (g - s[1]) / l.len() as f32;
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                s[1] += d;
                *a *= s[1];
                *b *= s[1];
            }
        }
    }

    /// Three bands, each pulled towards a target level from above and below.
    fn multiband(&mut self, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = self.q;
        let (a, b) = (tpt(120.0, sr), tpt(2500.0, sr));
        let tm = exp2((q[4] - 0.5) * 6.0);
        for (l, r) in l.chunks_mut(8).zip(r.chunks_mut(8)) {
            let n = l.len();
            let mut bands = [[[0.0f32; 3]; 2]; 8];
            for i in 0..n {
                bands[i][0] = split3(&mut self.st[0], l[i], a, b);
                bands[i][1] = split3(&mut self.st[1], r[i], a, b);
            }
            l.fill(0.0);
            r.fill(0.0);
            for j in 0..3 {
                let at = 1.0 - (-1.0 / ([0.02, 0.01, 0.005][j] * tm * sr)).exp();
                let re = 1.0 - (-1.0 / ([0.25, 0.15, 0.1][j] * tm * sr)).exp();
                let e = &mut self.st[0][16 + j];
                for x in &bands[..n] {
                    let v = x[0][j].abs().max(x[1][j].abs());
                    *e += (v - *e) * if v > *e { at } else { re };
                }
                let lev = 20.0 * e.max(1e-6).log10();
                let (hi, lo) = ([-26.0, -28.0, -32.0][j], [-38.0, -40.0, -44.0][j]);
                let mut g = 0.0;
                if lev > hi {
                    g = (hi - lev) * 0.8;
                } else if lev < lo && lev > -80.0 {
                    g = ((lo - lev) * 0.6).min(24.0) * ((lev + 80.0) / 20.0).min(1.0);
                }
                let g = db((g + 9.0) * q[0] + (q[1 + j] - 0.5) * 24.0);
                let c = &mut self.st[1][16 + j];
                if self.fresh {
                    *c = g;
                }
                let d = (g - *c) / n as f32;
                for i in 0..n {
                    *c += d;
                    l[i] += bands[i][0][j] * *c;
                    r[i] += bands[i][1][j] * *c;
                }
            }
        }
    }

    fn chorus(&mut self, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = self.q;
        let inc = logmap(0.05, 10.0, q[0]) / sr;
        let base = (1.0 + 29.0 * q[2]) * 0.001 * sr;
        let dep = q[1] * q[1] * 0.006 * sr;
        let fb = q[3] * 0.9;
        let lp = g1(logmap(500.0, 20000.0, q[4]), sr);
        let (a, b) = self.mem.split_at_mut(self.ln);
        let b = &mut b[..self.ln];
        for i in 0..l.len() {
            self.ph[0] = (self.ph[0] + inc).fract();
            for (c, (x, m)) in [(&mut l[i], &mut *a), (&mut r[i], &mut *b)].into_iter().enumerate() {
                let s = &mut self.st[c];
                let mut y = 0.0;
                for v in 0..2 {
                    let t = sin1(self.ph[0] + 0.25 * c as f32 + 0.5 * v as f32);
                    y += 0.5 * tap(m, self.w, base * (1.0 + 0.3 * v as f32) + dep * (1.0 + t) + 1.0);
                }
                y = if q[4] < 1.0 { pole(&mut s[0], y, lp) } else { y };
                m[self.w] = tanh(*x * 0.5 + y * fb * 0.5) * 2.0 + 1e-18;
                *x = 0.7 * (*x + y);
            }
            self.w = (self.w + 1) & (self.ln - 1);
        }
    }
    fn flanger(&mut self, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = self.q;
        let inc = logmap(0.02, 10.0, q[0]) / sr;
        let fb = (q[2] * 2.0 - 0.0).min(1.9) * 0.5;
        let (a, b) = self.mem.split_at_mut(self.ln);
        let b = &mut b[..self.ln];
        for i in 0..l.len() {
            self.ph[0] = (self.ph[0] + inc).fract();
            for (c, (x, m)) in [(&mut l[i], &mut *a), (&mut r[i], &mut *b)].into_iter().enumerate() {
                let t = 0.5 + 0.5 * sin1(self.ph[0] + 0.5 * q[3] * c as f32);
                let d = (0.0003 + 0.006 * q[1] * t * t) * sr + 1.0;
                let y = tap(m, self.w, d);
                m[self.w] = tanh((*x + y * fb) * 0.5) * 2.0 + 1e-18;
                *x = 0.65 * (*x + y);
            }
            self.w = (self.w + 1) & (self.ln - 1);
        }
    }
    fn phaser(&mut self, p: &[f32], sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = self.q;
        let inc = logmap(0.02, 10.0, q[0]) / sr;
        let poles = [4, 6, 8, 12][step(p[X_P6], 4)];
        let hz = logmap(80.0, 8000.0, q[2]);
        let n = l.len() as f32;
        self.ph[0] = (self.ph[0] + inc * n).fract();
        for (c, b) in [l, r].into_iter().enumerate() {
            let t = sin1(self.ph[0] + 0.5 * q[4] * c as f32);
            let g = g1(hz * exp2(t * q[1] * 3.0), sr);
            let g0 = if self.fresh { g } else { self.d[c] };
            self.d[c] = g;
            let s = &mut self.st[c];
            for (i, x) in b.iter_mut().enumerate() {
                let g = lerp(g0, g, i as f32 / n);
                let mut y = *x + 0.92 * q[3] * s[20] + 1e-18;
                for z in &mut s[..poles] {
                    y = 2.0 * pole(z, y, g) - y;
                }
                s[20] = tanh(y);
                *x = 0.6 * (*x + y);
            }
        }
    }

    fn delay(&mut self, p: &[f32], sr: f32, bpm: f32, l: &mut [f32], r: &mut [f32]) {
        const T: [f32; 12] = [0.125, 1.0 / 6.0, 0.25, 0.375, 1.0 / 3.0, 0.5, 0.75, 2.0 / 3.0, 1.0, 1.5, 2.0, 4.0];
        let q = self.q;
        let len = self.mem.len() / 2;
        let cap = (len - 2) as f32;
        let mut t = T[step(p[X_P1], 12)] * 60.0 / bpm * sr;
        while t > cap {
            t *= 0.5; // stay in time at very slow tempos
        }
        let mode = step(p[X_P3], 3);
        let off = 1.0 + (q[3] - 0.5);
        let want = [t, (t * if mode == 2 { off * 0.5 } else { off }).clamp(1.0, cap)];
        if self.fresh {
            self.d = want;
        }
        let fb = q[1] * 0.98;
        let hp = g1(logmap(20.0, 2000.0, q[4]), sr);
        let lp = g1(logmap(500.0, 20000.0, q[5]), sr);
        let (a, b) = self.mem.split_at_mut(len);
        let b = &mut b[..len];
        let sl = 1.0 - (-1.0 / (0.05 * sr)).exp();
        for i in 0..l.len() {
            for c in 0..2 {
                self.d[c] += (want[c] - self.d[c]) * sl;
            }
            let ok = self.filled as f32 + i as f32;
            let rd = |m: &[f32], d: f32| if d + 1.0 < ok { tap(m, self.w, d) } else { 0.0 };
            let st = &mut self.st;
            let mut lim = |c: usize, x: f32| {
                let y = pole(&mut st[c][0], x, lp);
                tanh((y - pole(&mut st[c][1], y, hp)) * 0.5) * 2.0
            };
            let (x, y) = (l[i], r[i]);
            let w = self.w;
            match mode {
                0 => {
                    let (u, v) = (rd(a, self.d[0]), rd(b, self.d[1]));
                    let (fu, fv) = (lim(0, u), lim(1, v));
                    a[w] = x + fu * fb + 1e-18;
                    b[w] = y + fv * fb + 1e-18;
                    l[i] = fu;
                    r[i] = fv;
                }
                1 => {
                    let (u, v) = (rd(a, self.d[0]), rd(b, self.d[1]));
                    let (fu, fv) = (lim(0, u), lim(1, v));
                    a[w] = 0.5 * (x + y) + fv * fb + 1e-18;
                    b[w] = fu + 1e-18;
                    l[i] = fu;
                    r[i] = fv;
                }
                _ => {
                    // one early tap, then the repeats
                    let (u, v) = (rd(a, self.d[0]), rd(b, self.d[0]));
                    let (tu, tv) = (rd(a, self.d[1]), rd(b, self.d[1]));
                    let (fu, fv) = (lim(0, u), lim(1, v));
                    a[w] = x + fu * fb + 1e-18;
                    b[w] = y + fv * fb + 1e-18;
                    l[i] = fu + 0.7 * tu;
                    r[i] = fv + 0.7 * tv;
                }
            }
            self.w = (self.w + 1) & (len - 1);
        }
    }

    /// Eight-line feedback network behind four input diffusers.
    fn reverb(&mut self, p: &[f32], sr: f32, l: &mut [f32], r: &mut [f32]) {
        const LEN: [[f32; 8]; 4] = [
            [22.7, 26.9, 30.1, 34.3, 39.7, 43.1, 48.9, 53.3],
            [41.3, 47.9, 55.7, 61.1, 68.3, 76.7, 83.9, 97.1],
            [9.1, 11.3, 13.7, 15.1, 18.7, 21.1, 24.3, 28.9],
            [35.9, 42.7, 49.3, 57.1, 64.9, 71.3, 79.7, 89.9],
        ];
        const DIF: [f32; 4] = [4.77, 3.59, 12.73, 9.31];
        let q = self.q;
        let ty = step(p[X_P1], 4);
        let ln = self.ln;
        let mask = ln - 1;
        let size = 0.45 + 1.1 * q[1];
        let ms = sr * 0.001;
        let dec = logmap(0.2, 20.0, q[2]) * if ty == 2 { 0.5 } else { 1.0 };
        let mut len = [0.0f32; 8];
        let mut g = [0.0f32; 8];
        for i in 0..8 {
            len[i] = LEN[ty][i] * size * ms;
            g[i] = 10f32.powf(-3.0 * len[i] / (dec * sr));
        }
        if self.fresh {
            self.ramp[0] = size;
        }
        // size glides so the lines never jump
        let s0 = self.ramp[0];
        self.ramp[0] += (size - s0).clamp(-0.004, 0.004);
        let k0 = s0 / size;
        let k1 = self.ramp[0] / size;
        let damp = g1(18000.0 * exp2(-5.0 * q[4]), sr);
        let lc = g1(logmap(20.0, 1000.0, q[5]), sr);
        let pre = (q[3] * 0.25 * sr).max(1.0);
        self.d[0] = if self.fresh { pre } else { self.d[0] };
        let n = l.len();
        let (pd, rest) = self.mem.split_at_mut(ln * 2);
        let (lines, rest) = rest.split_at_mut(ln * 8);
        let (dif, shim) = rest.split_at_mut(ln);
        let shim = &mut shim[..ln];
        let dl = ln / 4;
        let inc = 0.7 / sr;
        for i in 0..n {
            self.d[0] += (pre - self.d[0]) * 0.0005;
            let w = self.w;
            let mono = 0.5 * (l[i] + r[i]);
            let side = 0.5 * (l[i] - r[i]);
            let s = &mut self.st;
            let hpf = mono - pole(&mut s[0][8], mono, lc);
            pd[w & (2 * ln - 1)] = hpf + 1e-18;
            let mut x = tap(pd, w & (2 * ln - 1), self.d[0]);
            if ty == 3 {
                // octave-up shimmer: two crossfaded windows reading at double speed
                let win = 0.085 * sr;
                self.ph[1] = (self.ph[1] + 1.0 / win).fract();
                let mut y = 0.0;
                for h in 0..2 {
                    let t = (self.ph[1] + 0.5 * h as f32).fract();
                    let e = sin1(t * 0.5);
                    y += tap(shim, w & mask, (1.0 - t) * win + 1.0) * e * e;
                }
                s[1][9] = y;
                x += 0.55 * y;
                let fb = tanh(s[1][10] * 0.5) * 2.0;
                shim[w & mask] = 0.6 * hpf + 0.3 * fb + 0.4 * y + 1e-18;
            }
            for (j, d) in DIF.iter().enumerate() {
                let m = &mut dif[j * dl..(j + 1) * dl];
                let d = (d * ms * (0.6 + 0.4 * size)).min(dl as f32 - 2.0) as usize;
                let y = m[(w + dl - d) & (dl - 1)];
                let u = x - 0.62 * y;
                m[w & (dl - 1)] = u;
                x = y + 0.62 * u;
            }
            self.ph[0] = (self.ph[0] + inc).fract();
            let k = lerp(k0, k1, i as f32 / n as f32);
            let mut o = [0.0f32; 8];
            let mut sum = 0.0;
            for j in 0..8 {
                let mut d = len[j] * k;
                if j % 3 == 0 {
                    d += (1.0 + sin1(self.ph[0] + j as f32 * 0.17)) * 0.25 * ms;
                }
                let y = tap(&lines[j * ln..(j + 1) * ln], w & mask, d.min(ln as f32 - 2.0));
                let y = pole(&mut s[0][j], y, damp) * g[j];
                o[j] = y;
                sum += y;
            }
            sum *= 0.25;
            for j in 0..8 {
                let i = if j % 2 == 0 { x + side * 0.4 } else { x - side * 0.4 };
                lines[j * ln + (w & mask)] = (o[j] - sum + i * 0.42).clamp(-8.0, 8.0) + 1e-18;
            }
            let a = o[0] - o[2] + o[4] - o[6] + 0.5 * (o[1] + o[5]);
            let b = o[1] - o[3] + o[5] - o[7] + 0.5 * (o[2] + o[4]);
            s[1][10] = 0.5 * (a + b);
            l[i] = a * 0.8;
            r[i] = b * 0.8;
            self.w = w.wrapping_add(1);
        }
    }

    /// Micro-shifted voices plus a cross-delayed "dimension" stage.
    fn hyper(&mut self, p: &[f32], sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = self.q;
        let nv = step(p[X_P3], 7) + 1;
        let rate = (0.05 + 2.5 * q[0] * q[0]) / sr;
        let dep = q[1] * q[1] * 0.0045 * sr / (0.4 + 2.0 * q[0]);
        let ms = 0.001 * sr;
        let g = 1.0 / (1.0 + nv as f32).sqrt();
        let (a, b) = self.mem.split_at_mut(self.ln);
        let b = &mut b[..self.ln];
        let dim = (3.0 + 14.0 * q[3]) * ms;
        for i in 0..l.len() {
            let w = self.w;
            a[w] = l[i] + 1e-18;
            b[w] = r[i] + 1e-18;
            let (mut x, mut y) = (l[i], r[i]);
            for v in 0..nv {
                let inc = rate * (1.0 + v as f32 * 0.137);
                self.ph[v] = (self.ph[v] + inc).fract();
                let t = 1.0 + sin1(self.ph[v]);
                let u = 1.0 + sin1(self.ph[v] + 0.31);
                let d = (2.0 + 1.7 * v as f32) * ms;
                // alternate voices lean left / right
                let (gl, gr) = if v % 2 == 0 { (1.0, 0.45) } else { (0.45, 1.0) };
                x += tap(a, w, d + dep * t) * gl;
                y += tap(b, w, d + dep * u) * gr;
            }
            x *= g;
            y *= g;
            if q[4] > 0.0 {
                self.ph[8] = (self.ph[8] + 0.35 / sr).fract();
                let t = sin1(self.ph[8]) * 0.6 * ms;
                let u = tap(b, w, dim + ms + t);
                let v = tap(a, w, dim * 1.17 + ms - t);
                x += (0.7 * u - 0.35 * v) * q[4];
                y += (0.7 * v - 0.35 * u) * q[4];
            }
            l[i] = x;
            r[i] = y;
            self.w = (w + 1) & (self.ln - 1);
        }
    }

    /// Single-sideband frequency shifter (allpass quadrature pair).
    fn bode(&mut self, sr: f32, l: &mut [f32], r: &mut [f32]) {
        // two allpass chains whose outputs stay 90° apart; coefficients are squared poles
        const A: [f32; 4] = [0.479_400_86, 0.876_218_5, 0.976_597_6, 0.997_499_3];
        const B: [f32; 4] = [0.161_758_5, 0.733_028_9, 0.945_349_7, 0.990_599_16];
        let q = self.q;
        let n = q[0] * 2.0 - 1.0;
        let hz = n * n * n * 2000.0;
        let f = [hz / sr, hz * (1.0 - 2.0 * q[3]) / sr];
        let fb = q[1] * 0.9;
        let ln = self.ln * 4;
        let want = q[2] * 0.5 * sr + 1.0;
        self.d[0] = if self.fresh { want } else { self.d[0] };
        let (a, b) = self.mem.split_at_mut(ln);
        let b = &mut b[..ln];
        for i in 0..l.len() {
            self.d[0] += (want - self.d[0]) * 0.0005;
            for (c, (x, m)) in [(&mut l[i], &mut *a), (&mut r[i], &mut *b)].into_iter().enumerate() {
                let s = &mut self.st[c];
                let y = *x + fb * tanh(tap(m, self.w, self.d[0].min(ln as f32 - 2.0)));
                let ap = |s: &mut [f32], k: &[f32; 4], x: f32| {
                    let mut x = x;
                    for (j, a) in k.iter().enumerate() {
                        // (a − z⁻²) / (1 − a·z⁻²)
                        let z = &mut s[j * 2..];
                        let t = x + a * z[1];
                        let y = a * t - z[1];
                        z[1] = z[0];
                        z[0] = t;
                        x = y;
                    }
                    x
                };
                let i0 = ap(&mut s[0..8], &A, y);
                let q0 = ap(&mut s[8..16], &B, y);
                let i1 = s[17];
                s[17] = i0;
                self.ph[c] = (self.ph[c] + f[c]).rem_euclid(1.0);
                let o = i1 * sin1(self.ph[c] + 0.25) + q0 * sin1(self.ph[c]);
                m[self.w] = o + 1e-18;
                *x = o;
            }
            self.w = (self.w + 1) & (ln - 1);
        }
    }

    // ---- convolution ----
    // arena: pre-delay L/R (ln·2 each) · in/out blocks (2·CN) · FDL L, R · IR L, R
    fn conv_step(&mut self, sr: f32, sh: &mut Shared) -> bool {
        let base = self.ln * 6 + 2 * CN;
        let c = &mut self.conv;
        if c.phase == 0 {
            if (c.space, c.len) == (c.new.0, c.new.1) {
                return true;
            }
            (c.space, c.len) = (c.new.0, c.new.1);
            c.new.2 = ((c.len * sr) as usize).div_ceil(CB).clamp(1, c.cap);
            c.phase = 1;
            c.at = 0;
            c.energy = 0.0;
            c.st = [0.0; 12];
            c.rng = Rng(0x5EED + c.space as u32 * 977);
        }
        let total = c.new.2 * CB;
        if c.phase == 1 {
            for _ in 0..2 * CB {
                let t = c.at as f32 / sr;
                let (a, b) = ir(c.space, t, c.len, sr, &mut c.rng, &mut c.st);
                c.energy += a * a + b * b;
                c.at += 1;
                if c.at >= total {
                    c.gain = 0.9 / (0.5 * c.energy).max(1e-9).sqrt();
                    c.phase = 2;
                    c.at = 0;
                    c.st = [0.0; 12];
                    c.rng = Rng(0x5EED + c.space as u32 * 977);
                    break;
                }
            }
            return false;
        }
        let k = c.at;
        sh.re[..CN].fill(0.0);
        sh.im[..CN].fill(0.0);
        for i in 0..CB {
            let t = (k * CB + i) as f32 / sr;
            let (a, b) = ir(c.space, t, c.len, sr, &mut c.rng, &mut c.st);
            sh.re[i] = a * c.gain;
            sh.im[i] = b * c.gain;
        }
        sh.fft.run(&mut sh.re[..CN], &mut sh.im[..CN], false);
        let at = base + (2 * c.cap + k) * CS;
        let (x, y) = self.mem.split_at_mut(at + c.cap * CS);
        unpack(&sh.re, &sh.im, &mut x[at..at + CS], &mut y[..CS]);
        c.at += 1;
        if c.at >= c.new.2 {
            c.parts = c.new.2;
            c.phase = 0;
        } else {
            c.parts = c.parts.max(c.at);
        }
        false
    }
    fn conv_target(&mut self, p: &[f32], sr: f32) {
        let space = step(p[X_P1], 8);
        let full = [0.35, 0.25, 1.2, 0.06, 1.0, 9.0, 0.8, 0.45][space];
        // quantised so a moving Length does not rebuild for every hair
        let n = (p[X_P2] * 64.0).round() / 64.0;
        let max = (self.conv.cap * CB) as f32 / sr;
        self.conv.new.0 = space;
        self.conv.new.1 = (full * (0.1 + 0.9 * n)).min(max);
    }
    fn convolve(&mut self, sr: f32, sh: &mut Shared, l: &mut [f32], r: &mut [f32]) {
        let q = self.q;
        let ln = self.ln * 2;
        let pre = (q[2] * 0.2 * sr).max(1.0);
        self.d[0] = if self.fresh { pre } else { self.d[0] };
        let (hp, lp) = (g1(logmap(20.0, 1000.0, q[3]), sr), g1(logmap(500.0, 20000.0, q[4]), sr));
        let io = self.ln * 6;
        for i in 0..l.len() {
            self.d[0] += (pre - self.d[0]) * 0.0005;
            for (c, x) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                let m = &mut self.mem[c * ln..(c + 1) * ln];
                m[self.w] = *x + 1e-18;
                let y = tap(m, self.w, self.d[0]);
                // in blocks: [io + c·CB], overlap-add output: [io + 2·CB + c·CB]
                let b = io + c * CB + self.conv.pos;
                self.mem[b] = y;
                let o = self.mem[b + 2 * CB];
                let s = &mut self.st[c];
                let o = o - pole(&mut s[0], o, hp);
                *x = if q[4] < 1.0 { pole(&mut s[1], o, lp) } else { o };
            }
            self.w = (self.w + 1) & (ln - 1);
            self.conv.pos += 1;
            if self.conv.pos == CB {
                self.conv.pos = 0;
                self.conv_block(sh);
            }
        }
    }
    fn conv_block(&mut self, sh: &mut Shared) {
        let io = self.ln * 6;
        let base = io + 2 * CN;
        let cap = self.conv.cap;
        let (re, im) = (&mut sh.re[..CN], &mut sh.im[..CN]);
        re[..CB].copy_from_slice(&self.mem[io..io + CB]);
        im[..CB].copy_from_slice(&self.mem[io + CB..io + 2 * CB]);
        re[CB..].fill(0.0);
        im[CB..].fill(0.0);
        sh.fft.run(re, im, false);
        let f = (self.conv.fdl + cap - 1) % cap;
        self.conv.fdl = f;
        {
            let (x, y) = self.mem.split_at_mut(base + cap * CS);
            unpack(re, im, &mut x[base + f * CS..][..CS], &mut y[f * CS..][..CS]);
        }
        let mut acc = [[0.0f32; CS]; 2];
        let (fdl, irs) = self.mem[base..].split_at(2 * cap * CS);
        for (c, acc) in acc.iter_mut().enumerate() {
            for k in 0..self.conv.parts.min(cap) {
                let x = &fdl[(c * cap + (f + k) % cap) * CS..][..CS];
                let h = &irs[(c * cap + k) * CS..][..CS];
                for ((a, x), h) in acc.as_chunks_mut::<2>().0.iter_mut().zip(x.as_chunks::<2>().0).zip(h.as_chunks::<2>().0) {
                    a[0] += x[0] * h[0] - x[1] * h[1];
                    a[1] += x[0] * h[1] + x[1] * h[0];
                }
            }
        }
        // both channels through one inverse: L real, R imaginary
        for k in 0..=CB {
            let (a, b) = (&acc[0][2 * k..2 * k + 2], &acc[1][2 * k..2 * k + 2]);
            re[k] = a[0] - b[1];
            im[k] = a[1] + b[0];
            if k > 0 && k < CB {
                re[CN - k] = a[0] + b[1];
                im[CN - k] = b[0] - a[1];
            }
        }
        sh.fft.run(re, im, true);
        let g = 1.0 / CN as f32;
        for (c, y) in [&*re, &*im].into_iter().enumerate() {
            let o = io + 2 * CB + c * CB;
            for i in 0..CB {
                self.mem[o + i] = fin(y[i] * g) + self.ovl(c, i);
            }
            for i in 0..CB {
                let k = self.ovl_at(c, i);
                self.mem[k] = fin(y[CB + i] * g);
            }
        }
    }
    #[inline]
    fn ovl_at(&self, c: usize, i: usize) -> usize {
        // the last ln·2 samples before `io` are free in this effect
        self.ln * 5 + c * CB + i
    }
    #[inline]
    fn ovl(&self, c: usize, i: usize) -> f32 {
        self.mem[self.ovl_at(c, i)]
    }

    fn utility(&mut self, p: &[f32], sr: f32, l: &mut [f32], r: &mut [f32]) {
        let q = &self.q;
        let g = db((q[0] - 0.5) * 48.0);
        let pan = q[1] * 2.0 - 1.0;
        let ph = step(p[X_P5], 4);
        let t = [
            g * (1.0 - pan.max(0.0)) * if ph & 1 == 1 { -1.0 } else { 1.0 },
            g * (1.0 + pan.min(0.0)) * if ph & 2 == 2 { -1.0 } else { 1.0 },
            q[2] * 2.0,
        ];
        let from = if self.fresh { [t[0], t[1], t[2], 0.0] } else { self.ramp };
        self.ramp = [t[0], t[1], t[2], 0.0];
        let hz = 20.0 * 25f32.powf(q[3]);
        let c = tpt(hz, sr);
        let s = &mut self.st[0];
        for i in 0..l.len() {
            let k = i as f32 / l.len() as f32;
            let m = 0.5 * (l[i] + r[i]);
            let mut d = 0.5 * (l[i] - r[i]) * lerp(from[2], t[2], k);
            if q[3] > 0.0 {
                d = svf(&mut s[0..2], d, c, 1.414).2;
            }
            l[i] = (m + d) * lerp(from[0], t[0], k);
            r[i] = (m - d) * lerp(from[1], t[1], k);
        }
    }
}

/// Spectra of the two real signals packed as re + i·im.
fn unpack(re: &[f32], im: &[f32], a: &mut [f32], b: &mut [f32]) {
    for k in 0..=CB {
        let j = (CN - k) & (CN - 1);
        a[2 * k] = 0.5 * (re[k] + re[j]);
        a[2 * k + 1] = 0.5 * (im[k] - im[j]);
        b[2 * k] = 0.5 * (im[k] + im[j]);
        b[2 * k + 1] = 0.5 * (re[j] - re[k]);
    }
}
/// Linkwitz-Riley three-way split → [low, mid, high]; the sum is allpass-flat.
#[inline]
fn split3(s: &mut [f32], x: f32, a: f32, b: f32) -> [f32; 3] {
    const K: f32 = std::f32::consts::SQRT_2;
    let (l, _, h) = svf(&mut s[0..2], x + 1e-18, a, K);
    let low = svf(&mut s[2..4], l, a, K).0;
    // match the phase the other two pick up at the upper split
    let (l, bp, hp) = svf(&mut s[12..14], low, b, K);
    let low = l - K * bp + hp;
    let up = svf(&mut s[4..6], h, a, K).2;
    let (l, _, h) = svf(&mut s[6..8], up, b, K);
    let mid = svf(&mut s[8..10], l, b, K).0;
    let high = svf(&mut s[10..12], h, b, K).2;
    [low, mid, high]
}

/// Procedural impulse responses, sample by sample.
fn ir(space: usize, t: f32, len: f32, sr: f32, rng: &mut Rng, s: &mut [f32; 12]) -> (f32, f32) {
    let (a, b) = (rng.bi(), rng.bi());
    let x = t / len;
    let end = ((1.0 - x) * 12.0).clamp(0.0, 1.0);
    let mut lp = |i: usize, v: f32, hz: f32| {
        s[i] += (v - s[i]) * (1.0 - (-TAU * hz / sr).exp());
        s[i]
    };
    let modes = |f: &[f32], q: f32, d: f32| f.iter().enumerate().map(|(i, h)| sin1(h * t + i as f32 * 0.13 * d) * (-t * q * (1.0 + 0.25 * i as f32)).exp()).sum::<f32>();
    match space {
        0 => {
            // small room: early taps, then bright-to-dull noise
            let sparse = if a.abs() > 0.985 { 5.0 } else { 0.35 };
            let e = (-6.9 * x).exp() * end;
            let hz = 9000.0 * (1.0 - 0.7 * x);
            (lp(0, a * sparse, hz) * e, lp(1, b * sparse, hz) * e)
        }
        1 => {
            // tube: a pipe's odd modes over breath noise
            let m = modes(&[142.0, 431.0, 719.0, 1008.0, 1297.0, 1741.0], 5.0 / len, 1.0) * 0.2;
            let w = modes(&[142.7, 429.0, 722.0, 1003.0, 1303.0, 1733.0], 5.0 / len, 2.0) * 0.2;
            let e = (-9.0 * x).exp() * 0.15 * end;
            ((m + a * e) * end, (w + b * e) * end)
        }
        2 => {
            // spring: dispersed chirps repeating down the coil
            let per = 0.041;
            let mut o = [0.0; 2];
            for (c, o) in o.iter_mut().enumerate() {
                let p = per * (1.0 + 0.09 * c as f32);
                let k = (t / p).floor();
                let u = (t / p).fract();
                let f = 3600.0 * (1.0 - u) * (1.0 - u) + 160.0;
                s[2 + c] = (s[2 + c] + f / sr).fract();
                *o = sin1(s[2 + c]) * (1.0 - u) * u.min(0.05) * 20.0 * (-0.35 * k).exp();
            }
            let e = (-6.0 * x).exp() * 0.12;
            ((o[0] + a * e) * end, (o[1] + b * e) * end)
        }
        3 => {
            // cabinet: cone and box modes, steep top
            let on = if t < 1.5 / sr { 3.0 } else { 0.0 };
            let m = modes(&[95.0, 210.0, 430.0, 980.0, 2300.0, 3400.0], 90.0, 1.0) * 0.25;
            let e = (-t * 700.0).exp() * 0.4;
            let u = lp(0, on + m + a * e, 5200.0);
            let v = lp(1, on + m + b * e, 4700.0);
            (lp(2, u, 5200.0) * end, lp(3, v, 4700.0) * end)
        }
        4 => {
            let m = modes(&[213.0, 347.0, 561.0, 892.0, 1437.0, 2311.0, 3769.0, 5123.0], 4.0 / len, 1.7) * 0.25;
            let w = modes(&[217.0, 339.0, 571.0, 881.0, 1451.0, 2289.0, 3803.0, 5077.0], 4.0 / len, 2.9) * 0.25;
            let e = (-5.0 * x).exp() * 0.3;
            ((m + a * e) * end, (w + b * e) * end)
        }
        5 => {
            let e = (1.0 - (-t * 60.0).exp()) * (-5.0 * x).exp() * end;
            let hz = 2600.0 * (1.0 - 0.6 * x);
            let (u, v) = (lp(0, a, hz), lp(1, b, hz));
            (lp(2, u, hz * 2.0) * e, lp(3, v, hz * 2.0) * e)
        }
        6 => {
            let e = (5.0 * (x - 1.0)).exp() * ((1.0 - x) * 60.0).clamp(0.0, 1.0);
            (lp(0, a, 7000.0) * e, lp(1, b, 7000.0) * e)
        }
        _ => {
            let e = (0.8 + 0.2 * (1.0 - x)) * ((1.0 - x) * 30.0).clamp(0.0, 1.0);
            (lp(0, a, 8000.0) * e, lp(1, b, 8000.0) * e)
        }
    }
}

pub struct Rack {
    slots: Vec<Slot>,
    sh: Shared,
}
impl Rack {
    pub fn new() -> Self {
        Self { slots: (0..FX_COUNT).map(|_| Slot::new()).collect(), sh: Shared { fft: Fft::new(), re: vec![0.0; FFT_MAX], im: vec![0.0; FFT_MAX] } }
    }
    pub fn prepare(&mut self, sr: f32) {
        for s in &mut self.slots {
            s.prepare(sr);
        }
    }
    pub fn reset(&mut self) {
        for s in &mut self.slots {
            s.reset();
        }
    }
    /// Off the audio thread: finish impulse responses that are selected.
    pub fn settle(&mut self, gp: &[f32], sr: f32) {
        for (i, s) in self.slots.iter_mut().enumerate() {
            let p = &gp[FX + i * FX_STRIDE..][..FX_STRIDE];
            if p[X_TYPE] as i32 == 13 && !s.mem.is_empty() {
                if s.ty != 13 {
                    s.ty = 13;
                    s.drop_ir();
                    s.reset();
                }
                s.conv_target(p, sr);
                while !s.conv_step(sr, &mut self.sh) {}
            }
        }
    }
    pub fn run(&mut self, bus: usize, gp: &[f32], sr: f32, bpm: f32, l: &mut [f32], r: &mut [f32]) {
        for (i, s) in self.slots.iter_mut().enumerate() {
            let p = &gp[FX + i * FX_STRIDE..][..FX_STRIDE];
            if p[X_BUS] as usize == bus {
                s.run(p, gp, sr, bpm, &mut self.sh, l, r);
            }
        }
    }
    /// Whether any effect is switched on for `bus`.
    pub fn any(&self, bus: usize, gp: &[f32]) -> bool {
        (0..FX_COUNT).any(|i| {
            let p = &gp[FX + i * FX_STRIDE..][..FX_STRIDE];
            p[X_TYPE] >= 1.0 && p[X_ON] > 0.5 && p[X_BUS] as usize == bus
        })
    }
}

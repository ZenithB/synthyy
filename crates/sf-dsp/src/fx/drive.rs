//! Curve + cabinet engine of the `dist` (Drive) effect — line-for-line port
//! of the `sf-drive` AudioWorklet (public/sf-drive.js), the canonical DSP.
//! Any change there must land here too (CLAUDE.md: render-path parity).
//!
//! Used by [`super::dist::DistFx`] when Curve is not Classic or a Cabinet is
//! on; Classic with no cabinet keeps the original Tone.Distortion port, so
//! saved projects render exactly as before.
//!
//! Per channel: drive → curve at 4× (windowed-sinc half-band FIRs, as in the
//! Destroyer) → DC blocker → cabinet biquads → equal-power wet/dry against
//! the dry signal delayed by the FIR latency (23 samples). f64 throughout,
//! like the worklet.

use std::f64::consts::PI;

const UP_TAPS_A: usize = 31;
const UP_TAPS_B: usize = 33;
const LATENCY: usize = 23;
pub const CURVES: usize = 9;
pub const CABS: usize = 5;
const MAX_STAGES: usize = 5;

fn db(v: f64) -> f64 {
    10f64.powf(v / 20.0)
}

fn halfband(n: usize) -> Vec<f64> {
    let c = (n - 1) as f64 / 2.0;
    let mut h = vec![0.0; n];
    let mut sum = 0.0;
    for (i, hi) in h.iter_mut().enumerate() {
        let x = (i as f64 - c) * 0.5;
        let sinc = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) };
        let w = 0.42 - 0.5 * ((2.0 * PI * i as f64) / (n - 1) as f64).cos()
            + 0.08 * ((4.0 * PI * i as f64) / (n - 1) as f64).cos();
        *hi = 0.5 * sinc * w;
        sum += *hi;
    }
    for hi in h.iter_mut() {
        *hi /= sum;
    }
    h
}

#[derive(Clone)]
struct Fir {
    h: Vec<f64>,
    buf: Vec<f64>,
    pos: usize,
}

impl Fir {
    fn new(h: &[f64]) -> Self {
        Self { h: h.to_vec(), buf: vec![0.0; h.len()], pos: 0 }
    }
    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }
    #[inline]
    fn push(&mut self, x: f64) {
        self.pos = if self.pos + 1 == self.buf.len() { 0 } else { self.pos + 1 };
        self.buf[self.pos] = x;
    }
    #[inline]
    fn out(&self) -> f64 {
        let n = self.buf.len();
        let mut acc = 0.0;
        let mut j = self.pos;
        for i in 0..n {
            acc += self.h[i] * self.buf[j];
            j = if j == 0 { n - 1 } else { j - 1 };
        }
        acc
    }
}

/// Curve `curve` at drive `u` (see sf-drive.js). `k` only for Classic.
#[inline]
pub fn shape(curve: usize, u: f64, k: f64) -> f64 {
    match curve {
        0 => {
            let x = u.clamp(-1.0, 1.0);
            ((3.0 + k) * x * (PI / 9.0)) / (PI + k * x.abs())
        }
        1 => u.tanh(),
        2 => u.clamp(-1.0, 1.0),
        3 => {
            if u >= 0.0 {
                1.0 - (-u).exp()
            } else {
                -0.7 * (1.0 - (u / 0.7).exp())
            }
        }
        4 => {
            if u >= 0.0 {
                u / (1.0 + u)
            } else {
                u / (1.0 - 1.5 * u)
            }
        }
        5 => u.sin(),
        6 => {
            let t = u.tanh();
            0.5 * t + 0.5 * t.abs()
        }
        7 => {
            let a = u + (0.15 * u * u) / (1.0 + u.abs());
            (2.0 / PI) * ((PI / 2.0) * a).atan()
        }
        _ => {
            let v = u * 3.0;
            let s = if v >= 0.0 { 1.0 - (-v).exp() } else { -0.6 * (1.0 - (v / 0.6).exp()) };
            let gate = if s.abs() < 0.05 { (s.abs() / 0.05) * s.abs() * sign(s) } else { s };
            (2.0 * gate).tanh() / 2f64.tanh()
        }
    }
}

/// JS Math.sign (0 stays 0).
#[inline]
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// [type, freq, Q, gain dB] per stage (type 0 HP, 1 LP, 2 peak).
const CAB_TABLE: [&[(u8, f64, f64, f64)]; CABS] = [
    &[],
    &[(0, 80.0, 0.71, 0.0), (2, 1200.0, 1.0, 3.0), (2, 2800.0, 1.5, 4.0), (1, 5500.0, 0.9, 0.0)],
    &[(0, 70.0, 0.9, 0.0), (2, 110.0, 1.2, 4.0), (2, 400.0, 1.0, -3.0), (2, 2200.0, 1.2, 3.0), (1, 4500.0, 1.0, 0.0)],
    &[(0, 40.0, 0.71, 0.0), (2, 80.0, 1.0, 3.0), (2, 700.0, 1.0, -2.0), (1, 3000.0, 0.71, 0.0)],
    &[(0, 300.0, 0.71, 0.0), (2, 1500.0, 0.8, 6.0), (1, 3500.0, 0.71, 0.0)],
];

fn biquad(t: u8, f: f64, q: f64, gain_db: f64, sr: f64) -> [f64; 5] {
    let w0 = (2.0 * PI * f.min(sr * 0.49)) / sr;
    let (cw, sw) = (w0.cos(), w0.sin());
    let alpha = sw / (2.0 * q);
    let (b0, b1, b2, a0, a1, a2) = match t {
        0 => ((1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
        1 => ((1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
        _ => {
            let a = 10f64.powf(gain_db / 40.0);
            (1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a)
        }
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/// 1 / the peak magnitude of the cascade over 20 Hz – 20 kHz (200 log
/// points) — the worklet's `cabNorm`.
fn cab_norm(coef: &[[f64; 5]], sr: f64) -> f64 {
    if coef.is_empty() {
        return 1.0;
    }
    let mut peak = 0.0f64;
    for i in 0..200 {
        let f = 20.0 * 1000f64.powf(i as f64 / 199.0);
        let w = (2.0 * PI * f.min(sr * 0.49)) / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let mut mag = 1.0;
        for c in coef {
            let nr = c[0] + c[1] * c1 + c[2] * c2;
            let ni = -(c[1] * s1 + c[2] * s2);
            let dr = 1.0 + c[3] * c1 + c[4] * c2;
            let di = -(c[3] * s1 + c[4] * s2);
            mag *= ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt();
        }
        if mag > peak {
            peak = mag;
        }
    }
    if peak > 0.0 { 1.0 / peak } else { 1.0 }
}

#[derive(Clone)]
struct Chan {
    up_a: Fir,
    dn_a: Fir,
    up_b: Fir,
    dn_b: Fir,
    dcx: f64,
    dcy: f64,
    bq: [[f64; 4]; MAX_STAGES],
    dry: [f64; LATENCY + 1],
}

pub struct DriveCore {
    sr: f64,
    amt: f64,
    mix: f64,
    curve_p: f64,
    cab_p: f64,
    dirty: bool,
    curve: usize,
    k: f64,
    drive: f64,
    trim: f64,
    cab_now: usize,
    coef: [[f64; 5]; MAX_STAGES],
    n_stages: usize,
    cab_gain: f64,
    wet: f64,
    dry_g: f64,
    dc_r: f64,
    ch: [Chan; 2],
    widx: usize,
}

impl DriveCore {
    pub fn new(sample_rate: f32) -> Self {
        let (ha, hb) = (halfband(UP_TAPS_A), halfband(UP_TAPS_B));
        let chan = Chan {
            up_a: Fir::new(&ha),
            dn_a: Fir::new(&ha),
            up_b: Fir::new(&hb),
            dn_b: Fir::new(&hb),
            dcx: 0.0,
            dcy: 0.0,
            bq: [[0.0; 4]; MAX_STAGES],
            dry: [0.0; LATENCY + 1],
        };
        Self {
            sr: sample_rate.max(1.0) as f64,
            amt: 0.4,
            mix: 1.0,
            curve_p: 0.0,
            cab_p: 0.0,
            dirty: true,
            curve: 0,
            k: 40.0,
            drive: 1.0,
            trim: 1.0,
            cab_now: usize::MAX,
            coef: [[0.0; 5]; MAX_STAGES],
            n_stages: 0,
            cab_gain: 1.0,
            wet: 1.0,
            dry_g: 0.0,
            dc_r: 0.0,
            ch: [chan.clone(), chan],
            widx: 0,
        }
    }

    pub fn reset(&mut self) {
        for c in self.ch.iter_mut() {
            c.up_a.reset();
            c.dn_a.reset();
            c.up_b.reset();
            c.dn_b.reset();
            c.dcx = 0.0;
            c.dcy = 0.0;
            c.bq = [[0.0; 4]; MAX_STAGES];
            c.dry = [0.0; LATENCY + 1];
        }
        self.widx = 0;
        self.dirty = true;
    }

    pub fn set_param(&mut self, key: &str, v: f64) {
        if !v.is_finite() {
            return;
        }
        match key {
            "amt" => self.amt = v,
            "mix" => self.mix = v,
            "curve" => self.curve_p = v,
            "cab" => self.cab_p = v,
            _ => return,
        }
        self.dirty = true;
    }

    fn recompute(&mut self) {
        self.dirty = false;
        let amt = self.amt.clamp(0.0, 1.0);
        self.curve = (self.curve_p as i64).clamp(0, CURVES as i64 - 1) as usize;
        self.k = amt * 100.0;
        self.drive = if self.curve == 0 { 1.0 } else { db(amt * 36.0) };
        self.trim = if self.curve == 0 { 1.0 } else { 0.5 };
        let cab = (self.cab_p as i64).clamp(0, CABS as i64 - 1) as usize;
        if cab != self.cab_now {
            self.cab_now = cab;
            for c in self.ch.iter_mut() {
                c.bq = [[0.0; 4]; MAX_STAGES];
            }
        }
        let stages = CAB_TABLE[cab];
        self.n_stages = stages.len();
        for (i, &(t, f, q, g)) in stages.iter().enumerate() {
            self.coef[i] = biquad(t, f, q, g, self.sr);
        }
        self.cab_gain = cab_norm(&self.coef[..self.n_stages], self.sr);
        let mix = self.mix.clamp(0.0, 1.0);
        self.wet = (mix * PI / 2.0).sin();
        self.dry_g = (mix * PI / 2.0).cos();
        self.dc_r = 1.0 - (2.0 * PI * 5.0) / self.sr;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.dirty {
            self.recompute();
        }
        let dlen = LATENCY + 1;
        let (cv, k, drive, trim, dc_r, wet, dry_g, ns, cab_gain) =
            (self.curve, self.k, self.drive, self.trim, self.dc_r, self.wet, self.dry_g, self.n_stages, self.cab_gain);
        for i in 0..l.len().min(r.len()) {
            let w = self.widx;
            let rd = if w >= LATENCY { w - LATENCY } else { w + dlen - LATENCY };
            self.widx = if w + 1 == dlen { 0 } else { w + 1 };
            for chn in 0..2 {
                let c = &mut self.ch[chn];
                let x = if chn == 0 { l[i] } else { r[i] } as f64;
                c.dry[w] = x;
                // drive + 4× curve
                let v = x * drive;
                c.up_a.push(v * 2.0);
                let a0 = c.up_a.out();
                c.up_a.push(0.0);
                let a1 = c.up_a.out();
                c.up_b.push(a0 * 2.0);
                let q0 = c.up_b.out();
                c.up_b.push(0.0);
                let q1 = c.up_b.out();
                c.up_b.push(a1 * 2.0);
                let q2 = c.up_b.out();
                c.up_b.push(0.0);
                let q3 = c.up_b.out();
                c.dn_b.push(shape(cv, q0, k));
                c.dn_b.push(shape(cv, q1, k));
                let d0 = c.dn_b.out();
                c.dn_b.push(shape(cv, q2, k));
                c.dn_b.push(shape(cv, q3, k));
                let d1 = c.dn_b.out();
                c.dn_a.push(d0);
                c.dn_a.push(d1);
                let mut y = c.dn_a.out() * trim;
                if cv != 0 {
                    let o = y - c.dcx + dc_r * c.dcy;
                    c.dcx = y;
                    c.dcy = o;
                    y = o;
                }
                // cabinet
                for s in 0..ns {
                    let co = self.coef[s];
                    let st = &mut c.bq[s];
                    let o = co[0] * y + co[1] * st[0] + co[2] * st[1] - co[3] * st[2] - co[4] * st[3];
                    st[1] = st[0];
                    st[0] = y;
                    st[3] = st[2];
                    st[2] = o;
                    y = o;
                }
                if ns > 0 {
                    y *= cab_gain;
                }
                let o = (y * wet + c.dry[rd] * dry_g) as f32;
                if chn == 0 {
                    l[i] = o;
                } else {
                    r[i] = o;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_is_bounded_and_finite() {
        for c in 0..CURVES {
            for i in -400..=400 {
                let u = i as f64 / 10.0;
                let y = shape(c, u, 40.0);
                assert!(y.is_finite() && y.abs() <= 1.0001, "curve {c} at {u}: {y}");
            }
        }
    }

    #[test]
    fn cabinets_pass_mids_and_cut_the_extremes() {
        let sr = 48_000.0f32;
        let tone = |hz: f64| -> f64 {
            let mut d = DriveCore::new(sr);
            d.set_param("curve", 2.0); // Hard
            d.set_param("amt", 0.0); // 0 dB drive: a quiet sine stays linear
            d.set_param("cab", 2.0); // Stack 4×12
            let n = 9600;
            let mut l: Vec<f32> = (0..n).map(|i| (0.1 * (2.0 * PI * hz * i as f64 / sr as f64).sin()) as f32).collect();
            let mut r = l.clone();
            d.process(&mut l, &mut r);
            let s = &l[4800..];
            (s.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / s.len() as f64).sqrt() / (0.1 * 0.5 / 2f64.sqrt())
        };
        let (lo, mid, hi) = (tone(30.0), tone(2000.0), tone(12_000.0));
        assert!(mid > 0.3 && mid <= 1.0 + 1e-9, "mids pass, normalised: {mid}");
        assert!(lo < 0.4 * mid && hi < 0.2 * mid, "lows {lo} / highs {hi} vs mids {mid}");
    }

    #[test]
    fn dry_is_latency_aligned() {
        let mut d = DriveCore::new(48_000.0);
        d.set_param("curve", 1.0);
        d.set_param("mix", 0.0);
        let mut l = vec![0.0f32; 64];
        l[0] = 1.0;
        let mut r = l.clone();
        d.process(&mut l, &mut r);
        assert!((l[LATENCY] - 1.0).abs() < 1e-6 && l[0].abs() < 1e-9);
    }
}

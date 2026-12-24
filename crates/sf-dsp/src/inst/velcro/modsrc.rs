//! Envelopes, LFOs and the compiled mod matrix.
use super::params::*;
use super::util::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Idle,
    Delay,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
}
#[derive(Clone, Copy)]
pub struct Env {
    pub stage: Stage,
    /// position in the stage, 0..1
    pub t: f32,
    pub v: f32,
    from: f32,
}
impl Env {
    pub fn new() -> Self {
        Self { stage: Stage::Idle, t: 0.0, v: 0.0, from: 0.0 }
    }
    pub fn start(&mut self) {
        self.stage = Stage::Delay;
        self.t = 0.0;
        self.from = self.v;
    }
    pub fn release(&mut self) {
        if !matches!(self.stage, Stage::Idle | Stage::Release) {
            self.stage = Stage::Release;
            self.t = 0.0;
            self.from = self.v;
        }
    }
    /// Advance `dt` seconds. `p` = this envelope's params, `scale` multiplies all times.
    pub fn tick(&mut self, p: &[f32], scale: f32, dt: f32) {
        let mut left = dt;
        for _ in 0..6 {
            let len = scale
                * match self.stage {
                    Stage::Idle => {
                        self.v = 0.0;
                        return;
                    }
                    Stage::Sustain => {
                        // glide to a moved sustain level
                        self.v += (p[E_S] - self.v) * (dt * 200.0).min(1.0);
                        return;
                    }
                    Stage::Delay => p[E_DLY],
                    Stage::Attack => p[E_A].max(0.0005),
                    Stage::Hold => p[E_H],
                    Stage::Decay => p[E_D].max(0.001),
                    Stage::Release => p[E_R].max(0.001),
                };
            let step = if len > 0.0 { left / len } else { f32::INFINITY };
            if self.t + step < 1.0 {
                self.t += step;
                break;
            }
            left = (left - (1.0 - self.t) * len).max(0.0);
            self.t = 0.0;
            self.stage = match self.stage {
                Stage::Delay => Stage::Attack,
                Stage::Attack => {
                    self.v = 1.0;
                    Stage::Hold
                }
                Stage::Hold => Stage::Decay,
                Stage::Decay => {
                    self.v = p[E_S];
                    Stage::Sustain
                }
                _ => {
                    self.v = 0.0;
                    self.from = 0.0;
                    Stage::Idle
                }
            };
            if left <= 0.0 {
                break;
            }
        }
        match self.stage {
            Stage::Attack => self.v = self.from + (1.0 - self.from) * curve(self.t, p[E_AC]),
            Stage::Hold => self.v = 1.0,
            Stage::Decay => self.v = 1.0 + (p[E_S] - 1.0) * curve(self.t, p[E_DC]),
            Stage::Release => self.v = self.from * (1.0 - curve(self.t, p[E_RC])),
            _ => {}
        }
    }
    pub fn position(&self) -> f32 {
        match self.stage {
            Stage::Idle => -1.0,
            Stage::Sustain => 4.0,
            s => (s as i32 - 1) as f32 + self.t.min(0.999),
        }
    }
}

const DIV_BEATS: [f32; 17] =
    [32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 3.0, 1.5, 0.75, 0.375, 4.0 / 3.0, 2.0 / 3.0, 1.0 / 3.0, 1.0 / 6.0];
pub fn div_beats(i: f32) -> f32 {
    DIV_BEATS[(i.max(0.0) as usize).min(16)]
}

#[derive(Default)]
pub struct LfoData {
    pub y: Option<Vec<f32>>,
    pub path: Option<(Vec<f32>, Vec<f32>)>,
}
#[derive(Clone, Copy, Default)]
pub struct Lfo {
    pub ph: f32,
    /// smoothed outputs, −1..1 before the rise amount
    pub x: f32,
    pub y: f32,
    /// rise 0..1
    pub amp: f32,
    t: f32,
    c: [f32; 3],
    fresh: bool,
}
impl Lfo {
    pub fn start(&mut self, p: &[f32], free: f32, rng: &mut Rng) {
        let keep = p[L_TRIG] as i32 == 2;
        self.ph = if keep { free } else { 0.0 };
        self.t = 0.0;
        self.amp = 0.0;
        self.fresh = true;
        self.c = [0.0; 3];
        match p[L_TYPE] as i32 {
            2 => self.c = [4.0 + rng.bi(), 5.0 + rng.bi(), 22.0],
            3 => self.c = [4.0 + rng.bi(), -3.0 + rng.bi(), 0.1],
            4 => self.c = [rng.bi(), rng.bi(), 0.0],
            _ => {}
        }
    }
    /// Cycles per second.
    pub fn rate(p: &[f32], scale: f32, bpm: f32) -> f32 {
        scale * if p[L_SYNC] > 0.5 { bpm / 60.0 / div_beats(p[L_DIV]) } else { p[L_RATE] }
    }
    pub fn tick(&mut self, p: &[f32], hz: f32, dt: f32, d: &LfoData, rng: &mut Rng) {
        self.t += dt;
        let dly = p[L_DLY];
        let run = self.t > dly;
        self.amp = if !run {
            0.0
        } else if p[L_RISE] > 0.0 {
            ((self.t - dly) / p[L_RISE]).min(1.0)
        } else {
            1.0
        };
        let mut wrap = false;
        let step = if run { hz * dt.min(self.t - dly) } else { 0.0 };
        self.ph += step;
        if self.ph >= 1.0 {
            wrap = true;
            if p[L_TRIG] as i32 == 1 {
                self.ph = 1.0; // Envelope: one pass
            } else {
                self.ph -= self.ph.floor();
            }
        }
        let env = p[L_TRIG] as i32 == 1;
        let ph = self.ph + p[L_PHASE];
        let ph = if env && self.ph >= 1.0 && p[L_PHASE] == 0.0 { 1.0 } else { ph - ph.floor() };
        let (x, y) = match p[L_TYPE] as i32 {
            1 => match &d.path {
                Some((a, b)) => (lut(a, ph) * 2.0 - 1.0, lut(b, ph) * 2.0 - 1.0),
                None => (sin1(ph + 0.25), sin1(ph)),
            },
            2 => {
                // time unit: roughly one orbit per cycle
                let mut h = (step * 0.75).min(0.4);
                while h > 0.0 {
                    let e = h.min(0.01);
                    let [a, b, c] = self.c;
                    self.c = [a + e * 10.0 * (b - a), b + e * (a * (28.0 - c) - b), c + e * (a * b - 8.0 / 3.0 * c)];
                    h -= e;
                }
                self.guard([4.0, 5.0, 22.0], 80.0);
                (self.c[0] / 20.0, (self.c[2] - 25.0) / 23.0)
            }
            3 => {
                let mut h = (step * 6.0).min(2.0);
                while h > 0.0 {
                    let e = h.min(0.04);
                    let [a, b, c] = self.c;
                    self.c = [a - e * (b + c), b + e * (a + 0.2 * b), c + e * (0.2 + c * (a - 5.7))];
                    h -= e;
                }
                self.guard([4.0, -3.0, 0.1], 60.0);
                (self.c[0] / 11.0, self.c[1] / 11.0)
            }
            4 => {
                if wrap && !(env && self.t > dt) || self.fresh {
                    self.c = [rng.bi(), rng.bi(), 0.0];
                }
                (self.c[0], self.c[1])
            }
            _ => {
                let f = |ph: f32| match p[L_SHAPE] as i32 {
                    0 => sin1(ph),
                    1 => 1.0 - 4.0 * ((ph + 0.75).fract() - 0.5).abs(),
                    2 => 2.0 * ph - 1.0,
                    3 => 1.0 - 2.0 * ph,
                    4 => {
                        if ph < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    5 => (ph * 8.0).floor().min(7.0) / 3.5 - 1.0,
                    _ => match &d.y {
                        Some(t) => lut(t, ph) * 2.0 - 1.0,
                        None => 1.0 - 4.0 * ((ph + 0.75).fract() - 0.5).abs(),
                    },
                };
                (f(ph), f((ph + 0.25).fract()))
            }
        };
        let k = if self.fresh || p[L_SMTH] <= 0.0 { 1.0 } else { 1.0 - (-dt / (p[L_SMTH] * p[L_SMTH] * 0.5)).exp() };
        self.x += (x.clamp(-1.0, 1.0) - self.x) * k;
        self.y += (y.clamp(-1.0, 1.0) - self.y) * k;
        self.fresh = false;
    }
    fn guard(&mut self, home: [f32; 3], lim: f32) {
        if !self.c.iter().all(|v| v.abs() < lim) {
            self.c = home;
        }
    }
}

#[derive(Clone, Copy)]
pub struct Route {
    pub slot: usize,
    pub src: usize,
    pub aux: usize,
    pub inv: bool,
    pub bip: bool,
    /// index into `Matrix::dst`
    pub di: usize,
}
/// Every matrix slot, and where slot `s` keeps its params (49–53 were appended).
pub const SLOTS: usize = MX_COUNT + MX2_COUNT;
pub const fn slot_at(s: usize) -> usize {
    if s < MX_COUNT {
        MX + s * MX_STRIDE
    } else {
        MX2 + (s - MX_COUNT) * MX_STRIDE
    }
}
/// The `M_*` field parameter `i` is, if it belongs to a slot.
pub fn slot_field(i: usize) -> Option<usize> {
    let within = |b: usize, n: usize| (b..b + n * MX_STRIDE).contains(&i).then(|| (i - b) % MX_STRIDE);
    within(MX, MX_COUNT).or_else(|| within(MX2, MX2_COUNT))
}
/// Sources with an amplifier: A B C noise sub, from `P_AMP_A`.
pub const AMPS: usize = 5;

pub struct Matrix {
    pub routes: Vec<Route>,
    pub dst: Vec<usize>,
    pub is_dst: Vec<bool>,
    pub dirty: bool,
    /// envelopes routed to each amplifier, as bits
    pub amp_env: [u16; AMPS],
    /// something other than the amplifiers is modulated
    pub others: bool,
}
impl Matrix {
    pub fn new() -> Self {
        Self { routes: Vec::with_capacity(SLOTS), dst: Vec::with_capacity(SLOTS), is_dst: vec![false; NP], dirty: true, amp_env: [0; AMPS], others: false }
    }
    /// Rebuild from base params (no allocation: capacities are fixed).
    pub fn compile(&mut self, p: &[f32]) {
        self.dirty = false;
        self.routes.clear();
        self.dst.clear();
        self.is_dst.fill(false);
        self.amp_env = [0; AMPS];
        self.others = false;
        for s in 0..SLOTS {
            let m = &p[slot_at(s)..][..MX_STRIDE];
            let d = m[M_DST];
            if m[M_ON] < 0.5 || m[M_SRC] < 1.0 || d < 0.0 || d as usize >= NP || PARAMS[d as usize].flags & 4 != 0 {
                continue;
            }
            let d = d as usize;
            let di = match self.dst.iter().position(|x| *x == d) {
                Some(i) => i,
                None => {
                    self.dst.push(d);
                    self.is_dst[d] = true;
                    self.dst.len() - 1
                }
            };
            match self.amp_env.get_mut(d.wrapping_sub(P_AMP_A)) {
                Some(bits) => {
                    for x in [m[M_SRC] as usize, m[M_AUX] as usize] {
                        if (1..=ENV_COUNT).contains(&x) {
                            *bits |= 1 << (x - 1);
                        }
                    }
                }
                None => self.others = true,
            }
            self.routes.push(Route { slot: s, src: m[M_SRC] as usize, aux: m[M_AUX] as usize, inv: m[M_INV] > 0.5, bip: m[M_POL] > 0.5, di });
        }
    }
    /// Evaluate every route into `out` (raw param values). `src(id, slot)` →
    /// (value, is bipolar).
    pub fn apply(&self, base: &[f32], out: &mut [f32], src: impl Fn(usize, usize) -> (f32, bool)) {
        let mut acc = [0.0f32; SLOTS];
        for (a, d) in acc.iter_mut().zip(&self.dst) {
            *a = to_norm(*d, base[*d]);
        }
        for r in &self.routes {
            let m = slot_at(r.slot);
            let amt = out[m + M_AMT];
            if amt == 0.0 {
                continue;
            }
            let (x, b) = src(r.src, r.slot);
            let v = match (r.bip, b) {
                (true, true) | (false, false) => x,
                (true, false) => 2.0 * x - 1.0,
                (false, true) => (x + 1.0) * 0.5,
            };
            let c = out[m + M_CRV];
            let v = if c == 0.0 { v } else { v.signum() * v.abs().powf(exp2(c * 3.0)) };
            let mut k = if r.bip { 0.5 } else { 1.0 };
            if r.aux > 0 {
                let (x, b) = src(r.aux, r.slot);
                let u = if b { (x + 1.0) * 0.5 } else { x };
                k *= if r.inv { 1.0 - u } else { u };
            }
            acc[r.di] += amt * v * k;
        }
        for (a, d) in acc.iter().zip(&self.dst) {
            out[*d] = from_norm(*d, fin(*a));
        }
    }
}

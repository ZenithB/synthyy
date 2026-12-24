//! Impulse responses, computed rather than recorded (project rule: no bundled
//! recordings). A source signal - early reflections of a real box-shaped room,
//! dense noise, a spring, or the user's own file - is split into 8 octave
//! bands, and each band gets its own decay time, start and level. That is what
//! makes a plate, a tiled chamber and a cathedral sound different, and it lets
//! every damping type act on every impulse, a loaded file included.
//!
//! Work is incremental: `gen` produces the next samples, so the audio thread
//! can rebuild an impulse a slice at a time.

use super::damp::Damp;
use crate::sample::SampleBuf;
use core::f32::consts::SQRT_2;

pub const BANDS: usize = 8;
const XO: [f32; BANDS - 1] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
pub const MID: [f32; BANDS] = [80.0, 180.0, 355.0, 710.0, 1400.0, 2800.0, 5600.0, 12000.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Plate(usize),
    Chamber(usize),
    Place(usize),
    User,
}

/// Everything an impulse depends on; a changed value means a rebuild.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spec {
    pub kind: Kind,
    pub decay: f32,
    pub space: f32,
    pub damp: Damp,
    pub diff: f32,
    pub sparse: bool,
    pub early: f32,
    pub mic: usize,
    pub horn: bool,
    pub rev: bool,
    /// changes with every loaded file
    pub file: u32,
}

/// How a space sounds: size in metres, decay time per band relative to the
/// Decay setting, level per band in dB.
struct Room {
    dim: [f32; 3],
    t: [f32; BANDS],
    db: [f32; BANDS],
}
const fn rm(dim: [f32; 3], t: [f32; BANDS], db: [f32; BANDS]) -> Room {
    Room { dim, t, db }
}
#[rustfmt::skip]
const PLATES: [Room; 4] = [
    // thin steel: bright, long top
    rm([0.0; 3], [1.10, 1.15, 1.10, 1.00, 0.95, 0.85, 0.70, 0.50], [-9.0, -5.0, -2.0, 0.0, 1.0, 2.0, 2.0, 0.0]),
    // warm: long low mids, soft top
    rm([0.0; 3], [1.35, 1.40, 1.25, 1.00, 0.80, 0.62, 0.45, 0.28], [-4.0, 0.0, 2.0, 1.0, 0.0, -1.5, -4.0, -8.0]),
    // tight: short lows, forward mids
    rm([0.0; 3], [0.55, 0.70, 0.90, 1.00, 1.05, 0.90, 0.65, 0.40], [-12.0, -7.0, -2.0, 1.0, 2.0, 1.0, -1.0, -4.0]),
    // dark, valve-like
    rm([0.0; 3], [1.50, 1.45, 1.20, 1.00, 0.70, 0.48, 0.32, 0.20], [-2.0, 1.0, 2.0, 1.0, -2.0, -5.0, -9.0, -15.0]),
];
#[rustfmt::skip]
const CHAMBERS: [Room; 3] = [
    // half tiled: low mids speak
    rm([6.4, 3.7, 2.9], [0.90, 1.15, 1.20, 1.05, 0.95, 0.80, 0.55, 0.32], [-6.0, 0.0, 2.0, 1.0, 0.0, -1.0, -3.0, -7.0]),
    // mirrored: hard and bright
    rm([4.6, 4.1, 3.2], [0.60, 0.75, 0.90, 1.00, 1.10, 1.10, 0.90, 0.60], [-12.0, -7.0, -3.0, 0.0, 2.0, 3.0, 3.0, 1.0]),
    // stone: small and dark
    rm([3.5, 2.7, 2.3], [1.30, 1.30, 1.15, 1.00, 0.70, 0.45, 0.28, 0.16], [-1.0, 2.0, 2.0, 0.0, -3.0, -6.0, -10.0, -16.0]),
];
const SPRING: usize = 8;
const OPEN: usize = 7;
#[rustfmt::skip]
const PLACES: [Room; 9] = [
    // studio room
    rm([7.2, 5.4, 3.1], [1.10, 1.05, 1.00, 1.00, 0.95, 0.90, 0.75, 0.50], [-3.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.0, -5.0]),
    // drum room
    rm([9.5, 7.0, 5.2], [1.25, 1.20, 1.05, 1.00, 0.95, 0.85, 0.65, 0.40], [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -2.0, -5.0]),
    // concert hall
    rm([44.0, 23.0, 17.0], [1.25, 1.15, 1.05, 1.00, 0.92, 0.75, 0.48, 0.24], [0.0, 1.0, 1.0, 0.0, -1.0, -3.0, -6.0, -12.0]),
    // cathedral
    rm([82.0, 34.0, 27.0], [1.30, 1.25, 1.10, 1.00, 0.80, 0.55, 0.32, 0.15], [1.0, 2.0, 1.0, 0.0, -2.0, -5.0, -9.0, -16.0]),
    // stairwell
    rm([3.2, 5.0, 15.0], [0.90, 1.00, 1.05, 1.00, 1.00, 0.90, 0.65, 0.38], [-5.0, -1.0, 1.0, 1.0, 1.0, 0.0, -2.0, -6.0]),
    // tunnel
    rm([75.0, 5.2, 4.4], [1.40, 1.30, 1.15, 1.00, 0.80, 0.58, 0.36, 0.18], [2.0, 3.0, 1.0, 0.0, -2.0, -4.0, -8.0, -14.0]),
    // water tank
    rm([10.0, 10.0, 8.0], [1.70, 1.60, 1.30, 1.00, 0.72, 0.46, 0.26, 0.12], [3.0, 4.0, 2.0, 0.0, -2.0, -5.0, -10.0, -18.0]),
    // open air: scattered echoes
    rm([60.0, 60.0, 30.0], [0.60, 0.70, 0.85, 1.00, 1.00, 0.80, 0.50, 0.25], [-12.0, -6.0, -2.0, 0.0, 1.0, 0.0, -4.0, -10.0]),
    // spring tank
    rm([0.0; 3], [0.60, 0.90, 1.05, 1.00, 1.00, 0.85, 0.40, 0.10], [-16.0, -5.0, 0.0, 1.0, 1.0, 0.0, -12.0, -30.0]),
];
const HORN: [f32; BANDS] = [-22.0, -11.0, -3.0, 1.0, 3.0, 3.0, -3.0, -12.0];

pub struct Rng(pub u32);
impl Rng {
    #[inline]
    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }
}

const STAGES: usize = 70;
const STEP: usize = 64;

/// One step of a state-variable filter on four signals: (low, band, high).
#[inline(always)]
fn svf4(z: &mut [[f32; 4]], g: f32, gd: f32, x: [f32; 4]) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let (mut l, mut b, mut h) = ([0.0; 4], [0.0; 4], [0.0; 4]);
    for i in 0..4 {
        h[i] = (x[i] - (SQRT_2 + g) * z[0][i] - z[1][i]) * gd;
        b[i] = g * h[i] + z[0][i];
        z[0][i] = g * h[i] + b[i];
        l[i] = g * b[i] + z[1][i];
        z[1][i] = g * b[i] + l[i];
    }
    (l, b, h)
}
/// Split a stereo sample into bands (24 dB/oct crossovers), scale each by `e`,
/// add up again. Bands already summed go through the allpass that matches each
/// later crossover, so with equal gains the result is flat.
#[inline(always)]
fn split(z: &mut [[[f32; 4]; 4]; BANDS - 1], g: &[f32; BANDS - 1], gd: &[f32; BANDS - 1], x: [f32; 2], e: &[f32; BANDS]) -> [f32; 2] {
    let (mut rest, mut sum) = (x, [0.0f32; 2]);
    for b in 0..BANDS - 1 {
        let (za, zb) = z[b].split_at_mut(2);
        let (l, m, h) = svf4(za, g[b], gd[b], [rest[0], rest[1], sum[0], sum[1]]);
        let ap = [l[2] - SQRT_2 * m[2] + h[2], l[3] - SQRT_2 * m[3] + h[3]];
        let (l, _, h) = svf4(zb, g[b], gd[b], [l[0], l[1], h[0], h[1]]);
        sum = [ap[0] + l[0] * e[b], ap[1] + l[1] * e[b]];
        rest = [h[2], h[3]];
    }
    [sum[0] + rest[0] * e[BANDS - 1], sum[1] + rest[1] * e[BANDS - 1]]
}

pub struct Builder {
    sr: f32,
    pub len: usize,
    pub at: usize,
    spec: Spec,
    rng: Rng,
    /// per second in dB/8.686 (natural log), per band
    rate: [f32; BANDS],
    gain: [f32; BANDS],
    onset: [f32; BANDS],
    attack: f32,
    /// two four-lane filters per border, see `split`
    z: [[[f32; 4]; 4]; BANDS - 1],
    g: [f32; BANDS - 1],
    gd: [f32; BANDS - 1],
    hp: [f32; 2],
    /// early reflections, up to ER_SEC
    er: [Vec<f32>; 2],
    er_gain: f32,
    noise: f32,
    /// seconds until the noise has taken over from the reflections
    mix_at: f32,
    /// noise pulses per sample (1 = every sample)
    dens: f32,
    natural: f32,
    ap: [[f32; STAGES]; 2],
    loops: [Vec<f32>; 2],
    lw: usize,
    /// energy as music hears it: weighted like pink noise, 1 per unit of a
    /// flat impulse
    pub energy: f32,
    pk: [[f32; 3]; 2],
    pk_norm: f32,
}
/// Pink (-3 dB/oct) weighting.
#[inline]
pub fn pink(z: &mut [f32; 3], x: f32) -> f32 {
    z[0] = 0.997_65 * z[0] + x * 0.099_046;
    z[1] = 0.963 * z[1] + x * 0.296_516_4;
    z[2] = 0.57 * z[2] + x * 1.052_691_3;
    z[0] + z[1] + z[2] + x * 0.1848
}
const ER_SEC: f32 = 0.35;

impl Builder {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            len: 0,
            at: 0,
            spec: Spec {
                kind: Kind::Plate(0),
                decay: 0.0,
                space: 0.0,
                damp: Damp::default(),
                diff: 0.0,
                sparse: false,
                early: 0.0,
                mic: 0,
                horn: false,
                rev: false,
                file: 0,
            },
            rng: Rng(1),
            rate: [0.0; BANDS],
            gain: [1.0; BANDS],
            onset: [0.0; BANDS],
            attack: 0.0,
            z: [[[0.0; 4]; 4]; BANDS - 1],
            g: core::array::from_fn(|i| {
                libm::tanf(core::f32::consts::PI * (XO[i] / sr).min(0.45))
            }),
            gd: core::array::from_fn(|i| {
                let g = libm::tanf(core::f32::consts::PI * (XO[i] / sr).min(0.45));
                1.0 / (1.0 + SQRT_2 * g + g * g)
            }),
            hp: [0.0; 2],
            er: core::array::from_fn(|_| vec![0.0; (ER_SEC * sr) as usize + 2]),
            er_gain: 0.0,
            noise: 0.0,
            mix_at: 0.0,
            dens: 1.0,
            natural: 1.0,
            ap: [[0.0; STAGES]; 2],
            loops: core::array::from_fn(|_| vec![0.0; (0.06 * sr) as usize]),
            lw: 0,
            energy: 0.0,
            pk: [[0.0; 3]; 2],
            pk_norm: {
                let mut z = [0.0; 3];
                1.0 / (0..20_000).map(|i| pink(&mut z, if i == 0 { 1.0 } else { 0.0 })).map(|v| v * v).sum::<f32>()
            },
        }
    }
    pub fn spec(&self) -> &Spec {
        &self.spec
    }
    /// Drop the impulse being built; the next one starts from nothing.
    pub fn cancel(&mut self) {
        self.at = 0;
        self.len = 0;
        self.spec.decay = -1.0;
    }
    pub fn done(&self) -> bool {
        self.at >= self.len
    }

    /// Begin a new impulse. `natural` is the user file's own decay time.
    pub fn start(&mut self, s: Spec, file: Option<&SampleBuf>, natural: f32, cap: usize) {
        self.spec = s;
        self.at = 0;
        self.energy = 0.0;
        self.pk = [[0.0; 3]; 2];
        self.rng = Rng(0x9E37_79B9);
        self.z = [[[0.0; 4]; 4]; BANDS - 1];
        self.hp = [0.0; 2];
        self.natural = natural.max(0.02);
        self.dens = if s.sparse { (1100.0 / self.sr).min(1.0) } else { 1.0 };
        self.onset = [0.0; BANDS];
        self.attack = 0.0;
        self.er_gain = 0.0;
        self.noise = 1.0;
        self.mix_at = 0.0;
        let stretch = libm::powf(2.0, (s.space - 0.5) * 2.0);
        let m: [f32; BANDS] = core::array::from_fn(|b| s.damp.at(MID[b]));
        if s.kind == Kind::User {
            // the file's own decay is already in it: only the difference is applied
            let want = self.natural * stretch;
            for b in 0..BANDS {
                self.rate[b] = 6.9078 * (1.0 / (want * s.decay * m[b]).max(0.01) - 1.0 / want);
                self.gain[b] = 1.0;
            }
            let secs = file.map_or(0.0, |f| f.duration() as f32) * stretch;
            // a shortened impulse needs no silent end
            let secs = if s.decay < 1.0 { secs.min(want * s.decay * 1.3 + 0.05) } else { secs };
            self.len = ((secs * self.sr) as usize).clamp(1, cap);
            return;
        }
        let r = match s.kind {
            Kind::Plate(i) => &PLATES[i.min(PLATES.len() - 1)],
            Kind::Chamber(i) => &CHAMBERS[i.min(CHAMBERS.len() - 1)],
            Kind::Place(i) => &PLACES[i.min(PLACES.len() - 1)],
            Kind::User => unreachable!(),
        };
        let mut longest = 0.0f32;
        for b in 0..BANDS {
            let t = (s.decay * r.t[b] * m[b]).max(0.03);
            self.rate[b] = 6.9078 / t;
            let db = r.db[b] + if s.horn && !matches!(s.kind, Kind::Plate(_)) { HORN[b] } else { 0.0 };
            self.gain[b] = libm::powf(10.0, db / 20.0);
            // quiet bands need not run to their own -60 dB
            longest = longest.max(t * (1.0 + db.min(0.0) / 60.0));
        }
        self.len = ((longest * self.sr) as usize).clamp(HEAD_MIN, cap);
        match s.kind {
            Kind::Plate(_) => {
                // bending waves: high frequencies cross the steel first
                for b in 0..BANDS {
                    self.onset[b] = 0.0012 * stretch * libm::sqrtf(4000.0 / MID[b]);
                }
                self.attack = 0.001 + 0.012 * s.diff * s.diff * stretch;
            }
            Kind::Place(SPRING) => {
                self.ap = [[0.0; STAGES]; 2];
                self.loops.iter_mut().for_each(|l| l.fill(0.0));
                self.lw = 0;
            }
            _ => self.reflections(r, stretch),
        }
    }

    /// Mirror-image reflections of a box room, for a spaced pair of mics.
    fn reflections(&mut self, r: &Room, stretch: f32) {
        const C: f32 = 343.0;
        let s = self.spec;
        let d = r.dim.map(|v| v * stretch);
        let vol = d[0] * d[1] * d[2];
        let src = [d[0] * 0.21, d[1] * 0.37, d[2] * 0.43];
        let mx = [0.40, 0.63, 0.94][s.mic.min(2)];
        let direct = [1.0, 0.4, 0.08][s.mic.min(2)];
        let gap = (d[1] * 0.16).min(2.2);
        let mics = [[d[0] * mx, d[1] * 0.56 - gap, d[2] * 0.52], [d[0] * mx * 0.985, d[1] * 0.56 + gap, d[2] * 0.52]];
        let dist = |p: [f32; 3], m: &[f32; 3]| libm::sqrtf((p[0] - m[0]).powi(2) + (p[1] - m[1]).powi(2) + (p[2] - m[2]).powi(2)).max(0.3);
        let first = dist(src, &mics[0]).min(dist(src, &mics[1])) / C;
        for e in &mut self.er {
            e.fill(0.0);
        }
        // when reflections are too dense to tell apart
        let mixing = (0.0022 * libm::sqrtf(vol) + 0.008).min(ER_SEC * 0.6);
        self.mix_at = mixing;
        let last = self.er[0].len() - 2;
        let open = s.kind == Kind::Place(OPEN);
        const N: i32 = 5;
        for nx in -N..=N {
            for ny in -N..=N {
                for nz in -N..=N {
                    let im = |n: i32, l: f32, p: f32| if n & 1 == 0 { n as f32 * l + p } else { (n + 1) as f32 * l - p };
                    let p = [im(nx, d[0], src[0]), im(ny, d[1], src[1]), im(nz, d[2], src[2])];
                    let order = nx.abs() + ny.abs() + nz.abs();
                    // random sign past the first bounce: no comb, no low hump
                    let sign = if order < 2 || self.rng.roll() > 0.0 { 1.0 } else { -1.0 };
                    let wall = libm::powf(if open { 0.55 } else { 0.93 }, order as f32);
                    let skip = open && order > 0 && self.rng.roll() > 0.3;
                    for (m, e) in mics.iter().zip(&mut self.er) {
                        let r = dist(p, m);
                        let t = (r / C - first) * self.sr;
                        if skip || t < 0.0 || t as usize >= last {
                            continue;
                        }
                        let sec = t / self.sr;
                        // hand over to the noise tail around the mixing time
                        let hand = (2.0 - sec / mixing).clamp(0.0, 1.0);
                        let a = sign * wall * hand / r * if order == 0 { direct } else { 1.0 };
                        let (i, f) = (t as usize, t - libm::floorf(t));
                        e[i] += a * (1.0 - f);
                        e[i + 1] += a * f;
                    }
                }
            }
        }
        // the noise continues at the reflections' own energy density
        self.noise = libm::sqrtf(3.0 * 4.0 * core::f32::consts::PI * C / (vol * self.sr));
        if open {
            self.dens = 45.0 / self.sr;
            self.noise *= 0.5;
        }
        self.er_gain = (2.0 * s.early).min(1.0) * (1.0 - 0.65 * s.diff);
        self.noise *= (2.0 - 2.0 * s.early).min(1.0);
        self.attack = 0.03 * s.diff * s.diff * stretch * if vol > 2000.0 { 2.0 } else { 0.5 };
    }

    #[inline]
    fn spring(&mut self, c: usize) -> f32 {
        // echoes round the spring, spread into a chirp a little more each lap
        let n = self.loops[c].len();
        let secs = (0.036 + 0.005 * c as f32) * libm::powf(2.0, self.spec.space - 0.5);
        let d = ((secs * self.sr) as usize).clamp(1, n - 1);
        let fb = self.loops[c][(self.lw + n - d) % n];
        let mut x = if self.at == 0 { 24.0 } else { 0.0 } + self.rng.roll() * 0.012 + fb * -0.97;
        for s in &mut self.ap[c] {
            let y = *s + 0.62 * x;
            *s = x - 0.62 * y;
            x = y;
        }
        self.loops[c][self.lw] = x;
        x
    }

    /// The next samples of the impulse, replacing `l`/`r`.
    pub fn gen(&mut self, l: &mut [f32], r: &mut [f32], file: Option<&SampleBuf>) {
        let mut o = 0;
        let sr = self.sr;
        let user = self.spec.kind == Kind::User;
        let springy = self.spec.kind == Kind::Place(SPRING);
        let ratio = file.map_or(1.0, |f| f.sample_rate / sr) as f64 / libm::pow(2.0, (self.spec.space as f64 - 0.5) * 2.0);
        while o < l.len() {
            let n = STEP.min(l.len() - o);
            if self.done() {
                l[o..o + n].fill(0.0);
                r[o..o + n].fill(0.0);
                o += n;
                continue;
            }
            // impulse time of this step, running backwards when reversed
            let place = |i: usize| if self.spec.rev { self.len as f32 - 1.0 - i as f32 } else { i as f32 };
            let (t0, t1) = (place(self.at).max(0.0) / sr, place(self.at + n).max(0.0) / sr);
            let env = |t: f32, b: usize| {
                let u = t - self.onset[b];
                if u < 0.0 {
                    return 0.0;
                }
                let rise = if self.attack > 1e-5 { (u / self.attack).min(1.0) } else { 1.0 };
                self.gain[b] * rise * libm::expf((-self.rate[b] * t).min(2.0))
            };
            let e0: [f32; BANDS] = core::array::from_fn(|b| env(t0, b));
            let de: [f32; BANDS] = core::array::from_fn(|b| (env(t1, b) - e0[b]) / n as f32);
            // an untouched recording passes through bit for bit
            let plain = user && self.rate.iter().all(|r| r.abs() < 1e-3);
            let amp = if self.dens < 1.0 { self.noise * libm::sqrtf(1.0 / self.dens) } else { self.noise };
            for i in 0..n {
                let k = self.at;
                let mut x = [0.0f32; 2];
                if k < self.len {
                    let j = if self.spec.rev { self.len - 1 - k } else { k };
                    if user {
                        if let Some(f) = file {
                            let (a, b) = f.read_lin(j as f64 * ratio);
                            x = [a, b];
                        }
                    } else if springy {
                        x = [self.spring(0), self.spring(1)];
                        self.lw = (self.lw + 1) % self.loops[0].len();
                    } else {
                        let ramp = if self.mix_at > 0.0 { (j as f32 / (sr * self.mix_at) - 0.35).clamp(0.0, 1.0) } else { 1.0 };
                        for (c, x) in x.iter_mut().enumerate() {
                            let v = self.rng.roll();
                            let hit = self.dens >= 1.0 || self.rng.roll().abs() < self.dens;
                            *x = if hit { v * amp * ramp } else { 0.0 };
                            if self.er_gain > 0.0 && j < self.er[c].len() {
                                *x += self.er[c][j] * self.er_gain;
                            }
                        }
                    }
                    // short fade so the cut end never clicks
                    let left = self.len - k;
                    let edge = (self.len / 16).max(1);
                    if left < edge {
                        let g = left as f32 / edge as f32;
                        x = [x[0] * g, x[1] * g];
                    }
                }
                self.at += 1;
                let mut y = if plain {
                    x
                } else {
                    let e: [f32; BANDS] = core::array::from_fn(|b| e0[b] + de[b] * i as f32);
                    split(&mut self.z, &self.g, &self.gd, x, &e)
                };
                for c in 0..2 {
                    if !user {
                        // no rumble below hearing
                        self.hp[c] += (y[c] - self.hp[c]) * (180.0 / sr);
                        y[c] -= self.hp[c];
                    }
                    let w = pink(&mut self.pk[c], y[c]);
                    self.energy += w * w * self.pk_norm;
                }
                l[o + i] = y[0];
                r[o + i] = y[1];
            }
            o += n;
        }
    }
}
const HEAD_MIN: usize = 512;

/// Decay time of a recording: a straight line through its falling energy
/// between -5 and -25 dB (the usual T20 measure).
pub fn measure(s: &SampleBuf) -> f32 {
    let n = s.frames();
    let e = |i: usize| (s.l[i] * s.l[i] + s.r.get(i).map_or(0.0, |v| v * v)) as f64;
    let total: f64 = (0..n).map(e).sum();
    if total <= 0.0 {
        return 1.0;
    }
    let (mut left, mut a, mut b) = (total, None, n);
    for i in 0..n {
        let db = 10.0 * libm::log10((left / total).max(1e-12));
        if a.is_none() && db < -5.0 {
            a = Some(i);
        }
        if db < -25.0 {
            b = i;
            break;
        }
        left -= e(i);
    }
    let secs = (b - a.unwrap_or(0).min(b)) as f32 / s.sample_rate.max(1.0);
    (secs * 3.0).clamp(0.02, 20.0)
}

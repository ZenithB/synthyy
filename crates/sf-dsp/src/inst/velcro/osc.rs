//! Oscillators: per-synth shared data (tables, samples), per-voice unison
//! state, warps, plus the sub and noise generators.
use super::params::*;
use super::sampler::*;
use super::tables::*;
use super::util::*;
use std::f32::consts::TAU;

// Warp indices (src/audio/velcro/params.ts WARPS)
const W_SYNC: usize = 1;
const W_ODDEVEN: usize = 16;
const W_LPF: usize = 17;
const W_HPF: usize = 18;
const W_SHAPE: usize = 19;
const W_FM: usize = 33;
const W_PD: usize = 40;
const W_AM: usize = 47;
const W_RM: usize = 52;
const W_END: usize = 57;

/// Modulator signals: 0–2 osc A–C, 3 noise, 4 sub, 5–6 filters.
pub struct Mods {
    pub buf: [[f32; VSEG]; 7],
    pub last: [f32; 7],
    /// Feedback patch: render sample by sample from `last`.
    pub cyc: bool,
}
/// Which modulator a warp listens to.
pub fn warp_src(w: usize) -> Option<usize> {
    match w {
        W_FM..W_PD => Some(w - W_FM),
        W_PD..W_AM => Some(w - W_PD),
        W_AM..W_RM => Some(w - W_AM),
        W_RM..W_END => Some(w - W_RM),
        _ => None,
    }
}

pub struct Zone {
    pub slot: usize,
    pub root: f32,
    pub lo: f32,
    pub hi: f32,
    pub vlo: f32,
    pub vhi: f32,
}
pub struct OscShared {
    pub tabs: [Table; 2],
    pub cur: usize,
    /// Set for the one segment after a table swap (voices crossfade).
    pub swap: bool,
    /// Table being shown, table being built: id 0–23, 24 custom, −1 none.
    pub have: i32,
    building: i32,
    next: usize,
    target: usize,
    pub wtn: f32,
    pub smp: [Option<Smp>; 16],
    pub zones: Vec<Zone>,
    pub remap: [Vec<f32>; 2],
    pub ana: Analysis,
}
impl OscShared {
    pub fn new() -> Self {
        Self {
            tabs: [Table::new(), Table::new()],
            cur: 0,
            swap: false,
            have: -1,
            building: -1,
            next: 0,
            target: 0,
            wtn: 0.0,
            smp: Default::default(),
            zones: vec![],
            remap: [default_remap(), default_remap()],
            ana: Analysis::new(),
        }
    }
    /// (cycles, source frames per cycle) of the custom table.
    fn custom_shape(&self) -> (usize, f64) {
        let Some(s) = self.smp[0].as_ref().filter(|s| s.len() >= 8) else { return (0, 1.0) };
        let n = s.len() as f64;
        // tables are stored as 2048-sample cycles at 44.1 kHz and may have been
        // resampled since; the total was rounded, so an even split would drift
        let exact = 2048.0 * s.buf.sample_rate as f64 / 44100.0;
        let exact = if exact.is_finite() && exact >= 4.0 { exact } else { 2048.0 };
        let f = if self.wtn >= 1.0 { self.wtn as f64 } else { (n / exact).round() };
        let f = f.clamp(1.0, MAX_FRAMES as f64).min((n / 4.0).floor());
        (f as usize, if (exact * f - n).abs() < 2.0 { exact } else { n / f })
    }
    fn custom_frames(&self) -> usize {
        self.custom_shape().0
    }
    /// Control path: make room for the custom table in both buffers.
    pub fn reserve(&mut self) {
        let f = self.custom_frames();
        for t in &mut self.tabs {
            t.reserve(f);
        }
    }
    /// The custom table's source changed: rebuild when it is selected.
    pub fn touch_custom(&mut self) {
        if self.have == WT_COUNT as i32 {
            self.have = -1;
        }
        self.building = -1;
    }
    pub fn settled(&self, want: i32) -> bool {
        self.have == want
    }
    /// Build the next frame of table `want`; swaps when complete.
    pub fn build(&mut self, want: i32, w: &mut Work) {
        if self.have == want {
            self.building = -1;
            return;
        }
        if self.building != want {
            self.building = want;
            self.next = 0;
            self.target = if want < WT_COUNT as i32 { FACTORY_FRAMES } else { self.custom_frames() };
        }
        let cycle = self.custom_shape().1;
        let t = &mut self.tabs[1 - self.cur];
        if self.target == 0 || t.data.len() < self.target * FRAME {
            // no custom sample yet: a sine keeps the oscillator audible
            w.factory(t, 0, 0);
            self.target = 1;
            self.next = 1;
        } else if want < WT_COUNT as i32 {
            w.factory(t, want as usize, self.next);
            self.next += 1;
        } else if let Some(s) = &self.smp[0] {
            w.custom(t, &s.buf.l, &s.buf.r, cycle, self.next);
            self.next += 1;
        }
        if self.next >= self.target {
            t.frames = self.target;
            self.cur = 1 - self.cur;
            self.have = want;
            self.building = -1;
            self.swap = true;
        }
    }
}
/// Remap graph when nothing is drawn: a smooth S.
pub fn default_remap() -> Vec<f32> {
    (0..=LUT)
        .map(|i| {
            let x = i as f32 / LUT as f32;
            x * x * (3.0 - 2.0 * x)
        })
        .collect()
}

#[derive(Clone, Copy, Default)]
struct Uv {
    ph: u32,
    /// frequency ratio, spread position −1..1, per-note random −1..1
    rat: f32,
    dw: f32,
    rnd: f32,
    g: [f32; 2],
    dg: [f32; 2],
    tg: [f32; 2],
    inc: f32,
    pos0: f32,
    pos1: f32,
    b: [[f32; 2]; 2], // warp coefficient: [warp][from, to]
    a: [f32; 2],
    lv: usize,
    lw: f32,
    // sampler
    sp: f64,
    dir: f64,
    done: bool,
    st: [[[f32; 2]; 2]; 2], // warp filters [warp][ch][pole]
}

pub struct OscVoice {
    uv: [Uv; 16],
    n: usize,
    key: [f32; 7],
    m: [[f32; VSEG]; 2],
    ms: [f32; 2],
    amt: [[f32; 2]; 2],
    w: [usize; 2],
    v: [f32; 2],
    hz: f32,
    fresh: bool,
    dc: [f32; 2],
    pub zone: Option<usize>,
    pub zroot: f32,
    pub grain: Granular,
    pub spec: Spectral,
}
pub struct OscCx<'a> {
    pub sh: &'a OscShared,
    pub sr: f32,
    pub seg: usize,
    pub released: bool,
    pub fft: &'a Fft,
}

/// The single number each warp needs per sample.
fn wcoef(ty: usize, a: f32, v: f32, inc: f32) -> f32 {
    match ty {
        W_SYNC => 1.0 + a * a * 15.0,
        2 | 6 => exp2(-4.0 * a * (1.0 + v)),
        3 | 7 => exp2(4.0 * a * (1.0 + v)),
        4 | 8 => exp2((0.5 - a) * 8.0 * (1.0 + v)),
        5 => 1.0 / (1.0 - 0.96 * a),
        15 => 512.0 * exp2(-8.0 * a),
        W_LPF => 1.0 - (-TAU * inc * 512.0 * exp2(-9.0 * a)).exp(),
        W_HPF => 1.0 - (-TAU * inc * 0.2 * exp2(9.0 * a)).exp(),
        W_SHAPE..W_FM => 1.0 + a * a * 30.0,
        _ => a,
    }
}
/// How much a warp raises the bandwidth (mip choice).
fn wband(ty: usize, b: f32, a: f32) -> f32 {
    match ty {
        W_SYNC | 5 => b,
        2..=4 | 6..=8 => b.max(1.0 / b).sqrt(),
        10 => 1.0 + a,
        11..=14 => 1.0 + a,
        W_FM..W_AM => 1.0 + 4.0 * a * a,
        W_AM..W_END => 1.0 + 0.3 * a,
        _ => 1.0,
    }
}
#[inline]
fn squeeze(x: f32, b: f32) -> f32 {
    x / (x + (1.0 - x) * b).max(1e-6)
}
/// Phase warps: 0..1 → 0..1; may scale the amplitude.
#[inline]
fn pwarp(ty: usize, p: f32, b: f32, a: f32, v: f32, g: &[f32], amp: &mut f32) -> f32 {
    match ty {
        W_SYNC => {
            *amp *= 1.0 - v * p;
            (p * b).fract()
        }
        2..=4 => {
            let x = 2.0 * p - 1.0;
            0.5 + 0.5 * x.signum() * squeeze(x.abs(), b)
        }
        5 => {
            let q = p * b;
            if q < 1.0 {
                q
            } else {
                v * 0.5
            }
        }
        6..=8 => squeeze(p, b),
        9 => {
            let q = p + v * 0.5;
            if q - q.floor() > 1.0 - a * 0.5 {
                *amp = -*amp;
            }
            p
        }
        10 => {
            let c = 0.5 + 0.45 * v;
            lerp(p, if p < c { p / c } else { (1.0 - p) / (1.0 - c) }, a)
        }
        11 => {
            let q = (p + v).fract();
            lerp(p, p + lut(g, q) - q, a)
        }
        12 => {
            let q = (p + v).fract();
            let y = if q < 0.5 { 0.5 * lut(g, 2.0 * q) } else { 1.0 - 0.5 * lut(g, 2.0 - 2.0 * q) };
            lerp(p, p + y - q, a)
        }
        13 => p + a * 0.6 * sin1(p * (1.0 + (v * 3.0).round())),
        14 => {
            let q = (p + v).fract() * 4.0;
            let k = q.floor();
            lerp(p, p + (k + lut(g, q - k) - q) * 0.25, a)
        }
        15 => {
            let q = p * b;
            let k = q.floor();
            let f = q - k;
            (k + f * v) / b
        }
        _ => p,
    }
}
/// Amplitude-domain warps, after the table/sample read.
#[inline]
fn post(ty: usize, s: f32, b: f32, a: f32, v: f32, m: f32, st: &mut [f32; 2]) -> f32 {
    match ty {
        W_LPF => {
            st[0] += (s - st[0]) * b;
            st[1] += (st[0] - st[1]) * b;
            lerp(st[1], st[0], v)
        }
        W_HPF => {
            st[0] += (s - st[0]) * b;
            let h = s - st[0];
            st[1] += (h - st[1]) * b;
            lerp(h - st[1], h, v)
        }
        W_SHAPE..W_FM => {
            let k = ty - W_SHAPE;
            let bias = v * 0.5;
            let y = shape(k, (s + bias) * b, b) - shape(k, bias * b, b);
            lerp(s, y, (a * 12.0).min(1.0))
        }
        W_AM..W_RM => s * (1.0 - a * 0.5 * (1.0 - m)),
        W_RM..W_END => s * lerp(1.0, m, a),
        _ => s,
    }
}

impl OscVoice {
    pub fn new() -> Self {
        Self {
            uv: [Uv::default(); 16],
            n: 1,
            key: [f32::NAN; 7],
            m: [[0.0; VSEG]; 2],
            ms: [0.0; 2],
            amt: [[0.0; 2]; 2],
            w: [0; 2],
            v: [0.0; 2],
            hz: 0.0,
            fresh: true,
            dc: [0.0; 2],
            zone: None,
            zroot: 60.0,
            grain: Granular::new(),
            spec: Spectral::new(),
        }
    }
    /// Key-on. `note`/`vel` (0..127) pick the multisample zone.
    pub fn start(&mut self, sh: &OscShared, p: &[f32], note: f32, vel: f32, rng: &mut Rng) {
        for u in &mut self.uv {
            u.rnd = rng.bi();
            u.ph = ((p[O_PHASE] + p[O_RAND] * rng.uni()).fract() * 4_294_967_000.0) as u32;
            u.st = [[[0.0; 2]; 2]; 2];
            u.done = false;
        }
        self.key = [f32::NAN; 7];
        self.fresh = true;
        self.ms = [0.0; 2];
        self.dc = [0.0; 2];
        self.zone = Some(0);
        self.zroot = p[O_ROOT];
        let ty = p[O_TYPE] as i32;
        if ty == 2 && !sh.zones.is_empty() {
            let hit = sh.zones.iter().find(|z| z.lo <= note && note <= z.hi && z.vlo <= vel && vel <= z.vhi && sh.smp[z.slot].is_some());
            self.zone = hit.map(|z| z.slot);
            if let Some(z) = hit {
                self.zroot = z.root;
            }
        }
        let Some(s) = self.zone.and_then(|z| sh.smp[z].as_ref()) else { return };
        let n = s.len();
        match ty {
            1 | 2 => {
                let g = region(p, n);
                let mode = p[O_LOOP] as i32;
                let off = p[O_SPOS] as f64 * (g.en - g.st);
                for (i, u) in self.uv.iter_mut().enumerate() {
                    u.dir = if mode == 2 { -1.0 } else { 1.0 };
                    u.sp = if mode == 2 || (mode == 0 && p[O_SCAN] < 0.0) {
                        (g.en - 1.0 - off).max(g.st)
                    } else if mode == 5 {
                        g.ls
                    } else {
                        (g.st + off).min(g.en - 1.0)
                    };
                    // decorrelate unison copies a little when phases are random
                    if i > 0 {
                        u.sp += p[O_RAND] as f64 * (u.rnd * 0.5 + 0.5) as f64 * 0.002 * s.buf.sample_rate as f64;
                        u.sp = u.sp.min(g.en - 1.0);
                    }
                }
            }
            3 => self.grain.start(p, n),
            4 => self.spec.start(p, n),
            _ => {}
        }
    }
    fn unison(&mut self, p: &[f32]) {
        let k = [p[O_UNI], p[O_DET], p[O_BLEND], p[O_UMODE], p[O_USTK], p[O_UWID], p[O_URNG]];
        if k == self.key {
            return;
        }
        self.key = k;
        let n = (p[O_UNI] as usize).clamp(1, 16);
        let grown = n > self.n;
        self.n = n;
        let half = (n - 1) as f32 * 0.5;
        let spread = p[O_URNG] * 0.5 * p[O_DET] * p[O_DET];
        let side = (p[O_BLEND] / 0.75).min(1.0);
        let mid = ((1.0 - p[O_BLEND]) * 4.0).min(1.0);
        let stk = p[O_USTK] as usize;
        let mut sum = 0.0;
        for i in 0..n {
            let u = &mut self.uv[i];
            let x = if n > 1 { (i as f32 - half) / half } else { 0.0 };
            u.dw = x;
            let a = x.abs();
            let st = match p[O_UMODE] as usize {
                0 => x * spread,
                1 => x.signum() * a.powf(1.6) * (0.92 + 0.08 * (i as f32 * 2.4).sin()) * spread,
                2 => x.signum() * a * a * a * spread,
                3 => x.signum() * (1.0 - (1.0 - a) * (1.0 - a)) * spread,
                4 => u.rnd * spread * f32::from(n > 1),
                5 => 12.0 * (1.0 + i as f32).log2() * p[O_DET],
                _ => (x * p[O_URNG] * 0.5 * p[O_DET]).round(),
            };
            let centre = (i as f32 - half).abs() < 0.6;
            let oct = match stk {
                1..=3 => (i % (stk + 1)) as f32 * 12.0,
                4..=6 => {
                    let j = i % (2 * (stk - 3) + 1);
                    (j / 2) as f32 * 12.0 + if j % 2 == 1 { 7.0 } else { 0.0 }
                }
                7 if centre => -12.0,
                8 if centre => -24.0,
                _ => 0.0,
            };
            u.rat = exp2((st + oct) / 12.0);
            let g = if n == 1 {
                1.0
            } else if centre {
                mid
            } else {
                side
            };
            sum += g * g;
            // alternate sides so detune and pan are not correlated
            let pan = x * p[O_UWID] * if (i.min(n - 1 - i)) % 2 == 0 { 1.0 } else { -1.0 };
            u.tg = [g * (1.0 - pan).min(1.0 + 0.2 * -pan), g * (1.0 + pan).min(1.0 + 0.2 * pan)];
        }
        let norm = 1.0 / sum.max(0.05).sqrt();
        for u in &mut self.uv[..n] {
            u.tg = [u.tg[0] * norm, u.tg[1] * norm];
        }
        if grown && !self.fresh {
            for u in &mut self.uv[..n] {
                if u.done {
                    u.done = false;
                }
            }
        }
    }
    /// Set the ramps for the coming segment. `hz` = pitch of this oscillator.
    pub fn prep(&mut self, cx: &OscCx, p: &[f32], hz: f32) {
        self.hz = hz;
        let before = self.n;
        self.unison(p);
        let rs = 1.0 / cx.seg as f32;
        self.w = [p[O_W1] as usize, p[O_W2] as usize];
        self.v = [p[O_W1V], p[O_W2V]];
        let am = [p[O_W1A], p[O_W2A]];
        let sp = [p[O_UW1], p[O_UW2]];
        let fresh = self.fresh;
        for w in 0..2 {
            self.amt[w] = [if fresh { am[w] } else { self.amt[w][1] }, am[w]];
        }
        for (i, u) in self.uv[..self.n].iter_mut().enumerate() {
            let new = fresh || i >= before;
            u.inc = (hz * u.rat / cx.sr).min(0.5);
            for c in 0..2 {
                if fresh {
                    u.g[c] = u.tg[c];
                }
                if i >= before && !fresh {
                    u.g[c] = 0.0;
                }
                u.dg[c] = (u.tg[c] - u.g[c]) * rs;
            }
            u.pos0 = u.pos1;
            u.pos1 = (p[O_POS] + p[O_UWT] * u.dw * 0.5).clamp(0.0, 1.0);
            if new {
                u.pos0 = u.pos1;
            }
            let mut band = 1.0;
            for w in 0..2 {
                let ty = self.w[w];
                if ty == 0 {
                    continue;
                }
                u.a[w] = (am[w] + sp[w] * u.dw * 0.5).clamp(0.0, 1.0);
                let b = wcoef(ty, u.a[w], self.v[w], u.inc);
                u.b[w] = [if new { b } else { u.b[w][1] }, b];
                band *= wband(ty, b, u.a[w]);
            }
            (u.lv, u.lw) = mip(u.inc * band);
        }
        self.fresh = false;
    }
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, cx: &OscCx, p: &[f32], i0: usize, mods: &Mods, rng: &mut Rng, w: &mut SpecWork, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        // modulator inputs, smoothed by the warp's Var
        for k in 0..2 {
            if let Some(s) = warp_src(self.w[k]) {
                let c = 1.0 - 0.985 * self.v[k].sqrt();
                for i in 0..n {
                    let x = if mods.cyc { mods.last[s] } else { mods.buf[s][i0 + i] };
                    self.ms[k] += (x.clamp(-4.0, 4.0) - self.ms[k]) * c;
                    self.m[k][i] = self.ms[k];
                }
            }
        }
        match p[O_TYPE] as i32 {
            0 => {
                if self.w == [0, 0] {
                    self.table_fast(cx, i0, l, r)
                } else {
                    self.table_warped(cx, p, i0, l, r)
                }
            }
            1 | 2 => self.sample(cx, p, i0, l, r),
            t => {
                let Some(s) = cx.sh.smp[0].as_ref().filter(|s| s.len() > 1) else { return };
                let rate = self.hz / note_hz(self.zroot);
                if t == 3 {
                    let mut u = [(1.0, 1.0, 1.0); 16];
                    let g = (self.n as f32).sqrt();
                    for (d, v) in u.iter_mut().zip(&self.uv[..self.n]) {
                        *d = (v.rat, v.tg[0] * g, v.tg[1] * g);
                    }
                    let mut fm = [1.0; VSEG];
                    self.fm(p, i0, cx.seg, &mut fm[..n], None);
                    let k = rate * s.buf.sample_rate / cx.sr;
                    self.grain.run(s, p, k, cx.sr, &fm[..n], cx.released, &u[..self.n], rng, l, r);
                } else {
                    let a = &self.uv[0];
                    let b = &self.uv[self.n - 1];
                    let k = rate * exp2(p[O_SSHF] / 12.0);
                    self.spec.run(&cx.sh.ana, s, p, [k * a.rat, k * b.rat], cx.sr, cx.released, rng, cx.fft, w, l, r);
                }
                self.post_all(i0, cx.seg, l, r);
            }
        }
        if self.w != [0, 0] {
            // warps can shift the mean: keep DC out of filters and envelopes
            let k = 50.0 / cx.sr;
            for (b, d) in [l, r].into_iter().zip(&mut self.dc) {
                for x in b.iter_mut() {
                    *d += (*x - *d) * k;
                    *x -= *d;
                }
            }
        }
    }
    /// Frequency multipliers and phase offsets from FM / PD warps.
    fn fm(&self, p: &[f32], i0: usize, seg: usize, mul: &mut [f32], mut pd: Option<&mut [f32]>) {
        for k in 0..2 {
            let ty = self.w[k];
            let [a0, a1] = self.amt[k];
            let d = (a1 - a0) / seg as f32;
            if (W_FM..W_PD).contains(&ty) {
                let kind = p[if k == 0 { O_W1K } else { O_W2K }] as i32;
                for (i, m) in mul.iter_mut().enumerate() {
                    let a = a0 + d * (i0 + i) as f32;
                    let x = self.m[k][i];
                    *m *= match kind {
                        0 => 1.0 + 16.0 * a * a * x,
                        1 => exp2((4.0 * a * a * x).clamp(-6.0, 6.0)),
                        _ => (1.0 + 16.0 * a * a * x).max(0.0),
                    };
                }
            } else if (W_PD..W_AM).contains(&ty) {
                if let Some(pd) = pd.as_deref_mut() {
                    for (i, m) in pd.iter_mut().enumerate() {
                        let a = a0 + d * (i0 + i) as f32;
                        *m += 2.0 * a * a * self.m[k][i];
                    }
                }
            }
        }
    }
    /// Amplitude warps on an already summed signal (grains, spectral).
    fn post_all(&mut self, i0: usize, seg: usize, l: &mut [f32], r: &mut [f32]) {
        let rs = 1.0 / seg as f32;
        for k in 0..2 {
            let ty = self.w[k];
            if ty < W_LPF {
                continue;
            }
            let u = &mut self.uv[0];
            let [b0, b1] = u.b[k];
            for i in 0..l.len() {
                let b = lerp(b0, b1, (i0 + i) as f32 * rs);
                l[i] = post(ty, l[i], b, self.amt[k][1], self.v[k], self.m[k][i], &mut u.st[k][0]);
                r[i] = post(ty, r[i], b, self.amt[k][1], self.v[k], self.m[k][i], &mut u.st[k][1]);
            }
        }
    }
    fn table_fast(&mut self, cx: &OscCx, i0: usize, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let rs = 1.0 / cx.seg as f32;
        let new = &cx.sh.tabs[cx.sh.cur];
        let old = &cx.sh.tabs[1 - cx.sh.cur];
        for u in &mut self.uv[..self.n] {
            let inc = (u.inc as f64 * 4_294_967_296.0) as u32;
            let mut acc = [0.0f32; VSEG];
            let acc = &mut acc[..n];
            let fmax = (new.frames - 1) as f32;
            let (a, b) = (u.pos0 * fmax, u.pos1 * fmax);
            let lim = |x: f32| (x as usize).min(new.frames.saturating_sub(2));
            let mut put = |t: &Table, f0: f32, f1: f32, w0: f32, w1: f32| {
                let k = lim(f0).min(t.frames - 1);
                let s0 = i0 as f32 * rs;
                let (f0, f1) = (f0 - k as f32, f1 - k as f32);
                let f = (lerp(f0, f1, s0), (f1 - f0) * rs);
                let w = (lerp(w0, w1, s0), (w1 - w0) * rs);
                if u.lw < 1.0 {
                    let g = 1.0 - u.lw;
                    pass(t, k, u.lv, u.ph, inc, f, (w.0 * g, w.1 * g), acc);
                }
                if u.lw > 0.0 {
                    pass(t, k, u.lv + 1, u.ph, inc, f, (w.0 * u.lw, w.1 * u.lw), acc);
                }
            };
            if cx.sh.swap {
                let om = (old.frames - 1) as f32;
                put(old, u.pos0 * om, u.pos0 * om, 1.0, 0.0);
                put(new, b, b, 0.0, 1.0);
            } else if lim(a) == lim(b) {
                put(new, a, b, 1.0, 1.0);
            } else {
                put(new, a, a, 1.0, 0.0);
                put(new, b, b, 0.0, 1.0);
            }
            u.ph = u.ph.wrapping_add(inc.wrapping_mul(n as u32));
            for i in 0..n {
                let k = i as f32;
                l[i] += acc[i] * (u.g[0] + u.dg[0] * k);
                r[i] += acc[i] * (u.g[1] + u.dg[1] * k);
            }
            u.g[0] += u.dg[0] * n as f32;
            u.g[1] += u.dg[1] * n as f32;
        }
    }
    fn table_warped(&mut self, cx: &OscCx, p: &[f32], i0: usize, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let rs = 1.0 / cx.seg as f32;
        let t = &cx.sh.tabs[cx.sh.cur];
        let old = &cx.sh.tabs[1 - cx.sh.cur];
        let (mut mul, mut pd) = ([1.0f32; VSEG], [0.0f32; VSEG]);
        self.fm(p, i0, cx.seg, &mut mul[..n], Some(&mut pd[..n]));
        let fmax = (t.frames - 1) as f32;
        let (w1, w2) = (self.w[0], self.w[1]);
        let oe = w1 == W_ODDEVEN || w2 == W_ODDEVEN;
        let sync = if w1 == W_SYNC { 0 } else { usize::from(w2 == W_SYNC) + 1 };
        let phasey = (1..W_ODDEVEN).contains(&w1) || (1..W_ODDEVEN).contains(&w2);
        for u in &mut self.uv[..self.n] {
            let mut ph = u.ph;
            let inc = u.inc as f64 * 4_294_967_296.0;
            for i in 0..n {
                let s0 = (i0 + i) as f32 * rs;
                let b1 = lerp(u.b[0][0], u.b[0][1], s0);
                let b2 = lerp(u.b[1][0], u.b[1][1], s0);
                let pos = lerp(u.pos0, u.pos1, s0) * fmax;
                let k = (pos as usize).min(t.frames - 1);
                let f = pos - k as f32;
                let mut amp = 1.0;
                let q = ph.wrapping_add((pd[i] as f64 * 4_294_967_296.0) as i64 as u32);
                let q = if phasey {
                    let x = (q >> 8) as f32 * (1.0 / 16_777_216.0);
                    let x = pwarp(w1, x, b1, u.a[0], self.v[0], &cx.sh.remap[0], &mut amp);
                    let x = pwarp(w2, x - x.floor(), b2, u.a[1], self.v[1], &cx.sh.remap[1], &mut amp);
                    ((x - x.floor()) as f64 * 4_294_967_296.0) as u64 as u32
                } else {
                    q
                };
                let rd = |ph: u32| {
                    let s = t.read(k, f, u.lv, ph);
                    let s = if u.lw > 0.0 { lerp(s, t.read(k, f, u.lv + 1, ph), u.lw) } else { s };
                    if cx.sh.swap {
                        let op = u.pos0 * (old.frames - 1) as f32;
                        let ok = (op as usize).min(old.frames - 1);
                        lerp(old.read(ok, op - ok as f32, u.lv, ph), s, s0)
                    } else {
                        s
                    }
                };
                let mut s = rd(q);
                if sync < 2 {
                    // ease over the hard reset
                    let x = (ph >> 8) as f32 * (1.0 / 16_777_216.0);
                    let e = 1.0 - 3.0 * u.inc;
                    if x > e && u.inc < 0.1 {
                        let y = ((x - e) / (3.0 * u.inc)).min(1.0);
                        s = lerp(s, rd(0), y * y * (3.0 - 2.0 * y));
                        amp = lerp(amp, 1.0, y);
                    }
                }
                if oe {
                    let h = rd(q.wrapping_add(1 << 31));
                    for w in 0..2 {
                        if self.w[w] == W_ODDEVEN {
                            // Var 0 removes even harmonics, 1 removes odd ones
                            s -= u.a[w] * 0.5 * lerp(s + h, s - h, self.v[w]);
                        }
                    }
                }
                s *= amp;
                if w1 >= W_LPF {
                    s = post(w1, s, b1, u.a[0], self.v[0], self.m[0][i], &mut u.st[0][0]);
                }
                if w2 >= W_LPF {
                    s = post(w2, s, b2, u.a[1], self.v[1], self.m[1][i], &mut u.st[1][0]);
                }
                l[i] += s * u.g[0];
                r[i] += s * u.g[1];
                u.g[0] += u.dg[0];
                u.g[1] += u.dg[1];
                ph = ph.wrapping_add((inc * mul[i] as f64) as i64 as u32);
            }
            u.ph = ph;
        }
    }
    fn sample(&mut self, cx: &OscCx, p: &[f32], i0: usize, l: &mut [f32], r: &mut [f32]) {
        let Some(s) = self.zone.and_then(|z| cx.sh.smp[z].as_ref()).filter(|s| s.len() > 1) else { return };
        let n = l.len();
        let rs = 1.0 / cx.seg as f32;
        let ssr = s.buf.sample_rate;
        let (mut mul, mut pd) = ([1.0f32; VSEG], [0.0f32; VSEG]);
        self.fm(p, i0, cx.seg, &mut mul[..n], Some(&mut pd[..n]));
        let mode = p[O_LOOP] as i32;
        let looping = mode != 0 && !(mode == 4 && cx.released);
        let g = region(p, s.len());
        let len = g.le - g.ls;
        // crossfade: use material outside the loop when there is some,
        // otherwise overlap the loop's own ends (long loops only)
        let mut xl = (p[O_XF] as f64 * len).min(len * 0.5);
        let spare = if p[O_SCAN] >= 0.0 && mode != 2 { g.ls } else { s.len() as f64 - g.le };
        let mut leff = len;
        if mode == 3 || xl < 1.0 {
            xl = 0.0;
        } else if spare < xl {
            if spare > 32.0 {
                xl = spare;
            } else if len > 0.05 * ssr as f64 {
                leff = len - xl;
            } else {
                xl = 0.0;
            }
        }
        let base = note_hz(self.zroot);
        for u in &mut self.uv[..self.n] {
            if u.done {
                continue;
            }
            let rate = self.hz * u.rat / base * ssr / cx.sr * p[O_SCAN];
            let lv = s.level(rate);
            let period = ssr as f64 / base as f64;
            for i in 0..n {
                let step = rate as f64 * u.dir * mul[i] as f64;
                let x = u.sp + pd[i] as f64 * period;
                let (mut a, mut b) = s.read(lv, x);
                if looping && xl > 0.0 {
                    let t = if step >= 0.0 { (u.sp - (g.le - xl)) / xl } else { (g.ls + xl - u.sp) / xl };
                    if t > 0.0 && t <= 1.0 {
                        let (c, d) = s.read(lv, if step >= 0.0 { x - leff } else { x + leff });
                        a = lerp(a, c, t as f32);
                        b = lerp(b, d, t as f32);
                    }
                } else if !looping {
                    let left = if step >= 0.0 { g.en - u.sp } else { u.sp - g.st };
                    let e = (left / (step.abs() * 64.0 + 1e-9)).clamp(0.0, 1.0) as f32;
                    a *= e;
                    b *= e;
                }
                for w in 0..2 {
                    if self.w[w] >= W_LPF {
                        let c = lerp(u.b[w][0], u.b[w][1], (i0 + i) as f32 * rs);
                        a = post(self.w[w], a, c, u.a[w], self.v[w], self.m[w][i], &mut u.st[w][0]);
                        b = post(self.w[w], b, c, u.a[w], self.v[w], self.m[w][i], &mut u.st[w][1]);
                    }
                }
                l[i] += a * u.g[0];
                r[i] += b * u.g[1];
                u.g[0] += u.dg[0];
                u.g[1] += u.dg[1];
                u.sp += step;
                if looping {
                    if step >= 0.0 && u.sp >= g.le {
                        if mode == 3 {
                            u.dir = -u.dir;
                            u.sp = (2.0 * g.le - u.sp).max(g.ls);
                        } else {
                            u.sp = g.ls + (len - leff) + (u.sp - g.le).rem_euclid(leff);
                        }
                    } else if step < 0.0 && u.sp < g.ls {
                        if mode == 3 {
                            u.dir = -u.dir;
                            u.sp = (2.0 * g.ls - u.sp).min(g.le);
                        } else {
                            u.sp = g.ls + leff - (g.ls - u.sp).rem_euclid(leff);
                        }
                    }
                } else if u.sp >= g.en || u.sp < g.st {
                    u.done = true;
                    break;
                }
            }
        }
    }
    /// Playhead 0..1 for the display.
    pub fn playhead(&self, sh: &OscShared, p: &[f32]) -> f32 {
        let Some(s) = self.zone.and_then(|z| sh.smp[z].as_ref()) else { return 0.0 };
        let x = match p[O_TYPE] as i32 {
            1 | 2 => self.uv[0].sp,
            3 => self.grain.head.at(p, &region(p, s.len())),
            4 => self.spec.head.at(p, &region(p, s.len())),
            _ => return 0.0,
        };
        (x / s.len().max(1) as f64).clamp(0.0, 1.0) as f32
    }
    /// One cycle after the warps, for the display (modulator inputs at rest).
    pub fn wave(&self, sh: &OscShared, p: &[f32], out: &mut [f32]) {
        let n = out.len();
        if p[O_TYPE] as i32 != 0 {
            let Some(s) = self.zone.and_then(|z| sh.smp[z].as_ref()) else { return };
            let c = self.playhead(sh, p) as f64 * s.len() as f64;
            let per = s.buf.sample_rate as f64 / note_hz(self.zroot) as f64;
            for (i, o) in out.iter_mut().enumerate() {
                let (a, b) = s.read(0, (c + i as f64 / n as f64 * per).min(s.len() as f64 - 1.0));
                *o = 0.5 * (a + b);
            }
            return;
        }
        let t = &sh.tabs[sh.cur];
        let pos = p[O_POS].clamp(0.0, 1.0) * (t.frames - 1) as f32;
        let k = (pos as usize).min(t.frames - 1);
        let ty = [p[O_W1] as usize, p[O_W2] as usize];
        let a = [p[O_W1A], p[O_W2A]];
        let v = [p[O_W1V], p[O_W2V]];
        let b = [wcoef(ty[0], a[0], v[0], 1.0 / n as f32), wcoef(ty[1], a[1], v[1], 1.0 / n as f32)];
        let mut st = [[0.0; 2]; 2];
        for i in 0..2 * n {
            let mut x = (i % n) as f32 / n as f32;
            let mut amp = 1.0;
            for w in 0..2 {
                x = pwarp(ty[w], x, b[w], a[w], v[w], &sh.remap[w], &mut amp);
                x -= x.floor();
            }
            let ph = (x as f64 * 4_294_967_296.0) as u64 as u32;
            let mut s = t.read(k, pos - k as f32, 4, ph);
            let h = t.read(k, pos - k as f32, 4, ph.wrapping_add(1 << 31));
            for w in 0..2 {
                if ty[w] == W_ODDEVEN {
                    s -= a[w] * 0.5 * lerp(s + h, s - h, v[w]);
                }
            }
            s *= amp;
            for w in 0..2 {
                if ty[w] >= W_LPF && ty[w] < W_FM {
                    s = post(ty[w], s, b[w], a[w], v[w], 0.0, &mut st[w]);
                }
            }
            out[i % n] = s;
        }
    }
}
#[inline]
pub fn note_hz(p: f32) -> f32 {
    440.0 * exp2((p - 69.0) / 12.0)
}

/// Additive render of one band-limited frame pair with ramped morph and weight.
#[inline]
#[allow(clippy::too_many_arguments)]
fn pass(t: &Table, k: usize, lv: usize, mut ph: u32, inc: u32, (f, df): (f32, f32), (w, dw): (f32, f32), out: &mut [f32]) {
    let (a, bits) = t.level(k, lv);
    let sh = 32 - bits;
    // every index below is (ph >> sh) + 0..=3 ≤ N + 2
    let len = (1usize << bits) + 3;
    let a = &a[..len];
    let one = (f == 0.0 && df == 0.0) || k + 1 >= t.frames;
    let b = if one { a } else { &t.level(k + 1, lv).0[..len] };
    const S: f32 = 1.0 / 4_294_967_296.0;
    for (i, o) in out.iter_mut().enumerate() {
        let x = i as f32;
        let j = (ph >> sh) as usize;
        let u = (ph << bits) as f32 * S;
        let p = &a[j..j + 4];
        let y = if one {
            herm(p[0], p[1], p[2], p[3], u)
        } else {
            let q = &b[j..j + 4];
            let m = f + df * x;
            herm(lerp(p[0], q[0], m), lerp(p[1], q[1], m), lerp(p[2], q[2], m), lerp(p[3], q[3], m), u)
        };
        *o += y * (w + dw * x);
        ph = ph.wrapping_add(inc);
    }
}

// ---------------- sub ----------------

#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}
pub fn sub(wave: usize, ph: &mut f32, dt: f32, out: &mut [f32]) {
    let dt = dt.min(0.45);
    for o in out {
        let p = *ph;
        let half = (p + 0.5).fract();
        let pulse = |w: f32| {
            let e = (p + 1.0 - w).fract();
            (if p < w { 1.0 } else { -1.0 }) + blep(p, dt) - blep(e, dt) + (1.0 - 2.0 * w)
        };
        *o = match wave {
            0 => sin1(p),
            1 => tanh(sin1(p) * 3.5) * 0.9,
            2 => 4.0 * ((p + 0.25).fract() - 0.5).abs() - 1.0,
            3 => (1.0 - 2.0 * half) + blep(half, dt),
            4 => pulse(0.5) * 0.7,
            _ => pulse(0.22) * 0.6,
        } * if wave == 2 { -1.0 } else { 1.0 };
        *ph = p + dt;
        if *ph >= 1.0 {
            *ph -= 1.0;
        }
    }
}

// ---------------- noise ----------------

#[derive(Clone, Copy, Default)]
pub struct Noise {
    s: [[f32; 5]; 2],
    clk: f32,
    pub pos: f64,
    t: f32,
    pub done: bool,
}
impl Noise {
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, p: &[f32], pitch: f32, smp: Option<&Smp>, sr: f32, rng: &mut Rng, l: &mut [f32], r: &mut [f32]) {
        if self.done {
            return;
        }
        let ty = p[P_N_TYPE] as i32;
        let col = p[P_N_COL];
        let one = p[P_N_ONE] > 0.5;
        let trk = if p[P_N_TRK] > 0.5 { (pitch - 60.0) / 12.0 } else { 0.0 };
        if ty == 6 {
            let Some(s) = smp.filter(|s| s.len() > 1) else { return };
            let rate = exp2(trk + (col - 0.5) * 4.0) * s.buf.sample_rate / sr;
            let lv = s.level(rate);
            let n = s.len() as f64;
            for i in 0..l.len() {
                let (a, b) = s.read(lv, self.pos);
                let e = if one { (((n - self.pos) / 64.0) as f32).min(1.0) } else { 1.0 };
                l[i] = a * e;
                r[i] = b * e;
                self.pos += rate as f64;
                if self.pos >= n {
                    self.pos = 0.0;
                    if one {
                        self.done = true;
                        return;
                    }
                }
            }
            return;
        }
        // Color: a tilt around noon, or the rate of the Digital type
        let k = (col - 0.5 + trk * 0.12).clamp(-0.5, 0.5);
        let hz = if k < 0.0 { 18000.0 * exp2(k * 17.0) } else { 20.0 * exp2(k * 17.0) };
        let g = 1.0 - (-TAU * (hz / sr).min(0.45)).exp();
        let rate = 200.0 * exp2(col * 7.0 + trk) / sr;
        let k3 = 44100.0 / sr;
        for i in 0..l.len() {
            let mut o = [0.0f32; 2];
            if ty == 5 {
                self.clk += rate;
                if self.clk >= 1.0 {
                    self.clk = self.clk.fract();
                    self.s[0][0] = (rng.next() & 7) as f32 / 3.5 - 1.0;
                    self.s[1][0] = (rng.next() & 7) as f32 / 3.5 - 1.0;
                }
                o = [self.s[0][0] * 0.6, self.s[1][0] * 0.6];
            } else {
                for (c, o) in o.iter_mut().enumerate() {
                    let w = rng.bi();
                    let s = &mut self.s[c];
                    let x = match ty {
                        0 => w * 0.6,
                        1 => {
                            s[0] += (w - s[0]) * 0.0044 * k3;
                            s[1] += (w - s[1]) * 0.045 * k3;
                            s[2] += (w - s[2]) * 0.35 * k3.min(1.0);
                            s[0] * 4.6 + s[1] * 1.5 + s[2] * 0.6 + w * 0.07
                        }
                        2 => {
                            s[0] += (w - s[0]) * 0.006 * k3;
                            s[0] * 9.0
                        }
                        3 => {
                            let y = w - s[0];
                            s[0] = w;
                            y * 0.42
                        }
                        _ => {
                            // vinyl: clicks through a small resonance over a faint hiss
                            let hit = if rng.uni() < 14.0 / sr { rng.bi() * 6.0 } else { 0.0 };
                            let (_, b, _) = svf(&mut s[0..2], hit + w * 0.02, tpt(2600.0, sr), 0.7);
                            b * 1.6 + w * 0.012
                        }
                    };
                    s[4] += (x - s[4]) * g;
                    *o = if k.abs() < 0.004 {
                        x
                    } else if k < 0.0 {
                        s[4]
                    } else {
                        x - s[4]
                    };
                }
            }
            if one {
                // one shot: a decaying burst
                let e = (1.0 - self.t).max(0.0);
                self.t += 1.0 / (0.4 * sr);
                o = [o[0] * e * e, o[1] * e * e];
                if e <= 0.0 {
                    self.done = true;
                }
            }
            l[i] = o[0];
            r[i] = o[1];
        }
    }
}

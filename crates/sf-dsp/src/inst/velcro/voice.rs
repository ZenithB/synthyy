//! One voice: modulation tick, oscillators → filters → bus outputs.
use super::filter::Filter;
use super::modsrc::*;
use super::osc::*;
use super::params::*;
use super::sampler::{Smp, SpecWork};
use super::util::*;

/// Everything voices read but do not own.
pub struct Core {
    pub sr: f32,
    pub bpm: f32,
    pub os: usize,
    /// base (unmodulated) params, raw values
    pub p: Vec<f32>,
    pub mx: Matrix,
    pub osc: [OscShared; 3],
    pub noise: Option<Smp>,
    pub lfod: [LfoData; LFO_COUNT],
    pub velc: Option<Vec<f32>>,
    pub notec: Option<Vec<f32>>,
    /// Mono LFOs and the free-running phases
    pub glfo: [Lfo; LFO_COUNT],
    pub free: [f32; LFO_COUNT],
    pub pz: [f32; 128],
    pub px: [f32; 128],
    pub py: [f32; 128],
    pub active: usize,
    pub fft: Fft,
}

/// Render buffers, one set for all voices.
pub struct Bufs {
    /// main, bus 1, bus 2, direct
    pub out: [[[f32; VSEG]; 2]; 4],
    pub used: [bool; 4],
    tmp: [[[f32; VSEG]; 2]; 4],
    fin: [[[f32; VSEG]; 2]; 2],
    mods: Mods,
    spec: SpecWork,
}
impl Bufs {
    pub fn new() -> Self {
        Self {
            out: [[[0.0; VSEG]; 2]; 4],
            used: [false; 4],
            tmp: [[[0.0; VSEG]; 2]; 4],
            fin: [[[0.0; VSEG]; 2]; 2],
            mods: Mods { buf: [[0.0; VSEG]; 7], last: [0.0; 7], cyc: false },
            spec: SpecWork::new(),
        }
    }
}

/// Gains to (L, R, bus 1 send, bus 2 send), ramped over a segment.
#[derive(Clone, Copy, Default)]
struct Ramp {
    c: [f32; 4],
    d: [f32; 4],
}
impl Ramp {
    #[allow(clippy::too_many_arguments)]
    fn aim(&mut self, level: f32, amp: f32, pan: f32, b1: f32, b2: f32, n: usize, snap: bool) {
        let g = level * level * amp;
        let t = [g * (1.0 - pan).min(1.0), g * (1.0 + pan).min(1.0), b1, b2];
        for i in 0..4 {
            if snap {
                self.c[i] = t[i];
            }
            self.d[i] = (t[i] - self.c[i]) / n as f32;
        }
    }
    fn end(&mut self, n: usize) {
        for i in 0..4 {
            self.c[i] += self.d[i] * n as f32;
        }
    }
    fn sends(&self) -> [bool; 2] {
        [self.c[2] > 1e-5 || self.d[2] != 0.0, self.c[3] > 1e-5 || self.d[3] != 0.0]
    }
}

/// Per-voice modulation sources.
pub struct VMod {
    pub env: [Env; ENV_COUNT],
    pub lfo: [Lfo; LFO_COUNT],
    pub vel: f32,
    pub nsrc: f32,
    pub rvel: f32,
    pub rnd: [f32; 2],
    pub seed: u32,
    pub alt: [f32; 2],
    pub index: f32,
    pub last: [f32; 7],
}
impl VMod {
    /// (value, is bipolar) of matrix source `id`.
    fn src(&self, c: &Core, note: usize, mono: u32, mac: &[f32; 8], id: usize, slot: usize) -> (f32, bool) {
        let lf = |i: usize| if mono >> i & 1 == 1 { &c.glfo[i] } else { &self.lfo[i] };
        match id {
            1..=10 => (self.env[id - 1].v, false),
            11..=20 => {
                let l = lf(id - 11);
                (l.x * l.amp, true)
            }
            21..=30 => {
                let l = lf(id - 21);
                (l.y * l.amp, true)
            }
            31..=38 => (mac[id - 31], false),
            39 => (self.vel, false),
            40 => (self.nsrc, false),
            41 => (c.p[P_K_WHEEL], false),
            42 => (c.p[P_K_BEND], true),
            43 => (c.p[P_K_AT], false),
            44 => (c.pz[note], false),
            45 => (c.px[note], true),
            46 => (c.py[note], false),
            47 => (c.p[P_K_EXPR], false),
            48 => (self.rvel, false),
            49 | 50 => (self.rnd[id - 49], false),
            51 => (hash01(self.seed, slot as u32), false),
            52 | 53 => (self.alt[id - 52], false),
            54 => (self.index, false),
            55 => (c.active as f32 / c.p[P_G_POLY].max(1.0), false),
            56..=62 => (self.last[id - 56].clamp(-1.0, 1.0), true),
            63 => (1.0, false),
            _ => (0.0, false),
        }
    }
}

pub struct Voice {
    pub p: Vec<f32>,
    pub m: VMod,
    pub active: bool,
    /// fading out after a steal: remaining gain 1..0
    pub dying: bool,
    kill: f32,
    pub note: f32,
    pub id: u32,
    pub seq: u32,
    pub released: bool,
    pub sustained: bool,
    pub vgain: f32,
    pub from: f32,
    pub gt: f32,
    rnd: [f32; 4],
    amp: f32,
    /// each source's amplifier relative to the loudest one
    rel: [f32; AMPS],
    /// closes a source whose amplifier no running envelope would end
    gate: [f32; AMPS],
    pub osc: [OscVoice; 3],
    subph: f32,
    noise: Noise,
    filt: [Filter; 2],
    or: [Ramp; 5],
    fr: [Ramp; 2],
    fresh: bool,
}

impl Voice {
    pub fn new(p: &[f32]) -> Self {
        Self {
            p: p.to_vec(),
            m: VMod {
                env: [Env::new(); ENV_COUNT],
                lfo: [Lfo::default(); LFO_COUNT],
                vel: 0.0,
                nsrc: 0.0,
                rvel: 0.5,
                rnd: [0.0; 2],
                seed: 1,
                alt: [0.0; 2],
                index: 0.0,
                last: [0.0; 7],
            },
            active: false,
            dying: false,
            kill: 1.0,
            note: 60.0,
            id: 0,
            seq: 0,
            released: true,
            sustained: false,
            vgain: 1.0,
            from: 60.0,
            gt: 1.0,
            rnd: [0.0; 4],
            amp: 0.0,
            rel: [1.0; AMPS],
            gate: [1.0; AMPS],
            osc: [OscVoice::new(), OscVoice::new(), OscVoice::new()],
            subph: 0.0,
            noise: Noise::default(),
            filt: [Filter::new(), Filter::new()],
            or: [Ramp::default(); 5],
            fr: [Ramp::default(); 2],
            fresh: true,
        }
    }
    /// Sliding pitch without bend.
    pub fn pitch(&self) -> f32 {
        self.note + (self.from - self.note) * (1.0 - curve(self.gt, self.p[P_G_PCRV]))
    }
    pub fn level(&self) -> f32 {
        self.amp
    }
    pub fn set_note(&mut self, c: &Core, note: f32, vel: f32) {
        self.note = note;
        let n = (note / 127.0).clamp(0.0, 1.0);
        self.m.nsrc = c.notec.as_ref().map_or(n, |g| lut(g, n));
        self.m.vel = c.velc.as_ref().map_or(vel, |g| lut(g, vel));
        self.vgain = 1.0 - c.p[P_G_VAMP] * (1.0 - self.m.vel);
    }
    /// `count` = notes played so far.
    #[allow(clippy::too_many_arguments)]
    pub fn start(&mut self, c: &Core, note: f32, vel: f32, id: u32, count: u32, from: Option<f32>, envs: Option<&[Env; ENV_COUNT]>, rng: &mut Rng) {
        self.active = true;
        self.dying = false;
        self.kill = 1.0;
        self.released = false;
        self.sustained = false;
        self.id = id;
        self.seq = count;
        self.fresh = true;
        self.amp = 0.0;
        self.rel = [1.0; AMPS];
        self.gate = [1.0; AMPS];
        self.from = from.unwrap_or(note);
        self.gt = if from.is_some() { 0.0 } else { 1.0 };
        for r in &mut self.rnd {
            *r = rng.bi();
        }
        self.set_note(c, note, vel);
        let poly = c.p[P_G_POLY].max(1.0);
        self.m.rnd = [rng.uni(), rng.uni()];
        self.m.seed = rng.next();
        self.m.alt = [(count & 1) as f32, (count >> 1 & 1) as f32];
        self.m.index = (count % poly as u32) as f32 / (poly - 1.0).max(1.0);
        self.m.last = [0.0; 7];
        for i in 0..ENV_COUNT {
            self.m.env[i] = Env::new();
            self.m.env[i].start();
            if let Some(e) = envs {
                // Legato Inverted: keep running through a retriggered note
                if c.p[ENV + i * ENV_STRIDE + E_LEG] > 0.5 && i > 0 {
                    self.m.env[i] = e[i];
                }
            }
        }
        for i in 0..LFO_COUNT {
            self.m.lfo[i].start(&c.p[LFO + i * LFO_STRIDE..], c.free[i], rng);
        }
        self.modulate(c);
        for (o, v) in self.osc.iter_mut().enumerate() {
            v.start(&c.osc[o], &self.p[OSC + o * OSC_STRIDE..], note, vel * 127.0, rng);
        }
        self.subph = 0.0;
        self.noise = Noise::default();
        for f in &mut self.filt {
            f.clear();
        }
    }
    pub fn release(&mut self, rvel: f32) {
        if !self.released {
            self.released = true;
            self.sustained = false;
            self.m.rvel = rvel;
            for e in &mut self.m.env {
                e.release();
            }
        }
    }
    pub fn kill(&mut self) {
        self.dying = true;
    }
    fn modulate(&mut self, c: &Core) {
        if c.mx.routes.is_empty() {
            return;
        }
        let mac: [f32; 8] = core::array::from_fn(|i| self.p[P_MC1 + i]);
        let mut mono = 0;
        for i in 0..LFO_COUNT {
            mono |= u32::from(c.p[LFO + i * LFO_STRIDE + L_MONO] > 0.5) << i;
        }
        let m = &self.m;
        let note = (self.note as usize).min(127);
        c.mx.apply(&c.p, &mut self.p, |id, slot| m.src(c, note, mono, &mac, id, slot));
    }
    /// Advance envelopes and LFOs by `dt` seconds, then the matrix.
    pub fn tick(&mut self, c: &Core, dt: f32, rng: &mut Rng) {
        if self.gt < 1.0 {
            let mut t = self.p[P_G_PORTA];
            if self.p[P_G_PSCL] > 0.5 {
                t *= (self.from - self.note).abs() / 12.0;
            }
            self.gt = if t > 1e-4 { (self.gt + dt / t).min(1.0) } else { 1.0 };
        }
        let es = self.p[P_G_ESCL] * exp2(self.rnd[3] * self.p[P_G_RENV]);
        for (i, e) in self.m.env.iter_mut().enumerate() {
            e.tick(&self.p[ENV + i * ENV_STRIDE..][..ENV_STRIDE], es, dt);
        }
        for (i, l) in self.m.lfo.iter_mut().enumerate() {
            let p = &self.p[LFO + i * LFO_STRIDE..][..LFO_STRIDE];
            l.tick(p, Lfo::rate(p, self.p[P_G_LSCL], c.bpm), dt, &c.lfod[i], rng);
        }
        self.modulate(c);
    }
    /// Cutoff in Hz after key tracking and per-note spread.
    pub fn cutoff(&self, f: usize, pitch: f32) -> f32 {
        let p = &self.p[FILT + f * FILT_STRIDE..];
        p[F_CUT] * exp2((pitch - 60.0) / 12.0 * p[F_KEY] + self.rnd[2] * self.p[P_G_RCUT] * 3.0)
    }

    /// Render `n` output samples (n·os internal ones) into the shared buses.
    pub fn render(&mut self, c: &Core, b: &mut Bufs, n: usize, rng: &mut Rng) {
        let nv = n * c.os;
        let sr = c.sr * c.os as f32;
        let snap = std::mem::take(&mut self.fresh);
        let p = &self.p;
        let note = (self.note as usize).min(127);
        let bend = c.p[P_K_BEND];
        let slide = self.pitch();
        let pitch = slide
            + bend * if bend > 0.0 { p[P_G_BUP] } else { p[P_G_BDN] }
            + c.px[note] * 48.0
            + p[P_G_TUNE] * 0.01
            + self.rnd[0] * p[P_G_RDET] * 0.01;
        let rpan = self.rnd[1] * p[P_G_RPAN];

        // ---- amplifiers ----
        // The gain all sources share is applied after the filters (so with one
        // envelope on everything the filters ring under it); what differs
        // between sources goes in front of them.
        let on: [bool; AMPS] = [p[OSC + O_ON], p[OSC + OSC_STRIDE + O_ON], p[OSC + 2 * OSC_STRIDE + O_ON], p[P_N_ON], p[P_S_ON]].map(|x| x > 0.5); // A B C noise sub
        let mut gain = [0.0f32; AMPS];
        let mut alive = !on.contains(&true) && self.m.env[0].stage != Stage::Idle;
        for s in 0..AMPS {
            if !on[s] {
                continue;
            }
            let a = p[P_AMP_A + s];
            let run = (0..ENV_COUNT).any(|e| c.mx.amp_env[s] >> e & 1 == 1 && self.m.env[e].stage != Stage::Idle);
            let held = run || !self.released;
            self.gate[s] = if held { 1.0 } else { (self.gate[s] - n as f32 / (0.01 * c.sr)).max(0.0) };
            gain[s] = a * self.gate[s];
            alive |= held || gain[s] > 1e-6;
        }
        let top = gain.iter().fold(0.0f32, |a, b| a.max(*b));
        if top > 1e-6 {
            for (r, g) in self.rel.iter_mut().zip(gain) {
                *r = if g == top { 1.0 } else { g / top };
            }
        }

        // ---- set-up ----
        let mut dep = [0u8; 3];
        for o in 0..3 {
            let q = &p[OSC + o * OSC_STRIDE..][..OSC_STRIDE];
            if !on[o] {
                continue;
            }
            let base = if q[O_TRK] > 0.5 { pitch } else { 60.0 };
            let hz = note_hz(base + q[O_OCT] * 12.0 + q[O_SEMI] + q[O_FINE] * 0.01 + q[O_CRS]);
            let cx = OscCx { sh: &c.osc[o], sr, seg: nv, released: self.released, fft: &c.fft };
            self.osc[o].prep(&cx, q, hz.min(sr * 0.45));
            self.or[o].aim(q[O_LEVEL], self.rel[o], (q[O_PAN] + rpan).clamp(-1.0, 1.0), q[O_B1], q[O_B2], nv, snap);
            for w in [O_W1, O_W2] {
                if let Some(s) = warp_src(q[w] as usize) {
                    dep[o] |= 1 << s;
                }
            }
        }
        for (i, (lv, pan, b1, b2)) in
            [(P_N_LEVEL, P_N_PAN, P_N_B1, P_N_B2), (P_S_LEVEL, P_S_PAN, P_S_B1, P_S_B2)].into_iter().enumerate()
        {
            if on[3 + i] {
                self.or[3 + i].aim(p[lv], self.rel[3 + i], (p[pan] + rpan).clamp(-1.0, 1.0), p[b1], p[b2], nv, snap);
            }
        }
        // order the oscillators so modulators run first; feedback loops and
        // filter-driven warps fall back to sample-by-sample rendering
        let mut order = [0usize; 3];
        let mut done = 0u8;
        let mut k = 0;
        for _ in 0..3 {
            for o in 0..3 {
                if done >> o & 1 == 0 && dep[o] & 7 & !done == 0 {
                    order[k] = o;
                    k += 1;
                    done |= 1 << o;
                }
            }
        }
        let cyc = k < 3 || dep.iter().any(|d| d & 0b110_0000 != 0);
        if cyc {
            order = [0, 1, 2];
        }
        b.mods.cyc = cyc;
        b.mods.last = self.m.last;
        const RT: [usize; 5] = [O_RT, OSC_STRIDE + O_RT, 2 * OSC_STRIDE + O_RT, P_N_RT, P_S_RT];
        let mut feeds = [false; 2];
        for s in 0..5 {
            let r = p[RT[s]] as usize;
            feeds[0] |= on[s] && (r == 0 || r == 2);
            feeds[1] |= on[s] && (r == 1 || r == 2);
        }
        let mut fon = [false; 2];
        for f in 0..2 {
            let q = &p[FILT + f * FILT_STRIDE..][..FILT_STRIDE];
            fon[f] = q[F_ON] > 0.5;
            if f == 0 {
                feeds[1] |= feeds[0] && q[F_RT] as usize == 1;
            }
            if fon[f] {
                let hz = self.cutoff(f, pitch);
                self.filt[f].set(q[F_TYPE] as usize, hz, q[F_RES], q[F_DRV], q[F_VAR], q[F_MIX], sr, nv);
                self.fr[f].aim(q[F_LEVEL], 1.0, q[F_PAN], q[F_B1], q[F_B2], nv, snap);
            } else {
                self.fr[f].aim(1.0, 1.0, 0.0, q[F_B1], q[F_B2], nv, snap);
            }
        }
        // buses this voice writes
        let mut used = [false; 4];
        for t in &mut b.tmp {
            t[0][..nv].fill(0.0);
            t[1][..nv].fill(0.0);
        }
        for t in &mut b.fin {
            t[0][..nv].fill(0.0);
            t[1][..nv].fill(0.0);
        }

        // ---- samples ----
        let chunk = if cyc { 1 } else { nv };
        let mut i0 = 0;
        while i0 < nv {
            let e = i0 + chunk;
            let mut src = |id: usize, l: &[f32], r: &[f32], rm: &Ramp, rt: usize, b: &mut Bufs| {
                for (m, (x, y)) in b.mods.buf[id][i0..e].iter_mut().zip(l.iter().zip(r)) {
                    *m = 0.5 * (x + y);
                }
                b.mods.last[id] = b.mods.buf[id][e - 1];
                let (f1, bus) = match rt {
                    0 => (1, None),
                    1 => (2, None),
                    2 => (3, None),
                    3 => (0, Some(0)),
                    4 => (0, Some(3)),
                    5 => (0, Some(1)),
                    6 => (0, Some(2)),
                    _ => (0, None),
                };
                send(rm, i0, l, r, f1, bus, b, &mut used);
            };
            if on[3] {
                let (mut l, mut r) = ([0.0; VSEG], [0.0; VSEG]);
                self.noise.run(p, pitch, c.noise.as_ref(), sr, rng, &mut l[..chunk], &mut r[..chunk]);
                src(3, &l[..chunk], &r[..chunk], &self.or[3], p[P_N_RT] as usize, b);
            }
            if on[4] {
                let mut l = [0.0; VSEG];
                let hz = note_hz(pitch + p[P_S_OCT] * 12.0 + p[P_S_CRS]);
                sub(p[P_S_WAVE] as usize, &mut self.subph, hz / sr, &mut l[..chunk]);
                src(4, &l[..chunk], &l[..chunk], &self.or[4], p[P_S_RT] as usize, b);
            }
            for o in order {
                if !on[o] {
                    continue;
                }
                let q = &p[OSC + o * OSC_STRIDE..][..OSC_STRIDE];
                let (mut l, mut r) = ([0.0; VSEG], [0.0; VSEG]);
                let cx = OscCx { sh: &c.osc[o], sr, seg: nv, released: self.released, fft: &c.fft };
                self.osc[o].run(&cx, q, i0, &b.mods, rng, &mut b.spec, &mut l[..chunk], &mut r[..chunk]);
                src(o, &l[..chunk], &r[..chunk], &self.or[o], q[O_RT] as usize, b);
            }
            for f in 0..2 {
                if !feeds[f] {
                    continue;
                }
                let (mut l, mut r) = ([0.0; VSEG], [0.0; VSEG]);
                l[..chunk].copy_from_slice(&b.fin[f][0][i0..e]);
                r[..chunk].copy_from_slice(&b.fin[f][1][i0..e]);
                if fon[f] {
                    self.filt[f].process(&mut l[..chunk], &mut r[..chunk]);
                }
                let (f1, bus) = match (p[FILT + f * FILT_STRIDE + F_RT] as usize, f) {
                    (1, 0) => (2, None),
                    (0 | 1, _) => (0, Some(0)),
                    (2, _) => (0, Some(3)),
                    (3, _) => (0, Some(1)),
                    (4, _) => (0, Some(2)),
                    _ => (0, None),
                };
                b.mods.last[5 + f] = 0.5 * (l[chunk - 1] + r[chunk - 1]);
                send(&self.fr[f], i0, &l[..chunk], &r[..chunk], f1, bus, b, &mut used);
            }
            i0 = e;
        }
        self.m.last = b.mods.last;
        for (r, on) in self.or.iter_mut().zip(on) {
            if on {
                r.end(nv);
            }
        }
        for r in &mut self.fr {
            r.end(nv);
        }

        // ---- shared amplitude ----
        let mut a1 = top * self.vgain;
        if self.dying {
            self.kill = (self.kill - n as f32 / (0.004 * c.sr)).max(0.0);
            a1 *= self.kill;
        }
        let (a0, d) = (self.amp, (a1 - self.amp) / nv as f32);
        self.amp = a1;
        for (k, u) in used.into_iter().enumerate() {
            if !u {
                continue;
            }
            b.used[k] = true;
            for ch in 0..2 {
                for (i, (o, x)) in b.out[k][ch][..nv].iter_mut().zip(&b.tmp[k][ch][..nv]).enumerate() {
                    *o += x * (a0 + d * i as f32);
                }
            }
        }
        if !alive || (self.dying && self.kill <= 0.0) {
            self.active = false;
            self.released = true;
        }
    }
}

/// Mix a source into filter inputs (`f` bits), one bus, and the two sends.
#[allow(clippy::too_many_arguments)]
fn send(rm: &Ramp, i0: usize, l: &[f32], r: &[f32], f: u8, bus: Option<usize>, b: &mut Bufs, used: &mut [bool; 4]) {
    let n = l.len();
    let (mut x, mut y) = ([0.0f32; VSEG], [0.0f32; VSEG]);
    for i in 0..n {
        let k = (i0 + i) as f32;
        x[i] = l[i] * (rm.c[0] + rm.d[0] * k);
        y[i] = r[i] * (rm.c[1] + rm.d[1] * k);
    }
    let add = |d: &mut [[f32; VSEG]; 2]| {
        for (o, v) in d[0][i0..i0 + n].iter_mut().zip(&x) {
            *o += v;
        }
        for (o, v) in d[1][i0..i0 + n].iter_mut().zip(&y) {
            *o += v;
        }
    };
    if f & 1 != 0 {
        add(&mut b.fin[0]);
    }
    if f & 2 != 0 {
        add(&mut b.fin[1]);
    }
    if let Some(k) = bus {
        used[k] = true;
        add(&mut b.tmp[k]);
    }
    for (s, on) in rm.sends().into_iter().enumerate() {
        if on {
            used[1 + s] = true;
            let t = &mut b.tmp[1 + s];
            for i in 0..n {
                let g = rm.c[2 + s] + rm.d[2 + s] * (i0 + i) as f32;
                t[0][i0 + i] += x[i] * g;
                t[1][i0 + i] += y[i] * g;
            }
        }
    }
}

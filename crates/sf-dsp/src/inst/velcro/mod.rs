//! Velcro — wavetable synthesizer (docs/VELCRO.md).
//!
//! Audio is rendered in segments of at most 32 samples, cut at note events.
//! Each segment runs one modulation tick; everything audible is ramped across it.
// index loops here walk several parallel arrays at once
#![allow(clippy::needless_range_loop)]
mod arp;
mod filter;
mod fx;
mod modsrc;
mod osc;
pub mod params;
mod sampler;
mod tables;
#[cfg(test)]
mod tests;
mod util;
mod voice;

use crate::sample::SampleBuf;
use crate::traits::InstrumentDsp;
use arp::{Arp, Key, MAX_KEYS};
use modsrc::*;
use osc::*;
use params::*;
use sampler::Smp;
use std::cell::RefCell;
use std::sync::Arc;
use tables::Work;
use util::*;
use voice::{Bufs, Core, Voice};

/// 16 playable voices plus room for stolen ones to fade out.
const VOICES: usize = 24;
const SCOPE: usize = 320;
const SEED: u32 = 0x9E37_79B9;

/// Scratch space of `monitor` (filter response plots are cached).
struct Plot {
    f: filter::Filter,
    re: Vec<f32>,
    im: Vec<f32>,
    key: [[f32; 6]; 2],
    out: [[f32; 128]; 2],
}

pub struct VelcroInst {
    c: Core,
    /// params the effects and buses see (newest voice's modulation)
    gp: Vec<f32>,
    voices: Vec<Voice>,
    newest: usize,
    b: Bufs,
    work: Work,
    sw: sampler::SpecWork,
    rack: fx::Rack,
    rng: Rng,
    keys: [Key; MAX_KEYS],
    nkeys: usize,
    /// arpeggiator notes: (voice id, samples left)
    autos: [(u32, f64); 64],
    nautos: usize,
    arp: Arp,
    arp_on: bool,
    latch: bool,
    next_id: u32,
    count: u32,
    last_pitch: f32,
    half: [[Half; 2]; 4],
    drain: usize,
    vol: f32,
    bus: [f32; 2],
    /// last output sample, faded out after a reset
    out: [f32; 2],
    tail: [f32; 2],
    peak: [f32; 2],
    scope: Vec<f32>,
    sc_at: usize,
    sc_div: bool,
    ready: bool,
    running: bool,
    budget: usize,
    plot: RefCell<Plot>,
}

impl VelcroInst {
    pub fn new() -> Self {
        let p: Vec<f32> = PARAMS.iter().map(|s| s.def).collect();
        Self {
            c: Core {
                sr: 48000.0,
                bpm: 120.0,
                os: 1,
                mx: Matrix::new(),
                osc: [OscShared::new(), OscShared::new(), OscShared::new()],
                noise: None,
                lfod: Default::default(),
                velc: None,
                notec: None,
                glfo: [Lfo::default(); LFO_COUNT],
                free: [0.0; LFO_COUNT],
                pz: [0.0; 128],
                px: [0.0; 128],
                py: [0.0; 128],
                active: 0,
                fft: Fft::new(),
                p: p.clone(),
            },
            voices: (0..VOICES).map(|_| Voice::new(&p)).collect(),
            newest: 0,
            b: Bufs::new(),
            work: Work::new(),
            sw: sampler::SpecWork::new(),
            rack: fx::Rack::new(),
            rng: Rng(SEED),
            keys: [Key::default(); MAX_KEYS],
            nkeys: 0,
            autos: [(0, 0.0); 64],
            nautos: 0,
            arp: Arp::new(),
            arp_on: false,
            latch: false,
            next_id: 1,
            count: 0,
            last_pitch: 60.0,
            half: [[Half::default(); 2]; 4],
            drain: 0,
            vol: p[P_G_VOL] * p[P_G_VOL],
            bus: [0.0; 2],
            out: [0.0; 2],
            tail: [0.0; 2],
            peak: [0.0; 2],
            scope: vec![0.0; SCOPE],
            sc_at: 0,
            sc_div: false,
            ready: false,
            running: false,
            budget: 0,
            plot: RefCell::new(Plot { f: filter::Filter::new(), re: vec![0.0; FFT_MAX], im: vec![0.0; FFT_MAX], key: [[f32::NAN; 6]; 2], out: [[0.0; 128]; 2] }),
            gp: p,
        }
    }

    // ---------------- background work ----------------

    fn want(&self, o: usize) -> i32 {
        self.c.p[OSC + o * OSC_STRIDE + O_WT] as i32
    }
    fn osc_is(&self, o: usize, ty: i32) -> bool {
        self.c.p[OSC + o * OSC_STRIDE + O_ON] > 0.5 && self.c.p[OSC + o * OSC_STRIDE + O_TYPE] as i32 == ty
    }
    /// One small piece of table building or sample analysis. False = idle.
    fn job(&mut self, all: bool) -> bool {
        for pass in 0..if all { 2 } else { 1 } {
            for o in 0..3 {
                if (pass == 1 || self.osc_is(o, 0)) && !self.c.osc[o].settled(self.want(o)) {
                    let w = self.want(o);
                    self.c.osc[o].build(w, &mut self.work);
                    return true;
                }
                let sh = &mut self.c.osc[o];
                if self.c.p[OSC + o * OSC_STRIDE + O_TYPE] as i32 == 4 && sh.ana.done < sh.ana.frames {
                    if let Some(s) = &sh.smp[0] {
                        sh.ana.step(s, &self.work.fft, &mut self.sw.re, &mut self.sw.im);
                        return true;
                    }
                }
            }
        }
        false
    }
    /// Before the first block everything selected is finished on the spot.
    fn settle(&mut self) {
        if !self.ready || self.running {
            return;
        }
        while self.job(false) {}
        for s in &mut self.c.osc {
            s.swap = false;
        }
        self.rack.settle(&self.c.p, self.c.sr);
    }

    // ---------------- notes ----------------

    fn mono(&self) -> bool {
        self.c.p[P_G_MONO] > 0.5
    }
    fn start_note(&mut self, pitch: f32, vel: f32, id: u32) {
        let c = &self.c;
        let held = self.voices.iter().position(|v| v.active && !v.dying && !v.released);
        let porta = c.p[P_G_PORTA] > 1e-4 && (held.is_some() || c.p[P_G_PALW] > 0.5);
        if self.count > 0 {
            self.last_pitch = self.voices[self.newest].pitch();
        }
        let from = (porta && self.count > 0).then_some(self.last_pitch);
        let mut envs = None;
        if self.mono() {
            if let (Some(i), true) = (held, c.p[P_G_LEG] > 0.5) {
                let v = &mut self.voices[i];
                v.from = if from.is_some() { v.pitch() } else { pitch };
                v.gt = if from.is_some() { 0.0 } else { 1.0 };
                v.set_note(c, pitch, vel);
                v.id = id;
                v.sustained = false;
                for (e, k) in v.m.env.iter_mut().zip(0..) {
                    if c.p[ENV + k * ENV_STRIDE + E_LEG] > 0.5 {
                        e.start();
                    }
                }
                self.newest = i;
                return;
            }
            envs = held.map(|i| self.voices[i].m.env);
            for v in self.voices.iter_mut().filter(|v| v.active) {
                v.kill();
            }
        } else {
            if c.p[P_G_SAME] > 0.5 {
                for v in self.voices.iter_mut().filter(|v| v.active && v.note == pitch) {
                    v.kill();
                }
            }
            let poly = (c.p[P_G_POLY] as usize).clamp(1, 16);
            while self.voices.iter().filter(|v| v.active && !v.dying).count() >= poly {
                self.steal();
            }
        }
        let free = self.voices.iter().position(|v| !v.active).unwrap_or_else(|| {
            let mut k = 0;
            for (i, v) in self.voices.iter().enumerate() {
                let worst = &self.voices[k];
                if (v.dying, -v.level()) > (worst.dying, -worst.level()) {
                    k = i;
                }
            }
            k
        });
        self.voices[free].start(&self.c, pitch, vel, id, self.count, from, envs.as_ref(), &mut self.rng);
        self.newest = free;
        // shared LFOs restart with a new phrase
        for i in 0..LFO_COUNT {
            let p = &self.c.p[LFO + i * LFO_STRIDE..][..LFO_STRIDE];
            if p[L_MONO] > 0.5 && held.is_none() && p[L_TRIG] as i32 != 2 || self.count == 0 {
                self.c.glfo[i].start(p, self.c.free[i], &mut self.rng);
            }
        }
        self.count = self.count.wrapping_add(1).max(1);
    }
    fn steal(&mut self) {
        let mode = self.c.p[P_G_STEAL] as i32;
        let newest = self.count;
        let best = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.active && !v.dying)
            .max_by(|(_, a), (_, b)| {
                // released voices go first, then by the chosen rule
                let score = |v: &Voice| match mode {
                    1 => v.seq as f32 - newest as f32,
                    2 => -v.note,
                    3 => v.note,
                    4 => -v.level(),
                    _ => newest.wrapping_sub(v.seq) as f32,
                };
                a.released.cmp(&b.released).then(score(a).total_cmp(&score(b)))
            })
            .map(|(i, _)| i);
        if let Some(i) = best {
            self.voices[i].kill();
        }
    }
    /// The key or arp step behind voice `id` ended.
    fn end_note(&mut self, id: u32, arp: bool) {
        let sus = self.c.p[P_K_SUS] > 0.5;
        let rv = self.c.p[P_K_RVEL];
        if self.mono() && !arp && !sus {
            // fall back to the most recent key still down
            let sounding = self.voices.iter().any(|v| v.active && !v.dying && v.id == id);
            if sounding && self.nkeys > 0 {
                let k = self.keys[self.nkeys - 1];
                self.start_note(k.pitch as f32, k.vel, k.id);
                return;
            }
        }
        for v in self.voices.iter_mut().filter(|v| v.active && v.id == id) {
            if sus && !arp {
                v.sustained = true;
            } else {
                v.release(rv);
            }
        }
    }
    fn press(&mut self, pitch: u8, vel: f32, left: f64) {
        let pitch = pitch.min(127);
        let vel = if vel.is_finite() { vel.clamp(0.0, 1.0) } else { 0.8 };
        if self.nkeys == MAX_KEYS {
            self.lift(0);
        }
        self.sync_arp();
        let id = self.id();
        self.keys[self.nkeys] = Key { pitch, vel, id, left };
        self.nkeys += 1;
        if self.arp_on {
            self.arp.press(&self.c.p, pitch, vel);
        } else {
            self.start_note(pitch as f32, vel, id);
        }
    }
    fn lift(&mut self, i: usize) {
        let k = self.keys[i];
        self.keys.copy_within(i + 1..self.nkeys, i);
        self.nkeys -= 1;
        if self.arp_on {
            let still = self.keys[..self.nkeys].iter().any(|q| q.pitch == k.pitch);
            self.arp.lift(&self.c.p, k.pitch, still);
        } else {
            self.end_note(k.id, false);
        }
    }
    fn id(&mut self) -> u32 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.next_id
    }
    /// React to the arpeggiator or its latch being switched.
    fn sync_arp(&mut self) {
        let on = self.c.p[P_R_ON] > 0.5;
        if on != self.arp_on {
            self.arp_on = on;
            self.arp.clear();
            self.nautos = 0;
            let rv = self.c.p[P_K_RVEL];
            for v in self.voices.iter_mut().filter(|v| v.active) {
                v.release(rv);
            }
            if on {
                for i in 0..self.nkeys {
                    self.arp.press(&self.c.p, self.keys[i].pitch, self.keys[i].vel);
                }
            }
        }
        let latch = self.c.p[P_R_LATCH] > 0.5;
        if self.latch && !latch {
            let k = &self.keys[..self.nkeys];
            self.arp.unlatch(|p| k.iter().any(|q| q.pitch == p));
        }
        self.latch = latch;
    }
    fn arp_step(&mut self) {
        let spb = 60.0 / self.c.bpm as f64 * self.c.sr as f64;
        let mut notes = [(0.0f32, 0.0f32, 0.0f64); MAX_KEYS];
        let mut n = 0;
        self.arp.fire(&self.c.p, spb, &mut self.rng, |q, v, g| {
            if n < MAX_KEYS {
                notes[n] = (q, v, g);
                n += 1;
            }
        });
        for (q, v, g) in &notes[..n] {
            let id = self.id();
            if self.nautos == self.autos.len() {
                self.end_note(self.autos[0].0, true);
                self.autos.copy_within(1.., 0);
                self.nautos -= 1;
            }
            self.autos[self.nautos] = (id, *g);
            self.nautos += 1;
            self.start_note(*q, *v, id);
        }
    }
    /// Fire everything due now; returns samples until the next event.
    fn events(&mut self) -> usize {
        let mut i = 0;
        while i < self.nautos {
            if self.autos[i].1 < 0.5 {
                let id = self.autos[i].0;
                self.autos.copy_within(i + 1..self.nautos, i);
                self.nautos -= 1;
                self.end_note(id, true);
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.nkeys {
            let l = self.keys[i].left;
            if (0.0..0.5).contains(&l) {
                self.lift(i);
            } else {
                i += 1;
            }
        }
        if self.arp_on && self.arp.due() < 0.5 {
            self.arp_step();
        }
        let mut next = f64::INFINITY;
        for k in &self.keys[..self.nkeys] {
            if k.left >= 0.0 {
                next = next.min(k.left);
            }
        }
        for a in &self.autos[..self.nautos] {
            next = next.min(a.1);
        }
        if self.arp_on {
            next = next.min(self.arp.due());
        }
        if next.is_finite() {
            (next.round() as usize).max(1)
        } else {
            usize::MAX
        }
    }

    // ---------------- audio ----------------

    fn recompile(&mut self) {
        let Core { mx, p, .. } = &mut self.c;
        for d in &mx.dst {
            self.gp[*d] = p[*d];
            for v in &mut self.voices {
                v.p[*d] = p[*d];
            }
        }
        mx.compile(p);
    }

    fn segment(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let dt = n as f32 / self.c.sr;
        let os = if self.c.p[P_G_OS] > 0.5 { 2 } else { 1 };
        if os != self.c.os {
            self.c.os = os;
            self.half = [[Half::default(); 2]; 4];
        }
        let nv = n * os;
        for i in 0..LFO_COUNT {
            let q = &self.voices[self.newest].p;
            let p = &q[LFO + i * LFO_STRIDE..][..LFO_STRIDE];
            let hz = Lfo::rate(p, q[P_G_LSCL], self.c.bpm);
            self.c.free[i] = (self.c.free[i] + hz * dt).fract();
            if p[L_MONO] > 0.5 {
                self.c.glfo[i].tick(p, hz, dt, &self.c.lfod[i], &mut self.rng);
            }
        }
        self.c.active = self.voices.iter().filter(|v| v.active && !v.dying).count();
        self.b.used = [false; 4];
        for o in &mut self.b.out {
            o[0][..nv].fill(0.0);
            o[1][..nv].fill(0.0);
        }
        let mut any = false;
        for (i, v) in self.voices.iter_mut().enumerate() {
            if v.active {
                any = true;
                v.tick(&self.c, dt, &mut self.rng);
                v.render(&self.c, &mut self.b, n, &mut self.rng);
            } else if i == self.newest && !self.c.mx.routes.is_empty() {
                // effects keep following LFOs and macros after the last note
                v.tick(&self.c, dt, &mut self.rng);
            }
        }
        for d in &self.c.mx.dst {
            self.gp[*d] = self.voices[self.newest].p[*d];
        }
        for o in &mut self.c.osc {
            o.swap = false;
        }
        self.drain = if any { 256 } else { self.drain.saturating_sub(n) };
        if os == 2 && self.drain > 0 {
            for (o, h) in self.b.out.iter_mut().zip(&mut self.half) {
                for (x, h) in o.iter_mut().zip(h) {
                    for i in 0..n {
                        x[i] = h.down(x[2 * i], x[2 * i + 1]);
                    }
                }
            }
            self.b.used = [true; 4];
        }
        // ---- buses ----
        let (sr, bpm) = (self.c.sr, self.c.bpm);
        let [main, b1, b2, direct] = &mut self.b.out;
        for (k, x) in [b1, b2].into_iter().enumerate() {
            let lv = self.gp[P_B1_LEVEL + k];
            let (g0, g1) = (self.bus[k], lv * lv);
            self.bus[k] = g1;
            if !self.b.used[1 + k] && !self.rack.any(1 + k, &self.gp) {
                continue;
            }
            let [xl, xr] = x;
            self.rack.run(1 + k, &self.gp, sr, bpm, &mut xl[..n], &mut xr[..n]);
            let to = if self.gp[P_B1_TO + k] > 0.5 { &mut *direct } else { &mut *main };
            for i in 0..n {
                let g = lerp(g0, g1, i as f32 / n as f32);
                to[0][i] += xl[i] * g;
                to[1][i] += xr[i] * g;
            }
        }
        let [ml, mr] = main;
        self.rack.run(0, &self.gp, sr, bpm, &mut ml[..n], &mut mr[..n]);
        let v1 = self.gp[P_G_VOL] * self.gp[P_G_VOL];
        let v0 = std::mem::replace(&mut self.vol, v1);
        let dv = (v1 - v0) / n as f32;
        let fall = (-1.0 / (0.15 * sr)).exp();
        let mut bad = false;
        for i in 0..n {
            let g = v0 + dv * i as f32;
            for (c, o) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                let x = (self.b.out[0][c][i] + self.b.out[3][c][i]) * g;
                bad |= !x.is_finite();
                let mut x = fin(x);
                if x.abs() > 3.0 {
                    x = x.signum() * (3.0 + 3.0 * tanh((x.abs() - 3.0) / 3.0));
                }
                x += self.tail[c];
                self.tail[c] *= 0.97;
                if self.tail[c].abs() < 1e-9 {
                    self.tail[c] = 0.0;
                }
                self.out[c] = x;
                self.peak[c] = (self.peak[c] * fall).max(x.abs());
                *o += x;
            }
            self.sc_div = !self.sc_div;
            if self.sc_div {
                self.scope[self.sc_at] = 0.5 * (self.out[0] + self.out[1]);
                self.sc_at = (self.sc_at + 1) % SCOPE;
            }
        }
        if bad {
            for v in &mut self.voices {
                v.active = false;
            }
            self.rack.reset();
            self.half = [[Half::default(); 2]; 4];
        }
    }

    /// Copy live display values (see docs/VELCRO.md "Monitor") into `out`.
    pub fn monitor(&self, out: &mut [f32]) {
        out.fill(0.0);
        if out.len() < 704 + SCOPE {
            return;
        }
        let v = &self.voices[self.newest];
        out[0] = self.voices.iter().filter(|v| v.active && !v.dying).count() as f32;
        let pitch = v.pitch();
        out[1] = pitch;
        for i in 0..ENV_COUNT {
            out[2 + i] = if v.active { v.m.env[i].v } else { 0.0 };
            out[32 + i] = if v.active { v.m.env[i].position() } else { -1.0 };
        }
        for i in 0..LFO_COUNT {
            let p = &self.c.p[LFO + i * LFO_STRIDE..];
            let f = if p[L_MONO] > 0.5 { &self.c.glfo[i] } else { &v.m.lfo[i] };
            out[12 + i] = f.x * f.amp;
            out[22 + i] = (f.ph + p[L_PHASE]).fract();
        }
        let mut plot = self.plot.borrow_mut();
        let Plot { f, re, im, key, out: res } = &mut *plot;
        for o in 0..3 {
            let q = &v.p[OSC + o * OSC_STRIDE..][..OSC_STRIDE];
            out[42 + o] = q[O_POS];
            if v.active {
                out[45 + o] = v.osc[o].playhead(&self.c.osc[o], q);
            }
            v.osc[o].wave(&self.c.osc[o], q, &mut out[64 + o * 128..192 + o * 128]);
        }
        for k in 0..2 {
            let q = &v.p[FILT + k * FILT_STRIDE..][..FILT_STRIDE];
            out[48 + k] = to_norm(FILT + k * FILT_STRIDE + F_CUT, q[F_CUT]);
            let hz = if v.active { v.cutoff(k, pitch) } else { q[F_CUT] };
            let want = [q[F_TYPE], hz, q[F_RES], q[F_DRV], q[F_VAR], q[F_MIX]];
            if want != key[k] {
                key[k] = want;
                let sr = self.c.sr * self.c.os as f32;
                filter::response(f, q[F_TYPE] as usize, hz, q[F_RES], q[F_DRV], q[F_VAR], q[F_MIX], sr, &self.c.fft, re, im, &mut res[k]);
            }
            out[448 + k * 128..576 + k * 128].copy_from_slice(&res[k]);
        }
        out[50] = if self.arp_on { self.arp.shown } else { -1.0 };
        out[51] = self.peak[0];
        out[52] = self.peak[1];
        for i in 0..SCOPE {
            out[704 + i] = self.scope[(self.sc_at + i) % SCOPE];
        }
        for x in out.iter_mut() {
            *x = fin(*x);
        }
    }
}
impl Default for VelcroInst {
    fn default() -> Self {
        Self::new()
    }
}

fn index(key: &str) -> Option<usize> {
    BY_KEY.binary_search_by(|i| PARAMS[*i as usize].key.cmp(key)).ok().map(|k| BY_KEY[k] as usize)
}

impl InstrumentDsp for VelcroInst {
    fn prepare(&mut self, sr: f32) {
        self.c.sr = if sr.is_finite() { sr.clamp(8000.0, 384_000.0) } else { 48000.0 };
        self.rack.prepare(self.c.sr);
        self.ready = true;
        self.running = false;
        self.recompile();
        self.reset();
        self.settle();
    }
    fn set_param(&mut self, key: &str, v: f32) {
        let Some(i) = index(key).filter(|_| v.is_finite()) else { return };
        let s = &PARAMS[i];
        let mut v = v.clamp(s.min, s.max);
        if s.flags & 2 != 0 {
            v = v.round();
        }
        if matches!(i, P_K_PZ | P_K_PX | P_K_PY) {
            // packed: note number + value · 0.999
            let note = v.floor().min(127.0);
            let x = ((v - note) / 0.999).clamp(0.0, 1.0);
            match i {
                P_K_PZ => self.c.pz[note as usize] = x,
                P_K_PY => self.c.py[note as usize] = x,
                // exactly 0 is the parameter's idle value, not a full bend of note 0
                _ if v == 0.0 => {}
                _ => self.c.px[note as usize] = if (x - 0.5).abs() < 1e-3 { 0.0 } else { x * 2.0 - 1.0 },
            }
            return;
        }
        if self.c.p[i] == v {
            return;
        }
        self.c.p[i] = v;
        if (MX..MX + MX_COUNT * MX_STRIDE).contains(&i) && !matches!((i - MX) % MX_STRIDE, M_AMT | M_CRV) {
            self.c.mx.dirty = true;
        }
        if !self.c.mx.is_dst[i] {
            self.gp[i] = v;
            for q in &mut self.voices {
                q.p[i] = v;
            }
        }
        if i == P_K_SUS && v < 0.5 {
            let rv = self.c.p[P_K_RVEL];
            for q in self.voices.iter_mut().filter(|q| q.active && q.sustained) {
                q.release(rv);
            }
        }
        self.settle();
    }
    fn set_sample(&mut self, slot: u32, buf: Option<Arc<SampleBuf>>) {
        let buf = buf.filter(|b| b.frames() > 1 && b.sample_rate > 0.0 && b.sample_rate.is_finite());
        let s = buf.map(Smp::new);
        let slot = slot as usize;
        if slot == 48 {
            self.c.noise = s;
        } else if slot < 48 {
            let o = &mut self.c.osc[slot / 16];
            let z = slot % 16;
            if z == 0 {
                match &s {
                    Some(s) => o.ana.alloc(s.len()),
                    None => o.ana.frames = 0,
                }
            }
            o.smp[z] = s;
            if z == 0 {
                o.reserve();
                o.touch_custom();
            }
        }
        self.settle();
    }
    fn set_data(&mut self, key: &str, value: &str) {
        let num = |pre: &str| key.strip_prefix(pre).and_then(|n| n.parse::<usize>().ok());
        if let Some(i) = num("lfo").filter(|i| (1..=LFO_COUNT).contains(i)) {
            self.c.lfod[i - 1] = LfoData { y: graph(value), path: path(value) };
        } else if let Some(i) = num("rm").filter(|i| *i < 6) {
            self.c.osc[i / 2].remap[i % 2] = graph(value).unwrap_or_else(default_remap);
        } else if let Some(i) = num("arp") {
            self.arp.set_slot(i, value);
        } else if let Some(i) = num("ms").filter(|i| *i < 3) {
            self.c.osc[i].zones = parse_rows(value)
                .filter(|r| r[..2].iter().all(|v| v.is_finite()) && (0.0..16.0).contains(&r[0]))
                .take(16)
                .map(|r| {
                    let or = |v: f32, d: f32| if v.is_finite() { v } else { d };
                    Zone { slot: r[0] as usize, root: r[1], lo: or(r[2], 0.0), hi: or(r[3], 127.0), vlo: or(r[4], 0.0), vhi: or(r[5], 127.0) }
                })
                .collect();
        } else if let Some(i) = num("wtn").filter(|i| *i < 3) {
            let o = &mut self.c.osc[i];
            let n = value.trim().parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
            if n != o.wtn {
                o.wtn = n;
                o.reserve();
                o.touch_custom();
            }
        } else if key == "velc" {
            self.c.velc = graph(value);
        } else if key == "notec" {
            self.c.notec = graph(value);
        }
        self.settle();
    }
    fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.c.bpm = bpm.clamp(10.0, 999.0) as f32;
        }
    }
    fn note_on(&mut self, pitch: u8, vel: f32) {
        if self.c.mx.dirty {
            self.recompile();
        }
        self.press(pitch, vel, -1.0);
    }
    fn note_off(&mut self, pitch: u8) {
        self.sync_arp();
        while let Some(i) = self.keys[..self.nkeys].iter().position(|k| k.pitch == pitch && k.left < 0.0) {
            self.lift(i);
        }
    }
    fn trigger(&mut self, pitch: u8, dur: f32, vel: f32) {
        if self.c.mx.dirty {
            self.recompile();
        }
        let d = if dur.is_finite() { dur.clamp(0.0, 3600.0) as f64 * self.c.sr as f64 } else { 1.0 };
        self.press(pitch, vel, d.max(1.0));
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.ready {
            return;
        }
        self.running = true;
        if self.c.mx.dirty {
            self.recompile();
        }
        self.sync_arp();
        self.budget += l.len();
        while self.budget >= 128 {
            self.budget -= 128;
            // hurry while nothing is sounding
            for _ in 0..if self.c.active == 0 { 4 } else { 1 } {
                if !self.job(true) {
                    break;
                }
            }
        }
        let total = l.len().min(r.len());
        let spb = 60.0 / self.c.bpm as f64 * self.c.sr as f64;
        let mut at = 0;
        while at < total {
            let n = self.events().min(SEG).min(total - at);
            self.segment(&mut l[at..at + n], &mut r[at..at + n]);
            for k in &mut self.keys[..self.nkeys] {
                if k.left >= 0.0 {
                    k.left = (k.left - n as f64).max(0.0);
                }
            }
            for a in &mut self.autos[..self.nautos] {
                a.1 -= n as f64;
            }
            if self.arp_on {
                self.arp.advance(&self.c.p, n, spb);
            }
            at += n;
        }
    }
    fn monitor_into(&mut self, out: &mut [f32]) -> bool {
        self.monitor(out);
        true
    }
    fn reset(&mut self) {
        for i in 0..2 {
            self.tail[i] = self.out[i];
            self.out[i] = 0.0;
        }
        for v in &mut self.voices {
            v.active = false;
            v.dying = false;
            v.released = true;
            v.sustained = false;
        }
        self.nkeys = 0;
        self.nautos = 0;
        self.arp.clear();
        self.rack.reset();
        self.half = [[Half::default(); 2]; 4];
        self.rng = Rng(SEED);
        self.count = 0;
        self.newest = 0;
        self.drain = 0;
        self.c.free = [0.0; LFO_COUNT];
        self.c.px = [0.0; 128];
        self.c.py = [0.0; 128];
        self.c.pz = [0.0; 128];
        self.peak = [0.0; 2];
        self.vol = self.gp[P_G_VOL] * self.gp[P_G_VOL];
        self.bus = [self.gp[P_B1_LEVEL].powi(2), self.gp[P_B2_LEVEL].powi(2)];
        self.scope.fill(0.0);
    }
}

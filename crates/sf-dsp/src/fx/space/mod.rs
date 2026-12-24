//! The extended Reverb (`reverb` with `mode` > 0; docs/REVERB.md). One DSP for
//! every engine: linked into the desktop app and compiled to
//! public/space.wasm for the browser, live and in exports. Mode 0, Classic, is
//! NOT here: it stays the original reverb so saved projects sound the same.
//!
//! Signal path, after two well-known designs (a predelay with feedback in
//! front of a choice of algorithms; tape echo feeding an echo chamber):
//!
//!   in -> + -> drive -> low cut / high cut -> predelay (wow) -+-> reverb -> treble,
//!         ^                                                   |            width, duck, mix
//!         +------------------ limiter <- feedback <-----------+
//!
//! Nebula puts the reverb itself inside that loop.
//!
//! Everything wet runs in blocks of 128 behind a FIFO. The 128 samples this
//! costs are taken off the predelay, so timing stays exact from 3 ms up. The
//! dry signal is never delayed.
#![allow(clippy::needless_range_loop)]

pub mod conv;
pub mod damp;
pub mod ir;
pub mod tank;

use crate::sample::SampleBuf;
use crate::traits::EffectDsp;
use conv::{Conv, TB};
use ir::{Builder, Kind, Spec};
use std::sync::Arc;
use tank::{Set, Tank};

pub const HB: usize = conv::HB;

/// key, min, max, default. Keys are saved in projects: append only.
pub const PARAMS: [(&str, f32, f32, f32); 32] = [
    ("size", 0.2, 10.0, 2.2),
    ("mix", 0.0, 1.0, 0.3),
    ("mode", 0.0, 7.0, 0.0),
    ("plate", 0.0, 3.0, 0.0),
    ("chamber", 0.0, 2.0, 0.0),
    ("place", 0.0, 8.0, 2.0),
    ("space", 0.0, 1.0, 0.5),
    ("pre", 0.0005, 2.0, 0.02),
    ("preSync", 0.0, 12.0, 0.0),
    ("preFb", 0.0, 1.0, 0.0),
    ("wow", 0.0, 1.0, 0.0),
    ("drive", 0.0, 1.0, 0.0),
    ("verb", 0.0, 1.0, 1.0),
    ("loCut", 20.0, 6400.0, 20.0),
    ("hiCut", 500.0, 20000.0, 20000.0),
    ("diff", 0.0, 1.0, 0.7),
    ("dens", 0.0, 1.0, 1.0),
    ("early", 0.0, 1.0, 0.5),
    ("dampType", 0.0, 7.0, 0.0),
    ("damp", 0.0, 1.0, 0.3),
    ("dampHz", 150.0, 16000.0, 5000.0),
    ("bass", 0.25, 2.5, 1.0),
    ("mod", 0.0, 1.0, 0.2),
    ("rate", 0.05, 8.0, 0.5),
    ("treble", -12.0, 12.0, 0.0),
    ("width", 0.0, 2.0, 1.0),
    ("duck", 0.0, 1.0, 0.0),
    ("freeze", 0.0, 1.0, 0.0),
    ("mic", 0.0, 2.0, 1.0),
    ("spk", 0.0, 1.0, 0.0),
    ("rev", 0.0, 1.0, 0.0),
    ("len", 0.25, 1.5, 1.0),
];
#[allow(non_upper_case_globals)]
mod p {
    pub const size: usize = 0;
    pub const mix: usize = 1;
    pub const mode: usize = 2;
    pub const plate: usize = 3;
    pub const chamber: usize = 4;
    pub const place: usize = 5;
    pub const space: usize = 6;
    pub const pre: usize = 7;
    pub const preSync: usize = 8;
    pub const preFb: usize = 9;
    pub const wow: usize = 10;
    pub const drive: usize = 11;
    pub const verb: usize = 12;
    pub const loCut: usize = 13;
    pub const hiCut: usize = 14;
    pub const diff: usize = 15;
    pub const dens: usize = 16;
    pub const early: usize = 17;
    pub const dampType: usize = 18;
    pub const damp: usize = 19;
    pub const dampHz: usize = 20;
    pub const bass: usize = 21;
    pub const mod_: usize = 22;
    pub const rate: usize = 23;
    pub const treble: usize = 24;
    pub const width: usize = 25;
    pub const duck: usize = 26;
    pub const freeze: usize = 27;
    pub const mic: usize = 28;
    pub const spk: usize = 29;
    pub const rev: usize = 30;
    pub const len: usize = 31;
}
pub const CLASSIC: usize = 0;
pub const ROOM: usize = 1;
pub const HALL: usize = 2;
pub const NEBULA: usize = 3;
pub const PLATE: usize = 4;
pub const CHAMBER: usize = 5;
pub const PLACE: usize = 6;
pub const FILE: usize = 7;

/// Synced predelay in beats: 1/64 1/32T 1/32 1/16T 1/16 1/8T 1/8 1/8D 1/4 1/4D 1/2 1 bar
const BEATS: [f32; 12] = [0.0625, 1.0 / 12.0, 0.125, 1.0 / 6.0, 0.25, 1.0 / 3.0, 0.5, 0.75, 1.0, 1.5, 2.0, 4.0];
const MAX_PRE: f32 = 4.0;
/// impulse samples prepared per 128-sample block while the audio runs
const SLICE: usize = 1024;

/// A value that glides linearly across one block.
#[derive(Clone, Copy, Default)]
struct Glide {
    v: f32,
    step: f32,
}
impl Glide {
    fn aim(&mut self, to: f32, fresh: bool) {
        if fresh {
            self.v = to;
        }
        self.step = (to - self.v) * 0.25 / HB as f32;
    }
    #[inline]
    fn next(&mut self) -> f32 {
        self.v += self.step;
        self.v
    }
}

/// 12 dB/oct state-variable filter, one channel.
#[derive(Clone, Copy, Default)]
struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    /// returns (low, high); g = tan(pi f/sr), Butterworth
    #[inline]
    fn run(&mut self, x: f32, g: f32) -> (f32, f32) {
        const R: f32 = core::f32::consts::SQRT_2;
        let h = (x - (R + g) * self.a - self.b) / (1.0 + R * g + g * g);
        let bp = g * h + self.a;
        self.a = g * h + bp;
        let lp = g * bp + self.b;
        self.b = g * bp + lp;
        (lp, h)
    }
}

/// tanh to within 0.03, monotonic, no library call.
#[inline]
fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

pub struct SpaceVerb {
    sr: f32,
    p: [f32; PARAMS.len()],
    bpm: f32,
    /// what is sounding; `p[mode]` is what is wanted
    mode: usize,
    file: Option<Arc<SampleBuf>>,
    file_no: u32,
    natural: f32,
    tank: Option<Box<Tank>>,
    conv: Option<Box<(Conv, Builder)>>,
    chunk: [Vec<f32>; 2],
    fill: usize,
    inb: [[f32; HB]; 2],
    out: [[f32; HB]; 2],
    pos: usize,
    line: [Vec<f32>; 2],
    lw: usize,
    dly: f32,
    wow: [f32; 2],
    lim: f32,
    loop_: [f32; 2],
    lc: [Svf; 2],
    hc: [Svf; 2],
    tr: [f32; 2],
    dc: [f32; 2],
    ch: [Vec<f32>; 2],
    cw: usize,
    cph: f32,
    env: f32,
    fb: Glide,
    drv: Glide,
    verb: Glide,
    treble: Glide,
    width: Glide,
    gate: f32,
    mix: f32,
    glc: f32,
    ghc: f32,
    cdep: Glide,
    fresh: bool,
}

impl Default for SpaceVerb {
    fn default() -> Self {
        Self::new()
    }
}

impl SpaceVerb {
    pub fn new() -> Self {
        Self {
            sr: 44_100.0,
            p: core::array::from_fn(|i| PARAMS[i].3),
            bpm: 120.0,
            mode: CLASSIC,
            file: None,
            file_no: 0,
            natural: 1.0,
            tank: None,
            conv: None,
            chunk: [vec![], vec![]],
            fill: 0,
            inb: [[0.0; HB]; 2],
            out: [[0.0; HB]; 2],
            pos: 0,
            line: [vec![], vec![]],
            lw: 0,
            dly: 0.0,
            wow: [0.0, 0.37],
            lim: 1.0,
            loop_: [0.0; 2],
            lc: [Svf::default(); 2],
            hc: [Svf::default(); 2],
            tr: [0.0; 2],
            dc: [0.0; 2],
            ch: [vec![], vec![]],
            cw: 0,
            cph: 0.0,
            env: 0.0,
            fb: Glide::default(),
            drv: Glide::default(),
            verb: Glide::default(),
            treble: Glide::default(),
            width: Glide::default(),
            gate: 0.0,
            mix: 0.3,
            glc: 0.0,
            ghc: 1.0,
            cdep: Glide::default(),
            fresh: true,
        }
    }
    pub fn wants_classic(&self) -> bool {
        self.want() == CLASSIC
    }
    fn want(&self) -> usize {
        self.p[p::mode] as usize
    }
    fn tanky(m: usize) -> bool {
        (ROOM..=NEBULA).contains(&m)
    }
    /// Allocate what the wanted mode needs. Never call from a native audio thread.
    pub fn allocate(&mut self) {
        let m = self.want();
        if m == CLASSIC {
            return;
        }
        if self.line[0].is_empty() {
            let n = ((MAX_PRE * 1.02 * self.sr) as usize).next_power_of_two();
            self.line = [vec![0.0; n], vec![0.0; n]];
            let n = ((0.03 * self.sr) as usize).next_power_of_two();
            self.ch = [vec![0.0; n], vec![0.0; n]];
        }
        if Self::tanky(m) {
            if self.tank.is_none() {
                self.tank = Some(Box::new(Tank::new(self.sr)));
            }
        } else if self.conv.is_none() {
            self.conv = Some(Box::new((Conv::new(self.sr), Builder::new(self.sr))));
            self.chunk = [vec![0.0; TB], vec![0.0; TB]];
        }
    }
    fn has(&self, m: usize) -> bool {
        m == CLASSIC || !self.line[0].is_empty() && if Self::tanky(m) { self.tank.is_some() } else { self.conv.is_some() }
    }
    /// Has something to say: a mode other than Classic is wanted and ready, or
    /// is still fading out.
    pub fn active(&self) -> bool {
        self.mode != CLASSIC || (self.want() != CLASSIC && self.has(self.want()))
    }

    fn damp(&self) -> damp::Damp {
        let q = &self.p;
        damp::damp(q[p::dampType] as usize, q[p::damp], q[p::dampHz], q[p::bass])
    }
    fn spec(&self) -> Spec {
        let q = &self.p;
        let kind = match self.mode {
            PLATE => Kind::Plate(q[p::plate] as usize),
            CHAMBER => Kind::Chamber(q[p::chamber] as usize),
            FILE => Kind::User,
            _ => Kind::Place(q[p::place] as usize),
        };
        let user = kind == Kind::User;
        let plate = matches!(kind, Kind::Plate(_));
        // settings a mode ignores are pinned, so moving them costs no rebuild
        Spec {
            kind,
            decay: if user { q[p::len] } else { q[p::size] },
            space: q[p::space],
            damp: self.damp(),
            diff: if user { 0.0 } else { q[p::diff] },
            sparse: !user && q[p::dens] < 0.5,
            early: if user || plate { 0.5 } else { q[p::early] },
            mic: if user || plate { 0 } else { q[p::mic] as usize },
            horn: !user && !plate && q[p::spk] >= 0.5,
            rev: q[p::rev] >= 0.5,
            file: if user { self.file_no } else { 0 },
        }
    }
    /// Loudness of the wet signal: impulse energy, close to Classic's at the
    /// default decay but growing more slowly with longer ones.
    fn energy(t: f32) -> f32 {
        0.15 * libm::powf(t.clamp(0.4, 12.0) / 2.2, 0.4)
    }

    /// Work on the next impulse, `budget` samples at most.
    fn build(&mut self, budget: usize) -> bool {
        if self.mode < PLATE {
            return true;
        }
        let spec = self.spec();
        let natural = self.natural;
        let Some(cv) = &mut self.conv else { return true };
        let (cv, b) = (&mut cv.0, &mut cv.1);
        if !cv.free() {
            return false;
        }
        if b.done() {
            if *b.spec() == spec {
                return true;
            }
            if spec.kind == Kind::User && self.file.is_none() {
                cv.drop_ir();
                return true;
            }
            b.start(spec, self.file.as_deref(), natural, cv.capacity());
            self.fill = 0;
        }
        let mut left = budget;
        while left > 0 {
            let n = left.min(TB - self.fill);
            let c = b.at / TB;
            let (l, r) = self.chunk.split_at_mut(1);
            b.gen(&mut l[0][self.fill..self.fill + n], &mut r[0][self.fill..self.fill + n], self.file.as_deref());
            self.fill += n;
            left -= n;
            // past the end, `gen` pads the last chunk with silence
            if self.fill == TB || b.done() {
                self.chunk[0][self.fill..].fill(0.0);
                self.chunk[1][self.fill..].fill(0.0);
                self.fill = 0;
                cv.put(c, &self.chunk[0], &self.chunk[1]);
                // the head always spans two chunks
                if b.done() && c == 0 {
                    self.chunk[0].fill(0.0);
                    self.chunk[1].fill(0.0);
                    cv.put(1, &self.chunk[0], &self.chunk[1]);
                }
            }
            if b.done() {
                let t = if spec.kind == Kind::User { natural * spec.decay } else { spec.decay };
                let e = (b.energy * 0.5).max(1e-12);
                cv.finish(b.len, libm::sqrtf(Self::energy(t) / e));
                return false;
            }
        }
        false
    }

    /// Control path (graph build, export start): allocate and finish every
    /// pending change now instead of over the next blocks.
    pub fn settle_now(&mut self) {
        self.allocate();
        self.switch();
        self.gate = 1.0;
        for _ in 0..4 {
            if self.build(usize::MAX) {
                break;
            }
            if let Some(c) = &mut self.conv {
                c.0.adopt();
            }
        }
    }
    fn switch(&mut self) {
        let m = self.want();
        if m == self.mode {
            return;
        }
        self.mode = m;
        self.quiet();
        if let Some(c) = &mut self.conv {
            c.0.drop_ir();
            c.1.cancel();
        }
    }
    fn quiet(&mut self) {
        for l in self.line.iter_mut().chain(self.ch.iter_mut()) {
            l.fill(0.0);
        }
        if let Some(t) = &mut self.tank {
            t.clear();
        }
        if let Some(c) = &mut self.conv {
            c.0.clear();
        }
        self.loop_ = [0.0; 2];
        self.lc = [Svf::default(); 2];
        self.hc = [Svf::default(); 2];
        self.tr = [0.0; 2];
        self.dc = [0.0; 2];
        self.lim = 1.0;
        self.env = 0.0;
        self.fresh = true;
    }

    fn block(&mut self) {
        let sr = self.sr;
        let x = self.inb;
        let q = self.p;
        // mode change: fade the old one out over a block, then swap
        let want = self.want();
        if want != self.mode && self.gate <= 0.0 && self.has(want) {
            self.switch();
        }
        let ready = self.mode < PLATE || self.conv.as_ref().is_some_and(|c| !c.0.empty());
        // a mode whose memory is not there yet (native: until the graph is
        // rebuilt) must not silence the one that is playing
        let open = if (want == self.mode || !self.has(want)) && ready { 1.0 } else { 0.0 };
        let g0 = self.gate;
        self.gate = open;
        self.build(SLICE);
        if self.mode == CLASSIC || self.line[0].is_empty() {
            self.out = [[0.0; HB]; 2];
            return;
        }
        let fresh = self.fresh;
        self.fresh = false;

        // --- predelay loop ---
        let secs = match q[p::preSync] as usize {
            0 => q[p::pre],
            n => BEATS[(n - 1).min(BEATS.len() - 1)] * 60.0 / self.bpm.max(20.0),
        };
        let want = (secs * sr).clamp(1.0, MAX_PRE * sr);
        // whole samples: long feedback repeats then lose nothing per lap
        let want = if want > 512.0 { libm::roundf(want) } else { want };
        let from = if fresh { want } else { self.dly };
        // moving the time bends the pitch, like tape, by up to an octave
        let to = from + ((want - from) * 0.05).clamp(-64.0, 128.0);
        self.dly = if (want - to).abs() < 0.01 { want } else { to };
        let dstep = (self.dly - from) / HB as f32;
        self.fb.aim(q[p::preFb], fresh);
        self.drv.aim(q[p::drive], fresh);
        self.verb.aim(q[p::verb], fresh);
        let tan = |hz: f32| libm::tanf(core::f32::consts::PI * (hz / sr).min(0.47));
        let k = if fresh { 1.0 } else { 0.25 };
        self.glc += (tan(q[p::loCut]) - self.glc) * k;
        self.ghc += (tan(q[p::hiCut]) - self.ghc) * k;
        let (locut, hicut) = (q[p::loCut] > 20.5, q[p::hiCut] < 19_900.0);
        let wow = q[p::wow] * q[p::wow] * 0.0035 * sr;
        let wstep = [0.61 / sr, 5.3 / sr];
        let tanky = Self::tanky(self.mode);
        let nebula = self.mode == NEBULA;
        let freeze = q[p::freeze] >= 0.5 && matches!(self.mode, ROOM | HALL);
        let energy = Self::energy(q[p::size]);
        if tanky {
            let set = Set {
                hall: self.mode != ROOM,
                decay: q[p::size],
                space: q[p::space],
                diff: q[p::diff],
                sparse: q[p::dens] < 0.5,
                early: if nebula { 0.0 } else { q[p::early] },
                damp: self.damp(),
                depth: q[p::mod_],
                rate: q[p::rate],
                freeze,
            };
            if let Some(t) = &mut self.tank {
                t.block(&set, energy);
            }
        }
        // inside its own loop the tank must pass sound on at the level it came in
        let unity = 1.0 / libm::sqrtf(energy);
        let mask = self.line[0].len() - 1;
        let mut wet = [[0.0f32; HB]; 2];
        let mut echo = [[0.0f32; HB]; 2];
        let rel = 1.0 - libm::expf(-1.0 / (0.12 * sr));
        for i in 0..HB {
            let d = from + dstep * (i + 1) as f32;
            let drv = self.drv.next();
            let g = 1.0 + 9.0 * drv * drv;
            let bias = 0.3 * drv;
            let fb = self.fb.next();
            for (w, s) in self.wow.iter_mut().zip(wstep) {
                *w += s;
                if *w >= 1.0 {
                    *w -= 1.0;
                }
            }
            let sway = if wow > 0.0 {
                wow * (1.15 + libm::sinf(core::f32::consts::TAU * self.wow[0]) + 0.12 * libm::sinf(core::f32::consts::TAU * self.wow[1]))
            } else {
                0.0
            };
            for c in 0..2 {
                let mut v = x[c][i] + self.loop_[c] * fb * self.lim;
                if drv > 0.0005 {
                    // unity for quiet sound, so repeats never grow on their own
                    let y = soft(g * v + bias) - soft(bias);
                    self.dc[c] += (y - self.dc[c]) * (30.0 / sr);
                    v = (y - self.dc[c]) / g;
                }
                if locut {
                    v = self.lc[c].run(v, self.glc).1;
                }
                if hicut {
                    v = self.hc[c].run(v, self.ghc).0;
                }
                self.line[c][self.lw & mask] = v;
                let read = |d: f32| {
                    let d = d.max(0.0);
                    let n = d as usize;
                    let a = self.line[c][self.lw.wrapping_sub(n) & mask];
                    let b = self.line[c][self.lw.wrapping_sub(n + 1) & mask];
                    a + (b - a) * (d - n as f32)
                };
                // the loop runs one sample round, hence the -1
                self.loop_[c] = read(d - 1.0 + sway);
                echo[c][i] = read(d - HB as f32 + sway);
            }
            self.lw = self.lw.wrapping_add(1);
            // make up what the drive took off the peaks
            let make = libm::sqrtf(g);
            let (a, b) = (echo[0][i] * make, echo[1][i] * make);
            echo[0][i] = a;
            echo[1][i] = b;
            if tanky {
                if let Some(t) = &mut self.tank {
                    let (l, r) = t.sample(a, b);
                    wet[0][i] = l;
                    wet[1][i] = r;
                    if nebula {
                        self.loop_ = [l * unity * 0.9, r * unity * 0.9];
                    }
                }
            }
            // keeps full feedback at the level it was fed
            let pk = self.loop_[0].abs().max(self.loop_[1].abs());
            let lim = if pk > 0.9 { 0.9 / pk } else { 1.0 };
            self.lim = if lim < self.lim { lim } else { self.lim + (lim - self.lim) * rel };
        }
        if !tanky {
            if let Some(c) = &mut self.conv {
                c.0.block(&echo, &mut wet);
            }
            self.sway(&mut wet, q[p::mod_], q[p::rate], fresh);
        }

        // --- output ---
        self.treble.aim(libm::powf(10.0, q[p::treble] / 20.0), fresh);
        self.width.aim(q[p::width], fresh);
        let g = tan(3500.0);
        let kt = g / (1.0 + g);
        let (atk, slow) = (1.0 - libm::expf(-1.0 / (0.004 * sr)), 1.0 - libm::expf(-1.0 / (0.22 * sr)));
        for i in 0..HB {
            let verb = self.verb.next();
            // equal power between the echoes and the reverb
            let (ge, gv) = (libm::sqrtf((1.0 - verb).max(0.0)), libm::sqrtf(verb.max(0.0)));
            let (tg, w) = (self.treble.next(), self.width.next());
            let pk = x[0][i].abs().max(x[1][i].abs());
            self.env += (pk - self.env) * if pk > self.env { atk } else { slow };
            let duck = 1.0 - q[p::duck] * (self.env * 3.5).min(1.0);
            let gate = g0 + (open - g0) * (i + 1) as f32 / HB as f32;
            let mut y = [0.0f32; 2];
            for c in 0..2 {
                let v = echo[c][i] * ge + wet[c][i] * gv;
                let p = (v - self.tr[c]) * kt;
                let lo = p + self.tr[c];
                self.tr[c] = lo + p;
                y[c] = lo + (v - lo) * tg;
            }
            let (m, s) = ((y[0] + y[1]) * 0.5, (y[0] - y[1]) * 0.5 * w);
            self.out[0][i] = (m + s) * duck * gate;
            self.out[1][i] = (m - s) * duck * gate;
        }
        for v in self.lc.iter_mut().chain(self.hc.iter_mut()) {
            if !v.a.is_finite() || !v.b.is_finite() {
                *v = Svf::default();
            }
        }
    }

    /// Modulation for the convolution modes: the impulse cannot move, so its
    /// output drifts through two short delays in opposite directions.
    fn sway(&mut self, wet: &mut [[f32; HB]; 2], depth: f32, rate: f32, fresh: bool) {
        self.cdep.aim(depth * depth * 0.004 * self.sr, fresh);
        let mask = self.ch[0].len() - 1;
        for i in 0..HB {
            let d = self.cdep.next().max(0.0);
            self.cph += rate / self.sr;
            if self.cph >= 1.0 {
                self.cph -= 1.0;
            }
            for c in 0..2 {
                self.ch[c][self.cw & mask] = wet[c][i];
                if d > 0.01 {
                    let a = core::f32::consts::TAU * (self.cph + 0.4 * c as f32);
                    let t = d * (1.0 + libm::sinf(a));
                    let n = t as usize;
                    let (p, q) = (self.ch[c][self.cw.wrapping_sub(n) & mask], self.ch[c][self.cw.wrapping_sub(n + 1) & mask]);
                    wet[c][i] = p + (q - p) * (t - n as f32);
                }
            }
            self.cw = self.cw.wrapping_add(1);
        }
    }
}

impl EffectDsp for SpaceVerb {
    fn prepare(&mut self, sample_rate: f32) {
        self.sr = sample_rate.max(8000.0);
        self.tank = None;
        self.conv = None;
        self.line = [vec![], vec![]];
        self.mode = CLASSIC;
        self.gate = 0.0;
        self.fresh = true;
        self.mix = self.p[p::mix];
    }
    fn set_param(&mut self, key: &str, value: f32) {
        if let Some(i) = PARAMS.iter().position(|q| q.0 == key) {
            let v = value.clamp(PARAMS[i].1, PARAMS[i].2);
            // list choices: whole numbers
            self.p[i] = if matches!(i, p::mode | p::plate | p::chamber | p::place | p::preSync | p::dampType | p::mic) { libm::roundf(v) } else { v };
        }
    }
    fn set_sample(&mut self, buf: Option<Arc<SampleBuf>>) {
        self.natural = buf.as_deref().map_or(1.0, ir::measure);
        self.file = buf;
        self.file_no = self.file_no.wrapping_add(1);
    }
    fn settle(&mut self) {
        self.settle_now();
        self.mix = self.p[p::mix];
    }
    fn tick(&mut self, _pos: f64, _playing: bool, bpm: f64) {
        self.bpm = bpm as f32;
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let k = 1.0 - libm::expf(-1.0 / (0.008 * self.sr));
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let i = self.pos;
            let wet = [self.out[0][i], self.out[1][i]];
            self.inb[0][i] = *l;
            self.inb[1][i] = *r;
            self.mix += (self.p[p::mix] - self.mix) * k;
            *l += (wet[0] - *l) * self.mix;
            *r += (wet[1] - *r) * self.mix;
            self.pos += 1;
            if self.pos == HB {
                self.pos = 0;
                self.block();
            }
        }
    }
    fn reset(&mut self) {
        self.quiet();
        self.out = [[0.0; HB]; 2];
        self.pos = 0;
    }
}
#[cfg(test)]
mod tests;

//! Arpeggiator: turns held keys into timed notes.
use super::modsrc::div_beats;
use super::params::*;
use super::util::*;

pub const MAX_KEYS: usize = 64;
#[derive(Clone, Copy, Default)]
pub struct Key {
    pub pitch: u8,
    pub vel: f32,
    pub id: u32,
    /// samples until automatic release; negative = until note_off
    pub left: f64,
}
#[derive(Clone, Copy)]
pub struct Step {
    pub on: bool,
    pub semi: f32,
    pub vel: f32,
    pub gate: f32,
}
pub struct Arp {
    pub slots: Vec<Vec<Step>>,
    /// held (or latched) notes in playing order
    held: [(u8, f32); MAX_KEYS],
    n: usize,
    down: usize,
    /// samples to the next step
    wait: f64,
    step: u32,
    count: u32,
    pub shown: f32,
    last_rand: usize,
}
impl Arp {
    pub fn new() -> Self {
        Self { slots: (0..12).map(|_| vec![]).collect(), held: [(0, 0.0); MAX_KEYS], n: 0, down: 0, wait: 0.0, step: 0, count: 0, shown: -1.0, last_rand: 0 }
    }
    pub fn set_slot(&mut self, i: usize, s: &str) {
        let or = |v: f32, d: f32| if v.is_finite() { v } else { d };
        if let Some(d) = self.slots.get_mut(i) {
            *d = parse_rows(s)
                .take(32)
                .map(|r| Step { on: or(r[0], 1.0) > 0.5, semi: or(r[1], 0.0).clamp(-48.0, 48.0), vel: or(r[2], 1.0).clamp(0.0, 1.0), gate: or(r[3], 1.0).clamp(0.01, 4.0) })
                .collect();
        }
    }
    pub fn clear(&mut self) {
        self.n = 0;
        self.down = 0;
        self.wait = 0.0;
        self.step = 0;
        self.count = 0;
        self.shown = -1.0;
    }
    pub fn press(&mut self, p: &[f32], pitch: u8, vel: f32) {
        if self.down == 0 {
            // a new phrase replaces latched notes
            self.n = 0;
        }
        self.down += 1;
        let first = self.n == 0;
        if let Some(h) = self.held[..self.n].iter_mut().find(|h| h.0 == pitch) {
            h.1 = vel;
        } else if self.n < MAX_KEYS {
            self.held[self.n] = (pitch, vel);
            self.n += 1;
        }
        let retr = p[P_R_RETR] as i32;
        if (first && retr == 1) || retr == 2 {
            self.step = 0;
            self.count = 0;
            self.wait = 0.0;
        } else if first {
            self.count = 0;
        }
    }
    /// `still`: another key still holds this pitch.
    pub fn lift(&mut self, p: &[f32], pitch: u8, still: bool) {
        self.down = self.down.saturating_sub(1);
        if still || p[P_R_LATCH] > 0.5 {
            return;
        }
        if let Some(i) = self.held[..self.n].iter().position(|h| h.0 == pitch) {
            self.held.copy_within(i + 1..self.n, i);
            self.n -= 1;
        }
    }
    /// Latch switched off: drop notes nobody holds.
    pub fn unlatch(&mut self, held: impl Fn(u8) -> bool) {
        let mut k = 0;
        for i in 0..self.n {
            if held(self.held[i].0) {
                self.held[k] = self.held[i];
                k += 1;
            }
        }
        self.n = k;
    }
    /// Samples until the next step is due (∞ when nothing is held).
    pub fn due(&self) -> f64 {
        if self.n == 0 {
            f64::INFINITY
        } else {
            self.wait.max(0.0)
        }
    }
    pub fn advance(&mut self, p: &[f32], n: usize, spb: f64) {
        self.wait -= n as f64;
        if self.n == 0 && self.wait <= 0.0 {
            // free-running clock while no key is down (Retrigger = Off)
            self.wait += self.len(p, spb);
            self.step = self.step.wrapping_add(1);
            self.shown = -1.0;
        }
    }
    fn len(&self, p: &[f32], spb: f64) -> f64 {
        let base = div_beats(p[P_R_DIV]) as f64 * spb;
        let sw = p[P_R_SWING] as f64 * 0.5;
        (base * if self.step & 1 == 0 { 1.0 + sw } else { 1.0 - sw }).max(32.0)
    }
    /// Play the step that is due: `emit(pitch, velocity, gate in samples)`.
    pub fn fire(&mut self, p: &[f32], spb: f64, rng: &mut Rng, mut emit: impl FnMut(f32, f32, f64)) {
        let len = self.len(p, spb);
        self.wait += len;
        let n = self.n;
        let mut up = self.held;
        up[..n].sort_unstable_by_key(|h| h.0);
        let shape = p[P_R_SHAPE] as usize;
        let rep = (p[P_R_REP] as u32).max(1);
        let k = self.step / rep + p[P_R_OFF] as u32;
        self.step = self.step.wrapping_add(1);
        let hit = rng.uni() < p[P_R_PROB] || p[P_R_PROB] >= 1.0;
        let range = (p[P_R_RANGE] as u32).max(1);
        // velocity decays towards the target, step by step
        let keep = (1.0 - p[P_R_VDEC]).powi(self.count.min(4000) as i32);
        self.count += 1;
        let vel = |v: f32| (p[P_R_VTGT] + (v - p[P_R_VTGT]) * keep).clamp(0.0, 1.0);
        let gate = len * p[P_R_GATE] as f64;
        let mut play = |h: (u8, f32), oct: u32, semi: f32, vm: f32, gm: f32| {
            if hit {
                let mut q = h.0 as f32 + oct as f32 * p[P_R_SHIFT] + semi;
                while q > 127.0 {
                    q -= 12.0;
                }
                while q < 0.0 {
                    q += 12.0;
                }
                emit(q, vel(h.1) * vm, (gate * gm as f64).max(1.0));
            }
        };
        let m = n as u32;
        if shape == 8 {
            self.shown = (k % range) as f32;
            for h in &up[..n] {
                play(*h, k % range, 0.0, 1.0, 1.0);
            }
            return;
        }
        if shape == 9 {
            let pat = &self.slots[(p[P_R_SLOT] as usize).min(11)];
            let j = if pat.is_empty() { k as usize % 16 } else { k as usize % pat.len() };
            self.shown = j as f32;
            let s = pat.get(j).copied().unwrap_or(Step { on: true, semi: 0.0, vel: 1.0, gate: 1.0 });
            if s.on {
                let i = k % (m * range);
                play(up[(i % m) as usize], i / m, s.semi, s.vel, s.gate);
            }
            return;
        }
        let t = m * range;
        let (i, src) = match shape {
            0 => (k % t, &up),
            1 => (t - 1 - k % t, &up),
            2 | 3 => {
                let c = (2 * t).saturating_sub(2).max(1);
                let j = k % c;
                let j = if j < t { j } else { c - j };
                (if shape == 2 { j } else { t - 1 - j }, &up)
            }
            4 | 5 => {
                // outside in / inside out
                let j = if shape == 4 { k % t } else { t - 1 - k % t };
                (if j % 2 == 0 { j / 2 } else { t - 1 - j / 2 }, &up)
            }
            6 => (k % t, &self.held),
            _ => {
                let mut j = rng.next() as usize % t as usize;
                if t > 2 && j == self.last_rand {
                    j = (j + 1) % t as usize;
                }
                self.last_rand = j;
                (j as u32, &up)
            }
        };
        self.shown = i as f32;
        play(src[(i % m) as usize], i / m, 0.0, 1.0, 1.0);
    }
}

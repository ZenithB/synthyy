//! `kitbash` instrument — line-for-line port of the `sf-kitbash` AudioWorklet
//! (public/sf-kitbash.js), the canonical DSP for this device. Any change
//! there must land here too (CLAUDE.md: render-path parity).
//!
//! 16 pads × 4 layers of samples. Per layer: level, tune, start, delay,
//! decay. Per pad: level, pan, tune, tone (one-pole LP below 0 / HP above),
//! drive (tanh), choke group, and the layer Mode — Stack (all layers),
//! Velocity (one, by how hard), Cycle (round robin) or Random (seeded
//! xorshift32). 32 voices, oldest stolen; 1 ms attack, −60 dB at `decay`
//! (the maximum plays the whole sample); chokes fade 5 ms.
//!
//! Samples arrive through `set_sample(slot = pad × 4 + layer, …)` from
//! TrackJSON.inst.layers. Pitch = pad index (0–15); note_off is a no-op.
//! The worklet runs in JS doubles, so all voice state is f64 here.

use crate::sample::SampleBuf;
use crate::traits::InstrumentDsp;
use std::sync::Arc;

pub const PADS: usize = 16;
pub const LAYERS: usize = 4;
const SLOTS: usize = PADS * LAYERS;
const MAX_VOICES: usize = 32;
const SEED: u32 = 0x1f2e_3d4c;
const MUTE_DB: f64 = -60.0;
const FULL_DECAY: f64 = 3.99;
/// Notes 16 + pad × 4 + layer audition one layer (see `hit`).
pub const AUDITION_BASE: usize = 16;

#[derive(Clone, Copy)]
struct PadP {
    level: f64,
    pan: f64,
    tune: f64,
    tone: f64,
    drive: f64,
    choke: f64,
    mode: f64,
}

#[derive(Clone, Copy)]
struct LayerP {
    level: f64,
    tune: f64,
    start: f64,
    delay: f64,
    decay: f64,
}

#[derive(Clone, Copy, Default)]
struct Voice {
    on: bool,
    pad: usize,
    slot: usize,
    pos: f64,
    step: f64,
    delay: i64,
    age: i64,
    env: f64,
    dk: f64,
    gain: f64,
    choke: i64,
    stamp: f64,
    lp_l: f64,
    lp_r: f64,
}

pub struct KitbashInst {
    sr: f64,
    pads: [PadP; PADS],
    layers: [LayerP; SLOTS],
    samples: Vec<Option<Arc<SampleBuf>>>,
    voices: [Voice; MAX_VOICES],
    stamp: f64,
    rr: [usize; PADS],
    rng: u32,
    att_len: i64,
    choke_len: i64,
    // per-block derived values (preallocated)
    gl: [f64; PADS],
    gr: [f64; PADS],
    tone: [f64; PADS],
    tg: [f64; PADS],
    drv: [f64; PADS],
    drv_n: [f64; PADS],
}

#[inline]
fn round_half_up(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

impl KitbashInst {
    pub fn new() -> Self {
        let mut k = Self {
            sr: 44_100.0,
            pads: [PadP { level: 0.0, pan: 0.0, tune: 0.0, tone: 0.0, drive: 0.0, choke: 0.0, mode: 0.0 }; PADS],
            layers: [LayerP { level: 0.0, tune: 0.0, start: 0.0, delay: 0.0, decay: 4.0 }; SLOTS],
            samples: vec![None; SLOTS],
            voices: [Voice::default(); MAX_VOICES],
            stamp: 0.0,
            rr: [0; PADS],
            rng: SEED,
            att_len: 1,
            choke_len: 1,
            gl: [1.0; PADS],
            gr: [1.0; PADS],
            tone: [0.0; PADS],
            tg: [0.0; PADS],
            drv: [1.0; PADS],
            drv_n: [1.0; PADS],
        };
        k.prepare(44_100.0);
        k
    }

    fn rand(&mut self) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x as f64 / 4_294_967_296.0
    }

    /// A hit on `pad` cuts the other pads of its choke group (5 ms fade).
    fn choke(&mut self, pad: usize) {
        let g = self.pads[pad].choke.round() as i64;
        if g > 0 {
            for v in 0..MAX_VOICES {
                let vp = self.voices[v].pad;
                if self.voices[v].on && vp != pad && self.pads[vp].choke.round() as i64 == g && self.voices[v].choke == 0 {
                    self.voices[v].choke = self.choke_len;
                }
            }
        }
    }

    fn layer_on(&self, pad: usize, j: usize) -> bool {
        let slot = pad * LAYERS + j;
        self.samples[slot].as_ref().is_some_and(|b| !b.l.is_empty()) && self.layers[slot].level > MUTE_DB
    }

    /// Notes 0–15 are the pads; notes 16–79 audition ONE layer
    /// (16 + pad × 4 + layer) through its pad's pan, tune, tone, drive and
    /// choke — the worklet's `hit` (see its doc).
    fn hit(&mut self, pad: usize, vel: f64) {
        if (AUDITION_BASE..AUDITION_BASE + SLOTS).contains(&pad) {
            let slot = pad - AUDITION_BASE;
            let pad = slot / LAYERS;
            self.choke(pad);
            if self.samples[slot].is_some() {
                self.start_voice(pad, slot % LAYERS, vel.clamp(0.0, 1.0));
            }
            return;
        }
        if pad >= PADS {
            return;
        }
        let vel = vel.clamp(0.0, 1.0);
        self.choke(pad);
        let mut on = [0usize; LAYERS];
        let mut n = 0;
        for j in 0..LAYERS {
            if self.layer_on(pad, j) {
                on[n] = j;
                n += 1;
            }
        }
        if n == 0 {
            return;
        }
        let mode = self.pads[pad].mode.round() as i64;
        match mode {
            1 => {
                let k = ((vel * n as f64).floor() as usize).min(n - 1);
                self.start_voice(pad, on[k], vel);
            }
            2 => {
                let k = self.rr[pad] % n;
                self.rr[pad] = (self.rr[pad] + 1) % n;
                self.start_voice(pad, on[k], vel);
            }
            3 => {
                let k = ((self.rand() * n as f64).floor() as usize).min(n - 1);
                self.start_voice(pad, on[k], vel);
            }
            _ => {
                for &j in on.iter().take(n) {
                    self.start_voice(pad, j, vel);
                }
            }
        }
    }

    fn start_voice(&mut self, pad: usize, j: usize, vel: f64) {
        let slot = pad * LAYERS + j;
        let (len, src_rate) = match &self.samples[slot] {
            Some(b) => (b.l.len(), if b.sample_rate > 0.0 { b.sample_rate as f64 } else { self.sr }),
            None => return,
        };
        let mut v = usize::MAX;
        for k in 0..MAX_VOICES {
            if !self.voices[k].on {
                v = k;
                break;
            }
        }
        if v == usize::MAX {
            v = 0;
            for k in 1..MAX_VOICES {
                if self.voices[k].stamp < self.voices[v].stamp {
                    v = k;
                }
            }
        }
        let pp = self.pads[pad];
        let lp = self.layers[slot];
        let tune = pp.tune + lp.tune;
        self.stamp += 1.0;
        let dec = lp.decay;
        self.voices[v] = Voice {
            on: true,
            pad,
            slot,
            pos: lp.start.clamp(0.0, 0.95) * len as f64,
            step: (2f64).powf(tune / 12.0) * src_rate / self.sr,
            delay: round_half_up(lp.delay.clamp(0.0, 0.05) * self.sr),
            age: 0,
            env: 1.0,
            dk: if dec >= FULL_DECAY { 1.0 } else { ((0.001f64).ln() / (dec.max(0.01) * self.sr)).exp() },
            gain: vel * (10f64).powf((pp.level + lp.level) / 20.0),
            choke: 0,
            stamp: self.stamp,
            lp_l: 0.0,
            lp_r: 0.0,
        };
    }
}

impl Default for KitbashInst {
    fn default() -> Self {
        Self::new()
    }
}

/// "p3_tone" → (3, None, "tone"); "p3l2_decay" → (3, Some(2), "decay").
fn parse_key(key: &str) -> Option<(usize, Option<usize>, &str)> {
    let rest = key.strip_prefix('p')?;
    let (head, name) = rest.split_once('_')?;
    if let Some((pi, li)) = head.split_once('l') {
        let p: usize = pi.parse().ok()?;
        let l: usize = li.parse().ok()?;
        (p < PADS && l < LAYERS).then_some((p, Some(l), name))
    } else {
        let p: usize = head.parse().ok()?;
        (p < PADS).then_some((p, None, name))
    }
}

impl InstrumentDsp for KitbashInst {
    fn prepare(&mut self, sample_rate: f32) {
        self.sr = sample_rate.max(1.0) as f64;
        self.att_len = round_half_up(0.001 * self.sr).max(1);
        self.choke_len = round_half_up(0.005 * self.sr).max(1);
        self.reset();
    }

    fn set_param(&mut self, key: &str, value: f32) {
        let v = value as f64;
        if !v.is_finite() {
            return;
        }
        let Some((p, l, name)) = parse_key(key) else { return };
        match l {
            None => {
                let pp = &mut self.pads[p];
                match name {
                    "level" => pp.level = v,
                    "pan" => pp.pan = v,
                    "tune" => pp.tune = v,
                    "tone" => pp.tone = v,
                    "drive" => pp.drive = v,
                    "choke" => pp.choke = v,
                    "mode" => pp.mode = v,
                    _ => {}
                }
            }
            Some(j) => {
                let lp = &mut self.layers[p * LAYERS + j];
                match name {
                    "level" => lp.level = v,
                    "tune" => lp.tune = v,
                    "start" => lp.start = v,
                    "delay" => lp.delay = v,
                    "decay" => lp.decay = v,
                    _ => {}
                }
            }
        }
    }

    fn note_on(&mut self, pitch: u8, vel: f32) {
        self.hit(pitch as usize, vel as f64);
    }

    fn note_off(&mut self, _pitch: u8) {}

    fn trigger(&mut self, pitch: u8, _dur_sec: f32, vel: f32) {
        self.hit(pitch as usize, vel as f64);
    }

    fn set_sample(&mut self, slot: u32, buf: Option<Arc<SampleBuf>>) {
        if let Some(s) = self.samples.get_mut(slot as usize) {
            *s = buf;
        }
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.process_split(l, r, 0, &mut [], &mut [])
    }

    fn process_split(&mut self, l: &mut [f32], r: &mut [f32], mask: u32, pads_l: &mut [Vec<f32>], pads_r: &mut [Vec<f32>]) {
        // a routed pad needs its buffer; without one it stays on the track
        let mut mask = mask;
        for p in 0..PADS {
            if mask & (1 << p) != 0 && (pads_l.len() <= p || pads_r.len() <= p) {
                mask &= !(1 << p);
            }
        }
        let sr = self.sr;
        let two_pi = 2.0 * std::f64::consts::PI;
        for i in 0..PADS {
            let pan = self.pads[i].pan.clamp(-1.0, 1.0);
            self.gl[i] = (1.0 - pan).min(1.0);
            self.gr[i] = (1.0 + pan).min(1.0);
            let t = self.pads[i].tone.clamp(-1.0, 1.0);
            self.tone[i] = t;
            let fc = if t < 0.0 { 20000.0 * (200.0f64 / 20000.0).powf(-t) } else { 20.0 * (2000.0f64 / 20.0).powf(t) };
            self.tg[i] = 1.0 - (-two_pi * fc.min(sr * 0.45) / sr).exp();
            let d = self.pads[i].drive.clamp(0.0, 1.0);
            self.drv[i] = 1.0 + d * 9.0;
            self.drv_n[i] = if d > 0.0 { 1.0 / self.drv[i].tanh() } else { 1.0 };
        }
        let att = self.att_len;
        let chk = self.choke_len;
        let mut pad_sum_l = [0.0f64; PADS];
        let mut pad_sum_r = [0.0f64; PADS];
        for k in 0..l.len().min(r.len()) {
            let mut sum_l = 0.0f64;
            let mut sum_r = 0.0f64;
            for v in 0..MAX_VOICES {
                let vo = &mut self.voices[v];
                if !vo.on {
                    continue;
                }
                if vo.delay > 0 {
                    vo.delay -= 1;
                    continue;
                }
                let Some(buf) = self.samples[vo.slot].as_ref() else {
                    vo.on = false;
                    continue;
                };
                let sl = &buf.l;
                let sr2 = if buf.r.len() == buf.l.len() { &buf.r } else { &buf.l };
                let pos = vo.pos;
                let i0 = pos.floor() as usize;
                if i0 + 1 >= sl.len() {
                    vo.on = false;
                    continue;
                }
                let fr = pos - i0 as f64;
                let (a, b) = (sl[i0] as f64, sl[i0 + 1] as f64);
                let mut xl = a + (b - a) * fr;
                let (a, b) = (sr2[i0] as f64, sr2[i0 + 1] as f64);
                let mut xr = a + (b - a) * fr;
                let pad = vo.pad;
                if self.tone[pad] != 0.0 {
                    vo.lp_l += (xl - vo.lp_l) * self.tg[pad];
                    vo.lp_r += (xr - vo.lp_r) * self.tg[pad];
                    if self.tone[pad] < 0.0 {
                        xl = vo.lp_l;
                        xr = vo.lp_r;
                    } else {
                        xl -= vo.lp_l;
                        xr -= vo.lp_r;
                    }
                }
                if self.drv_n[pad] != 1.0 {
                    xl = (self.drv[pad] * xl).tanh() * self.drv_n[pad];
                    xr = (self.drv[pad] * xr).tanh() * self.drv_n[pad];
                }
                let age = vo.age;
                let mut g = vo.gain * vo.env * if age < att { (age + 1) as f64 / att as f64 } else { 1.0 };
                if vo.choke > 0 {
                    g *= vo.choke as f64 / chk as f64;
                }
                if mask & (1 << pad) != 0 {
                    pad_sum_l[pad] += xl * g * self.gl[pad];
                    pad_sum_r[pad] += xr * g * self.gr[pad];
                } else {
                    sum_l += xl * g * self.gl[pad];
                    sum_r += xr * g * self.gr[pad];
                }
                vo.age = age + 1;
                vo.env *= vo.dk;
                vo.pos = pos + vo.step;
                if vo.choke > 0 {
                    vo.choke -= 1;
                    if vo.choke == 0 {
                        vo.on = false;
                    }
                } else if vo.env < 1e-4 {
                    vo.on = false;
                }
            }
            l[k] += sum_l as f32;
            r[k] += sum_r as f32;
            if mask != 0 {
                for p in 0..PADS {
                    if mask & (1 << p) != 0 {
                        pads_l[p][k] += pad_sum_l[p] as f32;
                        pads_r[p][k] += pad_sum_r[p] as f32;
                        pad_sum_l[p] = 0.0;
                        pad_sum_r[p] = 0.0;
                    }
                }
            }
        }
    }

    fn reset(&mut self) {
        self.voices = [Voice::default(); MAX_VOICES];
        self.stamp = 0.0;
        self.rr = [0; PADS];
        self.rng = SEED;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    impl KitbashInst {
        fn reset_voices_for_test(&mut self) {
            self.voices = [Voice::default(); MAX_VOICES];
        }
    }

    fn buf(n: usize, v: f32) -> Arc<SampleBuf> {
        Arc::new(SampleBuf { sample_rate: SR, l: vec![v; n], r: vec![] })
    }

    fn render(k: &mut KitbashInst, frames: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        for (cl, cr) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
            k.process(cl, cr);
        }
        (l, r)
    }

    #[test]
    fn keys_parse() {
        assert_eq!(parse_key("p3_tone"), Some((3, None, "tone")));
        assert_eq!(parse_key("p15l3_decay"), Some((15, Some(3), "decay")));
        assert_eq!(parse_key("p16_tone"), None);
        assert_eq!(parse_key("p1l4_tune"), None);
        assert_eq!(parse_key("level"), None);
    }

    #[test]
    fn stack_plays_every_layer_and_delay_offsets_it() {
        let mut k = KitbashInst::new();
        k.prepare(SR);
        k.set_sample(0, Some(buf(4800, 0.25)));
        k.set_sample(1, Some(buf(4800, 0.5)));
        k.set_param("p0l1_delay", 0.01); // 480 samples later
        k.trigger(0, 0.1, 1.0);
        let (l, r) = render(&mut k, 2000);
        assert!((l[100] - 0.25).abs() < 1e-6, "{}", l[100]);
        assert!((l[1000] - 0.75).abs() < 1e-6, "{}", l[1000]);
        assert_eq!(l[1000], r[1000]);
    }

    #[test]
    fn velocity_and_cycle_pick_one_layer() {
        let mut k = KitbashInst::new();
        k.prepare(SR);
        for j in 0..3 {
            k.set_sample(j, Some(buf(4800, 0.1 * (j + 1) as f32)));
        }
        k.set_param("p0_mode", 1.0);
        k.trigger(0, 0.1, 0.9); // top third → layer 2
        let (l, _) = render(&mut k, 200);
        assert!((l[150] - 0.3 * 0.9).abs() < 1e-6, "{}", l[150]); // layer 3, scaled by velocity
        let mut k2 = KitbashInst::new();
        k2.prepare(SR);
        for j in 0..3 {
            k2.set_sample(j, Some(buf(4800, 0.1 * (j + 1) as f32)));
        }
        k2.set_param("p0_mode", 2.0);
        let mut got = vec![];
        for _ in 0..4 {
            k2.reset_voices_for_test();
            k2.trigger(0, 0.1, 1.0);
            let (l, _) = render(&mut k2, 200);
            got.push((l[150] * 10.0).round() as i32);
        }
        assert_eq!(got, vec![1, 2, 3, 1]);
    }

    #[test]
    fn choke_group_cuts_the_other_pad() {
        let mut k = KitbashInst::new();
        k.prepare(SR);
        k.set_sample(4 * LAYERS as u32, Some(buf(48_000, 0.5))); // pad 4 (open hat)
        k.set_sample(3 * LAYERS as u32, Some(buf(480, 0.0))); // pad 3 (closed hat, silent)
        k.set_param("p3_choke", 1.0);
        k.set_param("p4_choke", 1.0);
        k.trigger(4, 0.1, 1.0);
        let _ = render(&mut k, 1000);
        k.trigger(3, 0.1, 1.0);
        let (l, _) = render(&mut k, 1000);
        assert!(l[999].abs() < 1e-9, "choked: {}", l[999]);
        assert!(l[10] > 0.4, "fading, not cut: {}", l[10]);
    }

    #[test]
    fn audition_note_plays_one_layer_through_the_pad() {
        let mut k = KitbashInst::new();
        k.prepare(SR);
        k.set_sample(4 * LAYERS as u32, Some(buf(4800, 0.25))); // pad 4, layer 0
        k.set_sample(4 * LAYERS as u32 + 2, Some(buf(4800, 0.5))); // pad 4, layer 2
        k.set_param("p4_pan", -1.0);
        k.trigger((AUDITION_BASE + 4 * LAYERS + 2) as u8, 0.1, 1.0);
        let (l, r) = render(&mut k, 200);
        assert!((l[150] - 0.5).abs() < 1e-6, "only layer 2 sounds: {}", l[150]);
        assert!(r[150].abs() < 1e-9, "through the pad's pan: {}", r[150]);
        // out of range notes are ignored
        k.trigger(200, 0.1, 1.0);
    }

    #[test]
    fn decay_reaches_minus_60_db() {
        let mut k = KitbashInst::new();
        k.prepare(SR);
        k.set_sample(0, Some(buf(96_000, 1.0)));
        k.set_param("p0l0_decay", 0.5);
        k.trigger(0, 0.1, 1.0);
        let (l, _) = render(&mut k, 24_100);
        assert!((l[24_000] - 0.001).abs() < 1e-4, "{}", l[24_000]);
    }
}

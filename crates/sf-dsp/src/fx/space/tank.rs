//! The algorithmic reverb: 16 delay lines in a loop, mixed by an orthogonal
//! matrix so energy is neither made nor lost except by the damping filters.
//! Early reflections and input diffusion sit in front. Room and Hall differ in
//! line lengths, reflection pattern and how softly the sound starts.

use super::damp::Damp;
use super::HB;

const N: usize = 16;
const ROOM_MS: [f32; N] = [11.3, 13.1, 14.9, 16.7, 17.9, 19.3, 21.1, 22.7, 24.1, 25.7, 27.7, 29.3, 31.1, 33.1, 35.3, 37.9];
const HALL_MS: [f32; N] = [31.1, 35.3, 38.9, 42.7, 46.1, 49.3, 53.9, 57.7, 61.3, 65.9, 69.7, 74.3, 79.3, 84.7, 90.1, 96.7];
const AP_MS: [[f32; 4]; 2] = [[4.77, 3.59, 12.73, 9.31], [4.51, 3.83, 12.11, 9.79]];
const ER_MS: [[f32; 10]; 2] = [
    [3.1, 7.9, 11.7, 17.3, 23.9, 29.3, 36.7, 43.1, 52.9, 61.7],
    [4.3, 6.7, 13.1, 19.1, 22.3, 31.7, 35.1, 45.7, 50.3, 64.3],
];
const ER_SIGN: [[f32; 10]; 2] = [
    [1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0],
    [1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0],
];

/// Power-of-two ring with a shared write position.
struct Ring {
    b: Vec<f32>,
    k: usize,
}
impl Ring {
    fn new(n: usize) -> Self {
        let n = n.next_power_of_two();
        Self { b: vec![0.0; n], k: n - 1 }
    }
    /// `d` samples behind `w` (the sample about to be written).
    #[inline]
    fn at(&self, w: usize, d: f32) -> f32 {
        let i = d as usize;
        let a = self.b[w.wrapping_sub(i) & self.k];
        let b = self.b[w.wrapping_sub(i + 1) & self.k];
        a + (b - a) * (d - i as f32)
    }
}

#[derive(Clone, Copy)]
pub struct Set {
    pub hall: bool,
    pub decay: f32,
    pub space: f32,
    pub diff: f32,
    pub sparse: bool,
    pub early: f32,
    pub damp: Damp,
    pub depth: f32,
    pub rate: f32,
    pub freeze: bool,
}

pub struct Tank {
    sr: f32,
    lines: Vec<Ring>,
    ap: [Vec<Ring>; 2],
    er: [Ring; 2],
    w: usize,
    /// current length and per-sample change of each line
    d: [f32; N],
    dd: [f32; N],
    base: [f32; N],
    lo: [f32; N],
    hi: [f32; N],
    /// low / mid / high loop gains
    g: [[f32; 3]; N],
    ph: [f32; N],
    cl: f32,
    ch: f32,
    ap_d: [[f32; 4]; 2],
    ap_g: f32,
    er_d: [[f32; 10]; 2],
    er_g: f32,
    late: f32,
    tap: f32,
    input: f32,
    frozen: f32,
    sparse: bool,
    fresh: bool,
}

impl Tank {
    pub fn new(sr: f32) -> Self {
        let r = |ms: f32| Ring::new((ms * 0.001 * sr) as usize + 4);
        Self {
            sr,
            lines: (0..N).map(|_| r(500.0)).collect(),
            ap: core::array::from_fn(|_| (0..4).map(|_| r(80.0)).collect()),
            er: core::array::from_fn(|_| r(400.0)),
            w: 0,
            d: [100.0; N],
            dd: [0.0; N],
            base: [100.0; N],
            lo: [0.0; N],
            hi: [0.0; N],
            g: [[0.0; 3]; N],
            ph: core::array::from_fn(|i| i as f32 * 0.618_034 % 1.0),
            cl: 0.0,
            ch: 0.0,
            ap_d: [[50.0; 4]; 2],
            ap_g: 0.0,
            er_d: [[10.0; 10]; 2],
            er_g: 0.0,
            late: 0.0,
            tap: 0.0,
            input: 1.0,
            frozen: 0.0,
            sparse: false,
            fresh: true,
        }
    }
    pub fn clear(&mut self) {
        for r in self.lines.iter_mut().chain(self.ap.iter_mut().flatten()).chain(self.er.iter_mut()) {
            r.b.fill(0.0);
        }
        self.lo = [0.0; N];
        self.hi = [0.0; N];
        self.fresh = true;
    }

    /// Per-block settings; `energy` is the wanted energy of the impulse response.
    pub fn block(&mut self, s: &Set, energy: f32) {
        let ease = |fresh: bool, k: f32| if fresh { 1.0 } else { k };
        let e = ease(self.fresh, 0.12);
        let glide = ease(self.fresh, 0.025);
        let sr = self.sr;
        let scale = libm::powf(2.0, (s.space - 0.5) * 3.0);
        let ms = if s.hall { &HALL_MS } else { &ROOM_MS };
        let spread = if s.sparse { 1.75 } else { 1.0 };
        let top = (self.lines[0].b.len() - 64) as f32;
        self.sparse = s.sparse;
        let depth = if s.freeze { 0.0 } else { (s.depth * s.depth * 0.006 * sr).min(top * 0.2) };
        let mut sum = 0.0;
        for i in 0..N {
            let want = (ms[i] * 0.001 * sr * scale * spread).clamp(24.0, top - depth * 2.0);
            // held sound must repeat exactly, so frozen lines settle on whole samples
            let want = if s.freeze { libm::roundf(want) } else { want };
            let step = ((want - self.base[i]) * glide).clamp(-64.0, 64.0);
            self.base[i] = if self.fresh || (want - self.base[i]).abs() < 0.02 { want } else { self.base[i] + step };
            self.ph[i] = (self.ph[i] + s.rate * (0.75 + 0.5 * i as f32 / N as f32) * HB as f32 / sr) % 1.0;
            let to = self.base[i] + depth * (1.0 + libm::sinf(core::f32::consts::TAU * self.ph[i]));
            if self.fresh {
                self.d[i] = to;
            }
            // changes fast enough to bend pitch by more than an octave are slewed
            self.dd[i] = ((to - self.d[i]) / HB as f32).clamp(-0.5, 0.5);
            if (to - self.d[i]).abs() < 0.02 {
                self.d[i] = to;
                self.dd[i] = 0.0;
            }
            sum += self.base[i];
            let db = -6.9078 * self.base[i] / sr / s.decay.max(0.05);
            let gain = |m: f32| libm::expf(db / m.max(0.01));
            let want = if s.freeze { [1.0; 3] } else { [gain(s.damp.lo), gain(s.damp.mid), gain(s.damp.hi)] };
            for (g, w) in self.g[i].iter_mut().zip(want) {
                *g += (w - *g) * e;
                if s.freeze && *g > 0.999 {
                    *g = 1.0;
                }
            }
        }
        let c = |hz: f32| {
            let g = libm::tanf(core::f32::consts::PI * (hz / sr).min(0.45));
            g / (1.0 + g)
        };
        self.cl += (c(s.damp.f_lo) - self.cl) * e;
        self.ch += (c(s.damp.f_hi) - self.ch) * e;
        self.frozen = if s.freeze { 1.0 } else { 0.0 };
        self.input += (1.0 - self.frozen - self.input) * ease(self.fresh, 0.35);
        // diffusion: longer in a hall, so full Diffusion gives a slow swell
        let long = if s.hall { 0.7 + 3.2 * s.diff * s.diff } else { 0.5 + 0.7 * s.diff } * (0.6 + 0.4 * scale);
        for c in 0..2 {
            for (d, m) in self.ap_d[c].iter_mut().zip(AP_MS[c]) {
                let to = (m * long * 0.001 * sr).clamp(2.0, (self.ap[0][0].b.len() - 4) as f32);
                *d += (to - *d) * glide;
            }
            for (d, m) in self.er_d[c].iter_mut().zip(ER_MS[c]) {
                let to = (m * if s.hall { 1.9 } else { 0.62 } * scale * 0.001 * sr).clamp(1.0, (self.er[0].b.len() - 4) as f32);
                *d += (to - *d) * glide;
            }
        }
        let apg = if s.sparse { 0.25 } else { 0.72 } * libm::sqrtf(s.diff);
        self.ap_g += (apg - self.ap_g) * e;
        // level: steady-state energy balance of the loop. Pink noise in at
        // power p leaves the taps at energy * p, whatever the decay time.
        let m = 0.25 * [125.0, 500.0, 2000.0, 8000.0].map(|f| s.damp.at(f)).iter().sum::<f32>();
        let hold = libm::sqrtf(energy * sum * 13.8155 / (16.0 * N as f32 * (s.decay * m).max(0.05) * sr));
        let hold = hold.min(libm::sqrtf(energy));
        if !s.freeze {
            self.tap += (hold - self.tap) * e;
        }
        self.late += ((2.0 - 2.0 * s.early).min(1.0) - self.late) * e;
        let er = (2.0 * s.early).min(1.0) * (1.0 - 0.75 * s.diff) * if s.hall { 0.55 } else { 1.0 };
        self.er_g += (er * libm::sqrtf(energy) * 0.42 - self.er_g) * e;
        self.fresh = false;
    }

    #[inline]
    pub fn sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let w = self.w;
        let mut x = [l * self.input, r * self.input];
        let mut er = [0.0f32; 2];
        for c in 0..2 {
            let ring = &mut self.er[c];
            let k = ring.k;
            ring.b[w & k] = x[c];
            let mut a = 1.0;
            for (d, s) in self.er_d[c].iter().zip(ER_SIGN[c]) {
                er[c] += ring.at(w, *d) * s * a;
                a *= 0.86;
            }
            er[c] *= self.er_g;
            for (ap, d) in self.ap[c].iter_mut().zip(self.ap_d[c]) {
                let z = ap.at(w, d);
                let v = x[c] + z * self.ap_g;
                let k = ap.k;
                ap.b[w & k] = v;
                x[c] = z - v * self.ap_g;
            }
        }
        let mut v = [0.0f32; N];
        for i in 0..N {
            v[i] = self.lines[i].at(w, self.d[i]);
            self.d[i] += self.dd[i];
        }
        let (mut ol, mut or) = (0.0, 0.0);
        for i in 0..N {
            ol += if i & 1 == 0 { v[i] } else { -v[i] };
            or += if i & 2 == 0 { v[i] } else { -v[i] };
        }
        // damping: split at two frequencies, one gain each
        for i in 0..N {
            let p = (v[i] - self.lo[i]) * self.cl;
            let lo = p + self.lo[i];
            self.lo[i] = lo + p;
            let p = (v[i] - self.hi[i]) * self.ch;
            let hl = p + self.hi[i];
            self.hi[i] = hl + p;
            let g = &self.g[i];
            v[i] = lo * g[0] + (hl - lo) * g[1] + (v[i] - hl) * g[2];
        }
        // Hadamard mix. Sparse stops half way: echoes multiply more slowly.
        let mut h = 1;
        let (stop, norm) = if self.sparse { (4, 0.5) } else { (N, 0.25) };
        while h < stop {
            let mut i = 0;
            while i < N {
                for j in i..i + h {
                    let (a, b) = (v[j], v[j + h]);
                    v[j] = a + b;
                    v[j + h] = a - b;
                }
                i += 2 * h;
            }
            h *= 2;
        }
        for i in 0..N {
            let inj = if !self.sparse {
                x[i & 1]
            } else if i & 3 == 0 {
                x[(i >> 2) & 1] * 2.0
            } else {
                0.0
            };
            let ring = &mut self.lines[i];
            let k = ring.k;
            ring.b[w & k] = (v[i] * norm + inj).clamp(-32.0, 32.0);
        }
        self.w = w.wrapping_add(1);
        (ol * self.tap * self.late + er[0], or * self.tap * self.late + er[1])
    }
}

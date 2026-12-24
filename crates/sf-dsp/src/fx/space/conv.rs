//! Stereo partitioned convolution for impulse responses up to MAX_SEC long.
//!
//! One FFT size cannot serve a reverb: small blocks react at once but cost far
//! too much over a 10 s tail, large ones are cheap but late. So the first 4096
//! samples of the impulse use 128-sample partitions, and the rest use
//! 2048-sample ones, whose work is spread over the 16 small blocks before the
//! result is due. Nothing arrives late and no block does much more than another.
//!
//! Two impulse banks exist so a new one can be built in the background and
//! faded in over 2048 samples while the old one still sounds.

pub const HB: usize = 128;
const HP: usize = 32;
const HN: usize = HB * 2;
const HK: usize = HB + 1;
pub const TB: usize = 2048;
const TN: usize = TB * 2;
const TK: usize = TB + 1;
const RATIO: usize = TB / HB;
pub const MAX_SEC: f32 = 10.0;

/// Radix-2 FFT up to 4096 points, twiddles contiguous per stage so the
/// butterflies vectorise.
pub struct Fft {
    wr: Vec<f32>,
    wi: Vec<f32>,
}
impl Fft {
    pub fn new() -> Self {
        let (mut wr, mut wi) = (vec![0.0; TN], vec![0.0; TN]);
        let mut h = 1;
        while h < TN {
            for k in 0..h {
                let a = -core::f64::consts::PI * k as f64 / h as f64;
                wr[h + k] = a.cos() as f32;
                wi[h + k] = a.sin() as f32;
            }
            h *= 2;
        }
        Self { wr, wi }
    }
    /// Forward transform. Swap `re` and `im` for the (unscaled) inverse.
    pub fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = re.len();
        let im = &mut im[..n];
        let bits = n.trailing_zeros();
        for i in 1..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut h = 1;
        while h < n {
            let (wr, wi) = (&self.wr[h..2 * h], &self.wi[h..2 * h]);
            for (br, bi) in re.chunks_exact_mut(2 * h).zip(im.chunks_exact_mut(2 * h)) {
                let (ar, cr) = br.split_at_mut(h);
                let (ai, ci) = bi.split_at_mut(h);
                for ((((ar, cr), ai), ci), (wr, wi)) in ar.iter_mut().zip(cr).zip(ai).zip(ci).zip(wr.iter().zip(wi)) {
                    let x = *cr * wr - *ci * wi;
                    let y = *cr * wi + *ci * wr;
                    *cr = *ar - x;
                    *ci = *ai - y;
                    *ar += x;
                    *ai += y;
                }
            }
            h *= 2;
        }
    }
}
impl Default for Fft {
    fn default() -> Self {
        Self::new()
    }
}

/// Split the transform of `left + j*right` into the two half spectra,
/// `out` = [Lre, Lim, Rre, Rim], each n/2+1 long.
fn unpack(re: &[f32], im: &[f32], out: &mut [f32]) {
    let n = re.len();
    let k = n / 2 + 1;
    let (l, r) = out.split_at_mut(2 * k);
    let (lr, li) = l.split_at_mut(k);
    let (rr, ri) = r.split_at_mut(k);
    for i in 0..k {
        let j = (n - i) & (n - 1);
        lr[i] = 0.5 * (re[i] + re[j]);
        li[i] = 0.5 * (im[i] - im[j]);
        rr[i] = 0.5 * (im[i] + im[j]);
        ri[i] = 0.5 * (re[j] - re[i]);
    }
}
fn pack(a: &[f32], re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let k = n / 2 + 1;
    for i in 0..k {
        let (lr, li, rr, ri) = (a[i], a[k + i], a[2 * k + i], a[3 * k + i]);
        re[i] = lr - ri;
        im[i] = li + rr;
        if i > 0 && i < n / 2 {
            re[n - i] = lr + ri;
            im[n - i] = rr - li;
        }
    }
}
/// acc += x * h for both channels ([Lre, Lim, Rre, Rim] layout).
fn mac(acc: &mut [f32], x: &[f32], h: &[f32], k: usize) {
    for c in 0..2 {
        let o = c * 2 * k;
        let (or, oi) = acc[o..o + 2 * k].split_at_mut(k);
        let (xr, xi) = x[o..o + 2 * k].split_at(k);
        let (hr, hi) = h[o..o + 2 * k].split_at(k);
        for i in 0..k {
            or[i] += xr[i] * hr[i] - xi[i] * hi[i];
            oi[i] += xr[i] * hi[i] + xi[i] * hr[i];
        }
    }
}

struct Bank {
    head: Vec<f32>,
    tail: Vec<f32>,
    /// partitions in use
    hp: usize,
    tp: usize,
    len: usize,
    gain: f32,
    acc: Vec<f32>,
    /// tail output being played / being computed, left then right
    play: Vec<f32>,
    next: Vec<f32>,
}
impl Bank {
    fn new(cap: usize) -> Self {
        Self {
            head: vec![0.0; HP * 4 * HK],
            tail: vec![0.0; cap * 4 * TK],
            hp: 0,
            tp: 0,
            len: 0,
            gain: 0.0,
            acc: vec![0.0; 4 * TK],
            play: vec![0.0; 2 * TB],
            next: vec![0.0; 2 * TB],
        }
    }
    fn quiet(&mut self) {
        self.acc.fill(0.0);
        self.play.fill(0.0);
        self.next.fill(0.0);
    }
}

pub struct Conv {
    fft: Fft,
    cap: usize,
    cur: Bank,
    new: Bank,
    /// 0 steady, 1 the new bank's tail is being computed, 2 fading over
    fade: u8,
    ready: bool,
    hx: Vec<f32>,
    hpos: usize,
    prev: [[f32; HB]; 2],
    tx: Vec<f32>,
    tpos: usize,
    /// slots of `tx` written since the last silence
    valid: usize,
    win: Vec<f32>,
    sub: usize,
    hacc: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// samples of silence at the input
    idle: usize,
}

impl Conv {
    pub fn new(sr: f32) -> Self {
        let cap = (MAX_SEC * sr) as usize / TB + 1;
        Self {
            fft: Fft::new(),
            cap,
            cur: Bank::new(cap),
            new: Bank::new(cap),
            fade: 0,
            ready: false,
            hx: vec![0.0; HP * 4 * HK],
            hpos: 0,
            prev: [[0.0; HB]; 2],
            tx: vec![0.0; cap * 4 * TK],
            tpos: 0,
            valid: 0,
            win: vec![0.0; 2 * TN],
            sub: 0,
            hacc: vec![0.0; 4 * HK],
            re: vec![0.0; TN],
            im: vec![0.0; TN],
            idle: usize::MAX / 2,
        }
    }
    /// Longest impulse in samples.
    pub fn capacity(&self) -> usize {
        self.cap * TB
    }
    pub fn empty(&self) -> bool {
        self.cur.len == 0
    }
    /// Silence the tail, keep the impulse.
    pub fn clear(&mut self) {
        self.hx.fill(0.0);
        self.valid = 0;
        self.prev = [[0.0; HB]; 2];
        self.win.fill(0.0);
        self.cur.quiet();
        self.new.quiet();
        self.idle = usize::MAX / 2;
    }
    /// Forget the impulse too.
    pub fn drop_ir(&mut self) {
        self.cur.len = 0;
        self.cur.hp = 0;
        self.cur.tp = 0;
        self.fade = 0;
        self.ready = false;
    }
    /// May a new impulse be written now?
    pub fn free(&self) -> bool {
        self.fade == 0 && !self.ready
    }
    /// Store 2048 impulse samples as chunk `c` (0-based) of the new bank.
    pub fn put(&mut self, c: usize, l: &[f32], r: &[f32]) {
        if c < 2 {
            for p in 0..RATIO {
                let (re, im) = (&mut self.re[..HN], &mut self.im[..HN]);
                re[..HB].copy_from_slice(&l[p * HB..(p + 1) * HB]);
                im[..HB].copy_from_slice(&r[p * HB..(p + 1) * HB]);
                re[HB..].fill(0.0);
                im[HB..].fill(0.0);
                self.fft.run(re, im);
                let o = (c * RATIO + p) * 4 * HK;
                unpack(re, im, &mut self.new.head[o..o + 4 * HK]);
            }
        } else if c - 2 < self.cap {
            self.re[..TB].copy_from_slice(l);
            self.im[..TB].copy_from_slice(r);
            self.re[TB..].fill(0.0);
            self.im[TB..].fill(0.0);
            self.fft.run(&mut self.re, &mut self.im);
            let o = (c - 2) * 4 * TK;
            unpack(&self.re, &self.im, &mut self.new.tail[o..o + 4 * TK]);
        }
    }
    /// The new bank holds `len` samples (whole chunks were `put`): use it.
    pub fn finish(&mut self, len: usize, gain: f32) {
        self.new.len = len;
        self.new.hp = len.div_ceil(HB).min(HP);
        self.new.tp = len.div_ceil(TB).saturating_sub(2).min(self.cap);
        self.new.gain = gain;
        if self.cur.len == 0 {
            // nothing sounding: no fade needed
            core::mem::swap(&mut self.cur, &mut self.new);
            self.cur.quiet();
        } else {
            self.ready = true;
        }
    }

    /// Skip the fade to a finished impulse (nothing is playing yet).
    pub fn adopt(&mut self) {
        if self.ready || self.fade != 0 {
            core::mem::swap(&mut self.cur, &mut self.new);
            self.ready = false;
            self.fade = 0;
            self.clear();
        }
    }

    fn head(&mut self, which: bool, out: &mut [[f32; HB]; 2]) {
        let b = if which { &self.new } else { &self.cur };
        self.hacc.fill(0.0);
        for p in 0..b.hp {
            let x = ((self.hpos + HP - p) % HP) * 4 * HK;
            let h = p * 4 * HK;
            mac(&mut self.hacc, &self.hx[x..x + 4 * HK], &b.head[h..h + 4 * HK], HK);
        }
        let (re, im) = (&mut self.re[..HN], &mut self.im[..HN]);
        pack(&self.hacc, re, im);
        self.fft.run(im, re);
        let g = b.gain / HN as f32;
        let t = self.sub * HB;
        for i in 0..HB {
            out[0][i] = re[HB + i] * g + b.play[t + i];
            out[1][i] = im[HB + i] * g + b.play[TB + t + i];
        }
    }

    /// One block of HB samples, `x` in, `out` replaced.
    pub fn block(&mut self, x: &[[f32; HB]; 2], out: &mut [[f32; HB]; 2]) {
        let silent = x[0].iter().chain(x[1].iter()).all(|v| v.abs() < 1e-9);
        self.idle = if silent { self.idle.saturating_add(HB) } else { 0 };
        let busy = self.idle < self.cur.len.max(self.new.len) + 4 * TB;
        if self.cur.len == 0 {
            *out = [[0.0; HB]; 2];
            return;
        }
        if self.sub == 0 {
            match self.fade {
                2 => {
                    core::mem::swap(&mut self.cur, &mut self.new);
                    self.fade = 0;
                }
                1 => self.fade = 2,
                _ if self.ready => {
                    self.ready = false;
                    self.fade = 1;
                    self.new.quiet();
                }
                _ => {}
            }
            core::mem::swap(&mut self.cur.play, &mut self.cur.next);
            if self.fade == 2 {
                core::mem::swap(&mut self.new.play, &mut self.new.next);
            }
            if busy {
                self.re.copy_from_slice(&self.win[..TN]);
                self.im.copy_from_slice(&self.win[TN..]);
                self.fft.run(&mut self.re, &mut self.im);
                self.tpos = (self.tpos + 1) % self.cap;
                self.valid = (self.valid + 1).min(self.cap);
                let o = self.tpos * 4 * TK;
                unpack(&self.re, &self.im, &mut self.tx[o..o + 4 * TK]);
                self.win.copy_within(TB..TN, 0);
                self.win.copy_within(TN + TB.., TN);
            }
            self.cur.acc.fill(0.0);
            self.new.acc.fill(0.0);
        }
        if !busy {
            // long silent: the tail has fully decayed. Keep the schedule only.
            self.valid = 0;
            self.cur.next.fill(0.0);
            self.new.next.fill(0.0);
            self.sub = (self.sub + 1) % RATIO;
            *out = [[0.0; HB]; 2];
            return;
        }
        // head
        let (re, im) = (&mut self.re[..HN], &mut self.im[..HN]);
        re[..HB].copy_from_slice(&self.prev[0]);
        re[HB..].copy_from_slice(&x[0]);
        im[..HB].copy_from_slice(&self.prev[1]);
        im[HB..].copy_from_slice(&x[1]);
        self.prev = *x;
        self.fft.run(re, im);
        self.hpos = (self.hpos + 1) % HP;
        let o = self.hpos * 4 * HK;
        unpack(re, im, &mut self.hx[o..o + 4 * HK]);
        self.head(false, out);
        if self.fade == 2 {
            let mut b = [[0.0; HB]; 2];
            self.head(true, &mut b);
            for i in 0..HB {
                let g = (self.sub * HB + i) as f32 / TB as f32;
                out[0][i] += (b[0][i] - out[0][i]) * g;
                out[1][i] += (b[1][i] - out[1][i]) * g;
            }
        }
        // tail
        let w = TB + self.sub * HB;
        self.win[w..w + HB].copy_from_slice(&x[0]);
        self.win[TN + w..TN + w + HB].copy_from_slice(&x[1]);
        let (s, tx, tpos, cap, valid) = (self.sub, &self.tx, self.tpos, self.cap, self.valid);
        let share = |b: &mut Bank, re: &mut [f32], im: &mut [f32], fft: &Fft| {
            for p in b.tp * s / RATIO..b.tp * (s + 1) / RATIO {
                if p >= valid {
                    break;
                }
                let x = ((tpos + cap - p) % cap) * 4 * TK;
                let h = p * 4 * TK;
                mac(&mut b.acc, &tx[x..x + 4 * TK], &b.tail[h..h + 4 * TK], TK);
            }
            if s == RATIO - 1 {
                if b.tp == 0 {
                    b.next.fill(0.0);
                    return;
                }
                pack(&b.acc, re, im);
                fft.run(im, re);
                let g = b.gain / TN as f32;
                for i in 0..TB {
                    b.next[i] = re[TB + i] * g;
                    b.next[TB + i] = im[TB + i] * g;
                }
            }
        };
        if self.fade != 2 {
            share(&mut self.cur, &mut self.re, &mut self.im, &self.fft);
        }
        if self.fade != 0 {
            share(&mut self.new, &mut self.re, &mut self.im, &self.fft);
        }
        self.sub = (self.sub + 1) % RATIO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against direct convolution, over head and tail partitions.
    #[test]
    fn matches_direct_convolution() {
        let len = 9000usize;
        let mut s = 7u32;
        let mut rnd = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as f32 / 8_388_608.0 - 1.0
        };
        let ir: [Vec<f32>; 2] = core::array::from_fn(|_| (0..len).map(|_| rnd()).collect());
        let mut cv = Conv::new(8000.0);
        for c in 0..len.div_ceil(TB) {
            let part = |v: &Vec<f32>| (0..TB).map(|i| v.get(c * TB + i).copied().unwrap_or(0.0)).collect::<Vec<_>>();
            cv.put(c, &part(&ir[0]), &part(&ir[1]));
        }
        cv.finish(len, 1.0);
        let hits = [(0usize, 1.0f32, 0.5f32), (777, -0.5, 1.0), (5000, 0.25, 0.25)];
        let n = HB * 160;
        let mut got = [vec![0.0; n], vec![0.0; n]];
        for b in 0..n / HB {
            let mut x = [[0.0; HB]; 2];
            for &(t, l, r) in &hits {
                if t / HB == b {
                    x[0][t % HB] = l;
                    x[1][t % HB] = r;
                }
            }
            let mut y = [[0.0; HB]; 2];
            cv.block(&x, &mut y);
            for c in 0..2 {
                got[c][b * HB..(b + 1) * HB].copy_from_slice(&y[c]);
            }
        }
        for i in 0..n {
            for c in 0..2 {
                let want: f32 = hits.iter().filter(|h| i >= h.0 && i - h.0 < len).map(|h| ir[c][i - h.0] * if c == 0 { h.1 } else { h.2 }).sum();
                assert!((got[c][i] - want).abs() < 1e-3, "ch {c} at {i}: {} vs {want}", got[c][i]);
            }
        }
    }
}

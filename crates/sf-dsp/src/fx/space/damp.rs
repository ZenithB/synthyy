//! Damping types. Each one says how much of the Decay time the lows, mids and
//! highs keep, and where the borders are. The algorithmic tank turns that into
//! filters inside its loop; the impulse builder into a decay time per band. So
//! a type behaves the same way in every mode.

pub const TYPES: usize = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Damp {
    pub lo: f32,
    pub mid: f32,
    pub hi: f32,
    pub f_lo: f32,
    pub f_hi: f32,
}
impl Default for Damp {
    fn default() -> Self {
        Self { lo: 1.0, mid: 1.0, hi: 1.0, f_lo: 250.0, f_hi: 5000.0 }
    }
}

/// `a` amount 0..1, `hz` the damping frequency, `bass` the low decay multiplier.
pub fn damp(ty: usize, a: f32, hz: f32, bass: f32) -> Damp {
    // k = share of the decay time left at full amount
    let k = |left: f32| libm::powf(left, a);
    let below = (hz * 0.25).min(250.0);
    let (lo, mid, hi, f_lo, f_hi) = match ty {
        // Air: only the top fades, gently
        0 => (1.0, 1.0, k(0.22), 250.0, hz),
        // Curtains: highs go fast, mids a little
        1 => (1.0, k(0.65), k(0.07), 250.0, hz),
        // Carpet and foam: mids and highs both
        2 => (1.0, k(0.3), k(0.05), below, hz),
        // Plate damper: felt against the steel, everything shortens, lows most
        3 => (k(0.12), k(0.25), k(0.35), 250.0, hz),
        // Bass trap: lows go below the frequency
        4 => (k(0.08), 1.0, 1.0, hz, (hz * 4.0).max(5000.0)),
        // Both ends: a mid-range tail
        5 => (k(0.12), 1.0, k(0.08), (hz * 0.08).max(120.0), hz),
        // Hollow: mids go, lows and air stay
        6 => (1.0, k(0.12), 1.0, (hz * 0.12).max(120.0), hz),
        // Hard walls: lows and mids go, the top rings
        _ => (k(0.15), k(0.4), 1.0, (hz * 0.12).max(120.0), hz),
    };
    Damp { lo: lo * bass, mid, hi, f_lo, f_hi: f_hi.max(f_lo * 1.5) }
}

impl Damp {
    /// Share of the decay time left at `f` Hz.
    pub fn at(&self, f: f32) -> f32 {
        let w = |fc: f32| {
            let r = f / fc;
            r * r / (1.0 + r * r)
        };
        let (a, b) = (w(self.f_lo), w(self.f_hi));
        self.lo * (1.0 - a) + self.mid * (a - b).max(0.0) + self.hi * b
    }
}

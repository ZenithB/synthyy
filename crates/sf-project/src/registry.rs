//! Param registry mirroring the FROZEN device schema (`src/audio/schema.ts`):
//! key/label/min/max/def plus the `exp` (log curve), `int`, `steps` and
//! `rateSwitch` flags. Tables transcribed from `fixtures/schema-dump.json`
//! (regenerate with `node scripts/dump-schema.mjs`); the `schema_dump` test
//! validates every entry 1:1 against that dump. Display-only `fmt` closures
//! are intentionally not mirrored.

/// Knob/automation response curve. `Exp` mirrors schema.ts `exp: true`; like
/// `isLogSpec` there, the log mapping only applies when `min > 0 && max > 0`
/// (see [`ParamSpec::is_log`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Linear,
    Exp,
}

/// One parameter spec (schema.ts `ParamSpec`, minus `fmt`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub curve: Curve,
    /// Integer steps (`int: true`).
    pub int: bool,
    /// Enum knob: value is an index into these labels (`steps`).
    pub steps: Option<&'static [&'static str]>,
    /// Rate knob with Sync / Low / High modes (`rateSwitch: true`).
    pub rate_switch: bool,
}

impl ParamSpec {
    /// schema.ts `isLogSpec`: true when the spec maps on a log curve.
    pub fn is_log(&self) -> bool {
        self.curve == Curve::Exp && self.min > 0.0 && self.max > 0.0
    }

    /// schema.ts `normFromSpec`: raw value → normalized [0,1] along the curve.
    pub fn norm(&self, v: f32) -> f32 {
        if self.max == self.min {
            return 0.0;
        }
        if self.is_log() {
            ((v.ln() - self.min.ln()) / (self.max.ln() - self.min.ln())).clamp(0.0, 1.0)
        } else {
            ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        }
    }

    /// schema.ts `valueFromSpec`: normalized [0,1] → raw value along the curve.
    pub fn value(&self, n: f32) -> f32 {
        let c = n.clamp(0.0, 1.0);
        if self.is_log() {
            (self.min.ln() + c * (self.max.ln() - self.min.ln())).exp()
        } else {
            self.min + c * (self.max - self.min)
        }
    }
}

static INST_POLY: [ParamSpec; 12] = [
    ParamSpec { key: "wave", label: "Wave", min: 0.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Saw", "Sqr", "Tri", "Sin", "FatSaw", "FatSqr", "FatTri"]), rate_switch: false },
    ParamSpec { key: "spread", label: "Spread", min: 0.0, max: 60.0, def: 18.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "cutoff", label: "Cutoff", min: 80.0, max: 14000.0, def: 7000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "res", label: "Res", min: 0.0, max: 10.0, def: 0.7, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "slope", label: "Slope", min: 0.0, max: 2.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["12dB", "24dB", "48dB"]), rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.01, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "decay", label: "Decay", min: 0.01, max: 2.0, def: 0.15, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "sustain", label: "Sustain", min: 0.0, max: 1.0, def: 0.6, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.4, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "lfoShape", label: "LFO", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Sin", "Tri", "Saw", "Sqr"]), rate_switch: false },
    ParamSpec { key: "lfoRate", label: "LFO Rate", min: 0.05, max: 16.0, def: 2.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "lfoAmt", label: "LFO Amt", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static INST_DUO: [ParamSpec; 7] = [
    ParamSpec { key: "harm", label: "Interval", min: 0.5, max: 3.0, def: 1.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "vibAmt", label: "Vibrato", min: 0.0, max: 0.6, def: 0.12, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "vibRate", label: "Vib Rate", min: 0.5, max: 10.0, def: 4.5, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.02, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "decay", label: "Decay", min: 0.01, max: 2.0, def: 0.3, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "sustain", label: "Sustain", min: 0.0, max: 1.0, def: 0.6, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.6, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static INST_FM: [ParamSpec; 6] = [
    ParamSpec { key: "harm", label: "Ratio", min: 0.25, max: 8.0, def: 3.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "modIdx", label: "FM Amt", min: 0.5, max: 40.0, def: 10.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.005, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "decay", label: "Decay", min: 0.01, max: 2.0, def: 0.3, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "sustain", label: "Sustain", min: 0.0, max: 1.0, def: 0.4, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.6, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static INST_MONO: [ParamSpec; 13] = [
    ParamSpec { key: "wave", label: "Wave", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Saw", "Sqr", "Tri", "Sin", "FatSaw", "FatSqr", "FatTri"]), rate_switch: false },
    ParamSpec { key: "cutoff", label: "Cutoff", min: 40.0, max: 8000.0, def: 900.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "res", label: "Res", min: 0.0, max: 10.0, def: 2.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "slope", label: "Slope", min: 0.0, max: 2.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["12dB", "24dB", "48dB"]), rate_switch: false },
    ParamSpec { key: "envAmt", label: "Env Amt", min: 0.0, max: 6.0, def: 2.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "glide", label: "Glide", min: 0.0, max: 0.3, def: 0.02, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.003, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "decay", label: "Decay", min: 0.01, max: 2.0, def: 0.2, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "sustain", label: "Sustain", min: 0.0, max: 1.0, def: 0.45, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.25, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "lfoShape", label: "LFO", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Sin", "Tri", "Saw", "Sqr"]), rate_switch: false },
    ParamSpec { key: "lfoRate", label: "LFO Rate", min: 0.05, max: 16.0, def: 2.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "lfoAmt", label: "LFO Amt", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static INST_PLUCK: [ParamSpec; 2] = [
    ParamSpec { key: "dampen", label: "Tone", min: 500.0, max: 12000.0, def: 4000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "res", label: "Sustain", min: 0.3, max: 0.98, def: 0.93, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static INST_KEYS: [ParamSpec; 5] = [
    ParamSpec { key: "harm", label: "Color", min: 0.5, max: 4.0, def: 2.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.01, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "decay", label: "Decay", min: 0.01, max: 2.0, def: 0.4, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "sustain", label: "Sustain", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.8, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static INST_SAMPLER: [ParamSpec; 3] = [
    ParamSpec { key: "tune", label: "Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 1.0, def: 0.005, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 3.0, def: 0.4, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static INST_KSAMPLER: [ParamSpec; 4] = [
    ParamSpec { key: "root", label: "Root", min: 0.0, max: 11.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]), rate_switch: false },
    ParamSpec { key: "tune", label: "Fine", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.004, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.4, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static INST_GRANULAR: [ParamSpec; 11] = [
    ParamSpec { key: "size", label: "Grain", min: 0.02, max: 0.5, def: 0.12, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "dens", label: "Density", min: 2.0, max: 80.0, def: 18.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "pos", label: "Position", min: 0.0, max: 1.0, def: 0.15, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "spray", label: "Spray", min: 0.0, max: 1.0, def: 0.05, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "pitch", label: "Pitch", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "pjit", label: "P.Jitter", min: 0.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "rev", label: "Reverse", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "shape", label: "Shape", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "spread", label: "Spread", min: 0.0, max: 1.0, def: 0.6, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 2.0, def: 0.05, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.01, max: 4.0, def: 0.4, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static INST_DRUM: [ParamSpec; 24] = [
    ParamSpec { key: "p0_tune", label: "Kick Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_decay", label: "Kick Decay", min: 0.03, max: 2.0, def: 0.42, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_level", label: "Kick Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_tune", label: "Snare Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_decay", label: "Snare Decay", min: 0.03, max: 2.0, def: 0.18, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_level", label: "Snare Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_tune", label: "Clap Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_decay", label: "Clap Decay", min: 0.03, max: 2.0, def: 0.28, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_level", label: "Clap Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_tune", label: "Cl Hat Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_decay", label: "Cl Hat Decay", min: 0.03, max: 2.0, def: 0.06, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_level", label: "Cl Hat Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_tune", label: "Op Hat Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_decay", label: "Op Hat Decay", min: 0.03, max: 2.0, def: 0.4, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_level", label: "Op Hat Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_tune", label: "Lo Tom Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_decay", label: "Lo Tom Decay", min: 0.03, max: 2.0, def: 0.32, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_level", label: "Lo Tom Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_tune", label: "Perc Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_decay", label: "Perc Decay", min: 0.03, max: 2.0, def: 0.12, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_level", label: "Perc Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_tune", label: "Crash Tune", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_decay", label: "Crash Decay", min: 0.03, max: 2.0, def: 1.3, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_level", label: "Crash Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static INST_AUDIOBUS: [ParamSpec; 0] = [
];

/// Every instrument type, in schema.ts order.
/// Kitbash: 16 pads × 4 layers (generated from fixtures/schema-dump.json).
static INST_KITBASH: [ParamSpec; 432] = [
    ParamSpec { key: "p0_level", label: "Pad 1 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_pan", label: "Pad 1 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_tune", label: "Pad 1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_tone", label: "Pad 1 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_drive", label: "Pad 1 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0_choke", label: "Pad 1 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p0_mode", label: "Pad 1 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p0l0_level", label: "Pad 1 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l0_tune", label: "Pad 1 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l0_start", label: "Pad 1 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l0_delay", label: "Pad 1 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l0_decay", label: "Pad 1 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l1_level", label: "Pad 1 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l1_tune", label: "Pad 1 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l1_start", label: "Pad 1 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l1_delay", label: "Pad 1 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l1_decay", label: "Pad 1 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l2_level", label: "Pad 1 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l2_tune", label: "Pad 1 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l2_start", label: "Pad 1 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l2_delay", label: "Pad 1 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l2_decay", label: "Pad 1 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l3_level", label: "Pad 1 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l3_tune", label: "Pad 1 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l3_start", label: "Pad 1 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l3_delay", label: "Pad 1 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p0l3_decay", label: "Pad 1 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_level", label: "Pad 2 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_pan", label: "Pad 2 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_tune", label: "Pad 2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_tone", label: "Pad 2 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_drive", label: "Pad 2 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1_choke", label: "Pad 2 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p1_mode", label: "Pad 2 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p1l0_level", label: "Pad 2 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l0_tune", label: "Pad 2 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l0_start", label: "Pad 2 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l0_delay", label: "Pad 2 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l0_decay", label: "Pad 2 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l1_level", label: "Pad 2 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l1_tune", label: "Pad 2 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l1_start", label: "Pad 2 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l1_delay", label: "Pad 2 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l1_decay", label: "Pad 2 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l2_level", label: "Pad 2 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l2_tune", label: "Pad 2 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l2_start", label: "Pad 2 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l2_delay", label: "Pad 2 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l2_decay", label: "Pad 2 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l3_level", label: "Pad 2 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l3_tune", label: "Pad 2 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l3_start", label: "Pad 2 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l3_delay", label: "Pad 2 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p1l3_decay", label: "Pad 2 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_level", label: "Pad 3 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_pan", label: "Pad 3 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_tune", label: "Pad 3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_tone", label: "Pad 3 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_drive", label: "Pad 3 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2_choke", label: "Pad 3 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p2_mode", label: "Pad 3 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p2l0_level", label: "Pad 3 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l0_tune", label: "Pad 3 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l0_start", label: "Pad 3 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l0_delay", label: "Pad 3 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l0_decay", label: "Pad 3 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l1_level", label: "Pad 3 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l1_tune", label: "Pad 3 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l1_start", label: "Pad 3 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l1_delay", label: "Pad 3 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l1_decay", label: "Pad 3 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l2_level", label: "Pad 3 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l2_tune", label: "Pad 3 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l2_start", label: "Pad 3 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l2_delay", label: "Pad 3 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l2_decay", label: "Pad 3 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l3_level", label: "Pad 3 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l3_tune", label: "Pad 3 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l3_start", label: "Pad 3 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l3_delay", label: "Pad 3 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p2l3_decay", label: "Pad 3 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_level", label: "Pad 4 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_pan", label: "Pad 4 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_tune", label: "Pad 4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_tone", label: "Pad 4 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_drive", label: "Pad 4 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3_choke", label: "Pad 4 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p3_mode", label: "Pad 4 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p3l0_level", label: "Pad 4 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l0_tune", label: "Pad 4 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l0_start", label: "Pad 4 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l0_delay", label: "Pad 4 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l0_decay", label: "Pad 4 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l1_level", label: "Pad 4 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l1_tune", label: "Pad 4 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l1_start", label: "Pad 4 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l1_delay", label: "Pad 4 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l1_decay", label: "Pad 4 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l2_level", label: "Pad 4 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l2_tune", label: "Pad 4 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l2_start", label: "Pad 4 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l2_delay", label: "Pad 4 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l2_decay", label: "Pad 4 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l3_level", label: "Pad 4 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l3_tune", label: "Pad 4 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l3_start", label: "Pad 4 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l3_delay", label: "Pad 4 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p3l3_decay", label: "Pad 4 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_level", label: "Pad 5 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_pan", label: "Pad 5 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_tune", label: "Pad 5 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_tone", label: "Pad 5 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_drive", label: "Pad 5 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4_choke", label: "Pad 5 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p4_mode", label: "Pad 5 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p4l0_level", label: "Pad 5 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l0_tune", label: "Pad 5 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l0_start", label: "Pad 5 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l0_delay", label: "Pad 5 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l0_decay", label: "Pad 5 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l1_level", label: "Pad 5 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l1_tune", label: "Pad 5 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l1_start", label: "Pad 5 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l1_delay", label: "Pad 5 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l1_decay", label: "Pad 5 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l2_level", label: "Pad 5 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l2_tune", label: "Pad 5 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l2_start", label: "Pad 5 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l2_delay", label: "Pad 5 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l2_decay", label: "Pad 5 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l3_level", label: "Pad 5 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l3_tune", label: "Pad 5 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l3_start", label: "Pad 5 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l3_delay", label: "Pad 5 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p4l3_decay", label: "Pad 5 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_level", label: "Pad 6 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_pan", label: "Pad 6 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_tune", label: "Pad 6 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_tone", label: "Pad 6 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_drive", label: "Pad 6 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5_choke", label: "Pad 6 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p5_mode", label: "Pad 6 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p5l0_level", label: "Pad 6 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l0_tune", label: "Pad 6 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l0_start", label: "Pad 6 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l0_delay", label: "Pad 6 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l0_decay", label: "Pad 6 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l1_level", label: "Pad 6 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l1_tune", label: "Pad 6 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l1_start", label: "Pad 6 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l1_delay", label: "Pad 6 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l1_decay", label: "Pad 6 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l2_level", label: "Pad 6 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l2_tune", label: "Pad 6 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l2_start", label: "Pad 6 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l2_delay", label: "Pad 6 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l2_decay", label: "Pad 6 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l3_level", label: "Pad 6 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l3_tune", label: "Pad 6 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l3_start", label: "Pad 6 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l3_delay", label: "Pad 6 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p5l3_decay", label: "Pad 6 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_level", label: "Pad 7 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_pan", label: "Pad 7 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_tune", label: "Pad 7 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_tone", label: "Pad 7 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_drive", label: "Pad 7 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6_choke", label: "Pad 7 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p6_mode", label: "Pad 7 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p6l0_level", label: "Pad 7 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l0_tune", label: "Pad 7 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l0_start", label: "Pad 7 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l0_delay", label: "Pad 7 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l0_decay", label: "Pad 7 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l1_level", label: "Pad 7 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l1_tune", label: "Pad 7 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l1_start", label: "Pad 7 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l1_delay", label: "Pad 7 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l1_decay", label: "Pad 7 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l2_level", label: "Pad 7 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l2_tune", label: "Pad 7 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l2_start", label: "Pad 7 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l2_delay", label: "Pad 7 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l2_decay", label: "Pad 7 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l3_level", label: "Pad 7 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l3_tune", label: "Pad 7 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l3_start", label: "Pad 7 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l3_delay", label: "Pad 7 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p6l3_decay", label: "Pad 7 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_level", label: "Pad 8 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_pan", label: "Pad 8 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_tune", label: "Pad 8 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_tone", label: "Pad 8 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_drive", label: "Pad 8 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7_choke", label: "Pad 8 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p7_mode", label: "Pad 8 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p7l0_level", label: "Pad 8 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l0_tune", label: "Pad 8 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l0_start", label: "Pad 8 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l0_delay", label: "Pad 8 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l0_decay", label: "Pad 8 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l1_level", label: "Pad 8 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l1_tune", label: "Pad 8 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l1_start", label: "Pad 8 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l1_delay", label: "Pad 8 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l1_decay", label: "Pad 8 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l2_level", label: "Pad 8 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l2_tune", label: "Pad 8 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l2_start", label: "Pad 8 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l2_delay", label: "Pad 8 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l2_decay", label: "Pad 8 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l3_level", label: "Pad 8 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l3_tune", label: "Pad 8 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l3_start", label: "Pad 8 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l3_delay", label: "Pad 8 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p7l3_decay", label: "Pad 8 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8_level", label: "Pad 9 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8_pan", label: "Pad 9 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8_tune", label: "Pad 9 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8_tone", label: "Pad 9 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8_drive", label: "Pad 9 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8_choke", label: "Pad 9 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p8_mode", label: "Pad 9 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p8l0_level", label: "Pad 9 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l0_tune", label: "Pad 9 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l0_start", label: "Pad 9 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l0_delay", label: "Pad 9 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l0_decay", label: "Pad 9 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l1_level", label: "Pad 9 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l1_tune", label: "Pad 9 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l1_start", label: "Pad 9 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l1_delay", label: "Pad 9 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l1_decay", label: "Pad 9 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l2_level", label: "Pad 9 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l2_tune", label: "Pad 9 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l2_start", label: "Pad 9 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l2_delay", label: "Pad 9 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l2_decay", label: "Pad 9 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l3_level", label: "Pad 9 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l3_tune", label: "Pad 9 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l3_start", label: "Pad 9 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l3_delay", label: "Pad 9 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p8l3_decay", label: "Pad 9 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9_level", label: "Pad 10 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9_pan", label: "Pad 10 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9_tune", label: "Pad 10 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9_tone", label: "Pad 10 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9_drive", label: "Pad 10 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9_choke", label: "Pad 10 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p9_mode", label: "Pad 10 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p9l0_level", label: "Pad 10 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l0_tune", label: "Pad 10 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l0_start", label: "Pad 10 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l0_delay", label: "Pad 10 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l0_decay", label: "Pad 10 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l1_level", label: "Pad 10 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l1_tune", label: "Pad 10 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l1_start", label: "Pad 10 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l1_delay", label: "Pad 10 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l1_decay", label: "Pad 10 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l2_level", label: "Pad 10 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l2_tune", label: "Pad 10 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l2_start", label: "Pad 10 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l2_delay", label: "Pad 10 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l2_decay", label: "Pad 10 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l3_level", label: "Pad 10 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l3_tune", label: "Pad 10 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l3_start", label: "Pad 10 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l3_delay", label: "Pad 10 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p9l3_decay", label: "Pad 10 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10_level", label: "Pad 11 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10_pan", label: "Pad 11 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10_tune", label: "Pad 11 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10_tone", label: "Pad 11 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10_drive", label: "Pad 11 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10_choke", label: "Pad 11 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p10_mode", label: "Pad 11 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p10l0_level", label: "Pad 11 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l0_tune", label: "Pad 11 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l0_start", label: "Pad 11 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l0_delay", label: "Pad 11 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l0_decay", label: "Pad 11 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l1_level", label: "Pad 11 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l1_tune", label: "Pad 11 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l1_start", label: "Pad 11 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l1_delay", label: "Pad 11 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l1_decay", label: "Pad 11 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l2_level", label: "Pad 11 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l2_tune", label: "Pad 11 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l2_start", label: "Pad 11 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l2_delay", label: "Pad 11 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l2_decay", label: "Pad 11 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l3_level", label: "Pad 11 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l3_tune", label: "Pad 11 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l3_start", label: "Pad 11 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l3_delay", label: "Pad 11 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p10l3_decay", label: "Pad 11 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11_level", label: "Pad 12 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11_pan", label: "Pad 12 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11_tune", label: "Pad 12 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11_tone", label: "Pad 12 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11_drive", label: "Pad 12 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11_choke", label: "Pad 12 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p11_mode", label: "Pad 12 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p11l0_level", label: "Pad 12 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l0_tune", label: "Pad 12 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l0_start", label: "Pad 12 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l0_delay", label: "Pad 12 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l0_decay", label: "Pad 12 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l1_level", label: "Pad 12 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l1_tune", label: "Pad 12 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l1_start", label: "Pad 12 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l1_delay", label: "Pad 12 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l1_decay", label: "Pad 12 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l2_level", label: "Pad 12 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l2_tune", label: "Pad 12 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l2_start", label: "Pad 12 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l2_delay", label: "Pad 12 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l2_decay", label: "Pad 12 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l3_level", label: "Pad 12 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l3_tune", label: "Pad 12 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l3_start", label: "Pad 12 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l3_delay", label: "Pad 12 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p11l3_decay", label: "Pad 12 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12_level", label: "Pad 13 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12_pan", label: "Pad 13 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12_tune", label: "Pad 13 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12_tone", label: "Pad 13 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12_drive", label: "Pad 13 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12_choke", label: "Pad 13 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p12_mode", label: "Pad 13 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p12l0_level", label: "Pad 13 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l0_tune", label: "Pad 13 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l0_start", label: "Pad 13 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l0_delay", label: "Pad 13 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l0_decay", label: "Pad 13 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l1_level", label: "Pad 13 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l1_tune", label: "Pad 13 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l1_start", label: "Pad 13 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l1_delay", label: "Pad 13 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l1_decay", label: "Pad 13 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l2_level", label: "Pad 13 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l2_tune", label: "Pad 13 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l2_start", label: "Pad 13 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l2_delay", label: "Pad 13 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l2_decay", label: "Pad 13 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l3_level", label: "Pad 13 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l3_tune", label: "Pad 13 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l3_start", label: "Pad 13 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l3_delay", label: "Pad 13 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p12l3_decay", label: "Pad 13 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13_level", label: "Pad 14 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13_pan", label: "Pad 14 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13_tune", label: "Pad 14 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13_tone", label: "Pad 14 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13_drive", label: "Pad 14 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13_choke", label: "Pad 14 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p13_mode", label: "Pad 14 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p13l0_level", label: "Pad 14 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l0_tune", label: "Pad 14 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l0_start", label: "Pad 14 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l0_delay", label: "Pad 14 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l0_decay", label: "Pad 14 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l1_level", label: "Pad 14 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l1_tune", label: "Pad 14 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l1_start", label: "Pad 14 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l1_delay", label: "Pad 14 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l1_decay", label: "Pad 14 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l2_level", label: "Pad 14 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l2_tune", label: "Pad 14 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l2_start", label: "Pad 14 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l2_delay", label: "Pad 14 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l2_decay", label: "Pad 14 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l3_level", label: "Pad 14 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l3_tune", label: "Pad 14 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l3_start", label: "Pad 14 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l3_delay", label: "Pad 14 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p13l3_decay", label: "Pad 14 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14_level", label: "Pad 15 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14_pan", label: "Pad 15 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14_tune", label: "Pad 15 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14_tone", label: "Pad 15 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14_drive", label: "Pad 15 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14_choke", label: "Pad 15 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p14_mode", label: "Pad 15 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p14l0_level", label: "Pad 15 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l0_tune", label: "Pad 15 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l0_start", label: "Pad 15 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l0_delay", label: "Pad 15 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l0_decay", label: "Pad 15 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l1_level", label: "Pad 15 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l1_tune", label: "Pad 15 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l1_start", label: "Pad 15 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l1_delay", label: "Pad 15 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l1_decay", label: "Pad 15 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l2_level", label: "Pad 15 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l2_tune", label: "Pad 15 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l2_start", label: "Pad 15 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l2_delay", label: "Pad 15 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l2_decay", label: "Pad 15 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l3_level", label: "Pad 15 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l3_tune", label: "Pad 15 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l3_start", label: "Pad 15 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l3_delay", label: "Pad 15 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p14l3_decay", label: "Pad 15 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15_level", label: "Pad 16 Level", min: -24.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15_pan", label: "Pad 16 Pan", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15_tune", label: "Pad 16 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15_tone", label: "Pad 16 Tone", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15_drive", label: "Pad 16 Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15_choke", label: "Pad 16 Choke", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "1", "2", "3", "4"]), rate_switch: false },
    ParamSpec { key: "p15_mode", label: "Pad 16 Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stack", "Velocity", "Cycle", "Random"]), rate_switch: false },
    ParamSpec { key: "p15l0_level", label: "Pad 16 L1 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l0_tune", label: "Pad 16 L1 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l0_start", label: "Pad 16 L1 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l0_delay", label: "Pad 16 L1 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l0_decay", label: "Pad 16 L1 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l1_level", label: "Pad 16 L2 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l1_tune", label: "Pad 16 L2 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l1_start", label: "Pad 16 L2 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l1_delay", label: "Pad 16 L2 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l1_decay", label: "Pad 16 L2 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l2_level", label: "Pad 16 L3 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l2_tune", label: "Pad 16 L3 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l2_start", label: "Pad 16 L3 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l2_delay", label: "Pad 16 L3 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l2_decay", label: "Pad 16 L3 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l3_level", label: "Pad 16 L4 Level", min: -60.0, max: 6.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l3_tune", label: "Pad 16 L4 Tune", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l3_start", label: "Pad 16 L4 Start", min: 0.0, max: 0.95, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l3_delay", label: "Pad 16 L4 Delay", min: 0.0, max: 0.05, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "p15l3_decay", label: "Pad 16 L4 Decay", min: 0.01, max: 4.0, def: 4.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

pub static INSTRUMENTS: [(&str, &[ParamSpec]); 13] = [
    ("poly", &INST_POLY),
    ("duo", &INST_DUO),
    ("fm", &INST_FM),
    ("mono", &INST_MONO),
    ("pluck", &INST_PLUCK),
    ("keys", &INST_KEYS),
    ("sampler", &INST_SAMPLER),
    ("ksampler", &INST_KSAMPLER),
    ("granular", &INST_GRANULAR),
    ("drum", &INST_DRUM),
    ("kitbash", &INST_KITBASH),
    ("audiobus", &INST_AUDIOBUS),
    ("velcro", &crate::velcro_params::INST_VELCRO),
];

static FX_EQ: [ParamSpec; 3] = [
    ParamSpec { key: "low", label: "Low", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mid", label: "Mid", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "high", label: "High", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_FILTER: [ParamSpec; 4] = [
    ParamSpec { key: "ftype", label: "Type", min: 0.0, max: 2.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["LP", "HP", "BP"]), rate_switch: false },
    ParamSpec { key: "freq", label: "Freq", min: 40.0, max: 18000.0, def: 2000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "q", label: "Res", min: 0.0, max: 12.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "slope", label: "Slope", min: 0.0, max: 2.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["12dB", "24dB", "48dB"]), rate_switch: false },
];

static FX_DELAY: [ParamSpec; 3] = [
    ParamSpec { key: "time", label: "Time", min: 0.0, max: 5.0, def: 2.0, curve: Curve::Linear, int: true, steps: Some(&["1/32", "1/16", "1/8", "3/16", "1/4", "1/2"]), rate_switch: false },
    ParamSpec { key: "fb", label: "Feedback", min: 0.0, max: 0.85, def: 0.35, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.35, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_REVERB: [ParamSpec; 32] = [
    ParamSpec { key: "size", label: "Decay", min: 0.2, max: 10.0, def: 2.2, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mode", label: "Type", min: 0.0, max: 7.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Classic", "Room", "Hall", "Nebula", "Plate", "Chamber", "Real space", "Impulse file"]), rate_switch: false },
    ParamSpec { key: "plate", label: "Plate", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Bright steel", "Warm steel", "Tight steel", "Dark steel"]), rate_switch: false },
    ParamSpec { key: "chamber", label: "Chamber", min: 0.0, max: 2.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Tiled", "Mirrored", "Stone"]), rate_switch: false },
    ParamSpec { key: "place", label: "Space", min: 0.0, max: 8.0, def: 2.0, curve: Curve::Linear, int: true, steps: Some(&["Studio", "Drum room", "Concert hall", "Cathedral", "Stairwell", "Tunnel", "Water tank", "Open air", "Spring tank"]), rate_switch: false },
    ParamSpec { key: "space", label: "Size", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "pre", label: "PreDelay", min: 0.0005, max: 2.0, def: 0.02, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "preSync", label: "Pre Sync", min: 0.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Free", "1/64", "1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/8D", "1/4", "1/4D", "1/2", "1 bar"]), rate_switch: false },
    ParamSpec { key: "preFb", label: "Feedback", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "wow", label: "Tape Wow", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "drive", label: "Drive", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "verb", label: "Reverb Amt", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "loCut", label: "Low Cut", min: 20.0, max: 6400.0, def: 20.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "hiCut", label: "High Cut", min: 500.0, max: 20000.0, def: 20000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "diff", label: "Diffusion", min: 0.0, max: 1.0, def: 0.7, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "dens", label: "Density", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["Sparse", "Dense"]), rate_switch: false },
    ParamSpec { key: "early", label: "Early/Late", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "dampType", label: "Damping", min: 0.0, max: 7.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Air", "Curtains", "Carpet", "Plate damper", "Bass trap", "Both ends", "Hollow", "Hard walls"]), rate_switch: false },
    ParamSpec { key: "damp", label: "Damp", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "dampHz", label: "Damp Freq", min: 150.0, max: 16000.0, def: 5000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "bass", label: "Bass Decay", min: 0.25, max: 2.5, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mod", label: "Mod", min: 0.0, max: 1.0, def: 0.2, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "rate", label: "Mod Rate", min: 0.05, max: 8.0, def: 0.5, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "treble", label: "Treble", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "width", label: "Width", min: 0.0, max: 2.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "duck", label: "Duck", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "freeze", label: "Freeze", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mic", label: "Mics", min: 0.0, max: 2.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["Close", "Middle", "Far wall"]), rate_switch: false },
    ParamSpec { key: "spk", label: "Speaker", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Full range", "Horn"]), rate_switch: false },
    ParamSpec { key: "rev", label: "Reverse", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "On"]), rate_switch: false },
    ParamSpec { key: "len", label: "Length", min: 0.25, max: 1.5, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_PLATE: [ParamSpec; 4] = [
    ParamSpec { key: "decay", label: "Decay", min: 0.3, max: 8.0, def: 1.8, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "predelay", label: "PreDelay", min: 0.0, max: 0.2, def: 0.02, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "damp", label: "Damp", min: 500.0, max: 16000.0, def: 6000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_EQ7: [ParamSpec; 21] = [
    ParamSpec { key: "b0_freq", label: "LoShelf Freq", min: 20.0, max: 20000.0, def: 60.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b0_gain", label: "LoShelf Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b0_q", label: "LoShelf Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b1_freq", label: "Band 2 Freq", min: 20.0, max: 20000.0, def: 150.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b1_gain", label: "Band 2 Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b1_q", label: "Band 2 Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b2_freq", label: "Band 3 Freq", min: 20.0, max: 20000.0, def: 400.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b2_gain", label: "Band 3 Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b2_q", label: "Band 3 Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b3_freq", label: "Band 4 Freq", min: 20.0, max: 20000.0, def: 1000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b3_gain", label: "Band 4 Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b3_q", label: "Band 4 Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b4_freq", label: "Band 5 Freq", min: 20.0, max: 20000.0, def: 2500.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b4_gain", label: "Band 5 Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b4_q", label: "Band 5 Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b5_freq", label: "Band 6 Freq", min: 20.0, max: 20000.0, def: 6000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b5_gain", label: "Band 6 Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b5_q", label: "Band 6 Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b6_freq", label: "HiShelf Freq", min: 20.0, max: 20000.0, def: 12000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b6_gain", label: "HiShelf Gain", min: -15.0, max: 15.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b6_q", label: "HiShelf Q", min: 0.3, max: 12.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static FX_CHORUS: [ParamSpec; 3] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.01, max: 300.0, def: 1.5, curve: Curve::Exp, int: false, steps: None, rate_switch: true },
    ParamSpec { key: "depth", label: "Depth", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_DIST: [ParamSpec; 4] = [
    ParamSpec { key: "amt", label: "Drive", min: 0.0, max: 1.0, def: 0.4, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "curve", label: "Curve", min: 0.0, max: 8.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Classic", "Soft", "Hard", "Diode", "Tube", "Fold", "Rectify", "Tape", "Fuzz"]), rate_switch: false },
    ParamSpec { key: "cab", label: "Cabinet", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["No cabinet", "Combo 1x12", "Stack 4x12", "Bass 1x15", "Radio"]), rate_switch: false },
];

static FX_CRUSH: [ParamSpec; 2] = [
    ParamSpec { key: "bits", label: "Bits", min: 1.0, max: 16.0, def: 8.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_COMP: [ParamSpec; 4] = [
    ParamSpec { key: "thresh", label: "Thresh", min: -60.0, max: 0.0, def: -20.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "ratio", label: "Ratio", min: 1.0, max: 20.0, def: 4.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 0.3, def: 0.01, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.02, max: 1.0, def: 0.2, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
];

static FX_OPTO: [ParamSpec; 3] = [
    ParamSpec { key: "reduction", label: "Peak Redux", min: 0.0, max: 1.0, def: 0.4, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Gain", min: -12.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mode", label: "Mode", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Comp", "Limit"]), rate_switch: false },
];

static FX_MBCOMP: [ParamSpec; 14] = [
    ParamSpec { key: "mode", label: "Mode", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Comp", "Expand"]), rate_switch: false },
    ParamSpec { key: "xlo", label: "Lo×", min: 60.0, max: 1000.0, def: 250.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "xhi", label: "Hi×", min: 1000.0, max: 12000.0, def: 2500.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.001, max: 0.3, def: 0.02, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.02, max: 1.0, def: 0.18, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b0_thresh", label: "Lo Thr", min: -60.0, max: 0.0, def: -24.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b0_ratio", label: "Lo Ratio", min: 1.0, max: 20.0, def: 2.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b0_gain", label: "Lo Gain", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b1_thresh", label: "Mid Thr", min: -60.0, max: 0.0, def: -24.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b1_ratio", label: "Mid Ratio", min: 1.0, max: 20.0, def: 2.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b1_gain", label: "Mid Gain", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b2_thresh", label: "Hi Thr", min: -60.0, max: 0.0, def: -24.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b2_ratio", label: "Hi Ratio", min: 1.0, max: 20.0, def: 2.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "b2_gain", label: "Hi Gain", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_GATE: [ParamSpec; 18] = [
    ParamSpec { key: "thresh", label: "Thresh", min: -80.0, max: 0.0, def: -40.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "up", label: "Up Thr", min: -40.0, max: 40.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "dn", label: "Dn Thr", min: -40.0, max: 40.0, def: -6.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "range", label: "Range", min: -100.0, max: 0.0, def: -60.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "ratio", label: "Ratio", min: 1.0, max: 20.0, def: 20.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "knee", label: "Knee", min: 0.0, max: 24.0, def: 3.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "attack", label: "Attack", min: 0.0001, max: 0.3, def: 0.002, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "hold", label: "Hold", min: 0.001, max: 2.0, def: 0.05, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "release", label: "Release", min: 0.005, max: 3.0, def: 0.15, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "look", label: "Look", min: 0.0, max: 10.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "hpf", label: "Key HP", min: 20.0, max: 2000.0, def: 20.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "lpf", label: "Key LP", min: 200.0, max: 20000.0, def: 20000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "key", label: "Key", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Stereo", "Left", "Right", "Mid", "Side"]), rate_switch: false },
    ParamSpec { key: "det", label: "Detect", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Peak", "RMS"]), rate_switch: false },
    ParamSpec { key: "listen", label: "Listen", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "On"]), rate_switch: false },
    ParamSpec { key: "inverse", label: "Inverse", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "On"]), rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Output", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_PHASER: [ParamSpec; 3] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.01, max: 300.0, def: 0.8, curve: Curve::Exp, int: false, steps: None, rate_switch: true },
    ParamSpec { key: "octaves", label: "Sweep", min: 1.0, max: 6.0, def: 3.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_PINGPONG: [ParamSpec; 3] = [
    ParamSpec { key: "time", label: "Time", min: 0.0, max: 5.0, def: 2.0, curve: Curve::Linear, int: true, steps: Some(&["1/32", "1/16", "1/8", "3/16", "1/4", "1/2"]), rate_switch: false },
    ParamSpec { key: "fb", label: "Feedback", min: 0.0, max: 0.85, def: 0.4, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_AUTOFILT: [ParamSpec; 4] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.01, max: 300.0, def: 1.0, curve: Curve::Exp, int: false, steps: None, rate_switch: true },
    ParamSpec { key: "depth", label: "Depth", min: 0.0, max: 1.0, def: 0.7, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "base", label: "Base", min: 80.0, max: 4000.0, def: 350.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_TREM: [ParamSpec; 3] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.01, max: 300.0, def: 5.0, curve: Curve::Exp, int: false, steps: None, rate_switch: true },
    ParamSpec { key: "depth", label: "Depth", min: 0.0, max: 1.0, def: 0.6, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_AUTOPAN: [ParamSpec; 2] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.01, max: 300.0, def: 1.5, curve: Curve::Exp, int: false, steps: None, rate_switch: true },
    ParamSpec { key: "depth", label: "Depth", min: 0.0, max: 1.0, def: 0.8, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_VIB: [ParamSpec; 3] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.01, max: 300.0, def: 5.0, curve: Curve::Exp, int: false, steps: None, rate_switch: true },
    ParamSpec { key: "depth", label: "Depth", min: 0.0, max: 0.6, def: 0.15, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_CHEBY: [ParamSpec; 2] = [
    ParamSpec { key: "order", label: "Order", min: 2.0, max: 14.0, def: 3.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.35, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_WIDEN: [ParamSpec; 1] = [
    ParamSpec { key: "width", label: "Width", min: 0.0, max: 1.0, def: 0.8, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_SHIFT: [ParamSpec; 2] = [
    ParamSpec { key: "amt", label: "Shift", min: -400.0, max: 400.0, def: 60.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.4, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_DUCK: [ParamSpec; 3] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.0, max: 5.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["1/2", "1/4", "1/4T", "1/8", "1/8T", "1/16"]), rate_switch: false },
    ParamSpec { key: "amount", label: "Amount", min: 0.0, max: 1.0, def: 0.7, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "curve", label: "Release", min: 0.1, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_AUTOTUNE: [ParamSpec; 4] = [
    ParamSpec { key: "amount", label: "Amount", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "speed", label: "Speed", min: 1.0, max: 200.0, def: 20.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mode", label: "Snap", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Key", "Chr"]), rate_switch: false },
];

static FX_DESTROYER: [ParamSpec; 22] = [
    ParamSpec { key: "drive", label: "Drive", min: 0.0, max: 48.0, def: 18.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "flat", label: "Flatten", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "curve", label: "Curve", min: 0.0, max: 5.0, def: 2.0, curve: Curve::Linear, int: true, steps: Some(&["Soft", "Hard", "Diode", "Tube", "Fold", "Rectify"]), rate_switch: false },
    ParamSpec { key: "bias", label: "Bias", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "thresh", label: "Clip Lvl", min: -24.0, max: 0.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "route", label: "Routing", min: 0.0, max: 8.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["All Pre", "1 Pre 2 Post", "1 Pre 2 Side", "1 Post 2 Pre", "All Post", "1 Post 2 Side", "1 Side 2 Pre", "1 Side 2 Post", "All Side"]), rate_switch: false },
    ParamSpec { key: "f1type", label: "F1 Type", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "LP", "BP", "HP", "BR"]), rate_switch: false },
    ParamSpec { key: "f1freq", label: "F1 Freq", min: 20.0, max: 20000.0, def: 800.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f1res", label: "F1 Res", min: 0.0, max: 1.0, def: 0.2, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f1vol", label: "F1 Vol", min: -24.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f2type", label: "F2 Type", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "LP", "BP", "HP", "BR"]), rate_switch: false },
    ParamSpec { key: "f2freq", label: "F2 Freq", min: 20.0, max: 20000.0, def: 3000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f2res", label: "F2 Res", min: 0.0, max: 1.0, def: 0.2, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f2vol", label: "F2 Vol", min: -24.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f3type", label: "Tone Type", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "LP", "BP", "HP", "BR"]), rate_switch: false },
    ParamSpec { key: "f3freq", label: "Tone Freq", min: 20.0, max: 20000.0, def: 8000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f3res", label: "Tone Res", min: 0.0, max: 1.0, def: 0.1, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "f3vol", label: "Tone Vol", min: -24.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "os", label: "Quality", min: 0.0, max: 2.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["1x", "2x", "4x"]), rate_switch: false },
    ParamSpec { key: "limit", label: "Limiter", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "On"]), rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Output", min: -24.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_ORBIT: [ParamSpec; 8] = [
    ParamSpec { key: "path", label: "Path", min: 0.0, max: 4.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Circle", "Figure 8", "Fly-by", "Pendulum", "Drift"]), rate_switch: false },
    ParamSpec { key: "rate", label: "Rate", min: 0.0, max: 6.0, def: 3.0, curve: Curve::Linear, int: true, steps: Some(&["8 bar", "4 bar", "2 bar", "1 bar", "1/2", "1/4", "1/8"]), rate_switch: false },
    ParamSpec { key: "dist", label: "Distance", min: 0.5, max: 10.0, def: 2.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "height", label: "Height", min: -1.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "width", label: "Width", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "doppler", label: "Doppler", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Output", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_STUTTER: [ParamSpec; 10] = [
    ParamSpec { key: "interval", label: "Interval", min: 0.0, max: 3.0, def: 2.0, curve: Curve::Linear, int: true, steps: Some(&["1/4", "1/2", "1 bar", "2 bar"]), rate_switch: false },
    ParamSpec { key: "chance", label: "Chance", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gate", label: "Length", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "grid", label: "Grid", min: 0.0, max: 5.0, def: 2.0, curve: Curve::Linear, int: true, steps: Some(&["1/4", "1/8", "1/16", "1/32", "1/64", "1/8T"]), rate_switch: false },
    ParamSpec { key: "decay", label: "Shrink", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "pitch", label: "Pitch", min: -12.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "reverse", label: "Reverse", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "fade", label: "Fade", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Output", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_DROPOUT: [ParamSpec; 8] = [
    ParamSpec { key: "bitrate", label: "Bitrate", min: 8.0, max: 320.0, def: 48.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "warble", label: "Warble", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "bw", label: "Bandwidth", min: 1000.0, max: 20000.0, def: 16000.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "loss", label: "Loss", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "burst", label: "Burst", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "conceal", label: "Conceal", min: 0.0, max: 2.0, def: 1.0, curve: Curve::Linear, int: true, steps: Some(&["Silence", "Repeat", "Noise"]), rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Output", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static FX_CLOUD: [ParamSpec; 12] = [
    ParamSpec { key: "size", label: "Size", min: 10.0, max: 500.0, def: 80.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "density", label: "Density", min: 1.0, max: 100.0, def: 20.0, curve: Curve::Exp, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "delay", label: "Delay", min: 0.0, max: 2000.0, def: 250.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "spray", label: "Spray", min: 0.0, max: 1.0, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "pitch", label: "Pitch", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "scatter", label: "Scatter", min: 0.0, max: 12.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "reverse", label: "Reverse", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "spread", label: "Spread", min: 0.0, max: 1.0, def: 0.6, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "feedback", label: "Feedback", min: 0.0, max: 0.95, def: 0.3, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "freeze", label: "Freeze", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Off", "On"]), rate_switch: false },
    ParamSpec { key: "mix", label: "Mix", min: 0.0, max: 1.0, def: 0.5, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "gain", label: "Output", min: -24.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

/// Every effect type, in schema.ts order.
pub static EFFECTS: [(&str, &[ParamSpec]); 29] = [
    ("eq", &FX_EQ),
    ("filter", &FX_FILTER),
    ("delay", &FX_DELAY),
    ("reverb", &FX_REVERB),
    ("plate", &FX_PLATE),
    ("eq7", &FX_EQ7),
    ("chorus", &FX_CHORUS),
    ("dist", &FX_DIST),
    ("crush", &FX_CRUSH),
    ("comp", &FX_COMP),
    ("opto", &FX_OPTO),
    ("mbcomp", &FX_MBCOMP),
    ("gate", &FX_GATE),
    ("phaser", &FX_PHASER),
    ("pingpong", &FX_PINGPONG),
    ("autofilt", &FX_AUTOFILT),
    ("trem", &FX_TREM),
    ("autopan", &FX_AUTOPAN),
    ("vib", &FX_VIB),
    ("cheby", &FX_CHEBY),
    ("widen", &FX_WIDEN),
    ("shift", &FX_SHIFT),
    ("duck", &FX_DUCK),
    ("autotune", &FX_AUTOTUNE),
    ("destroyer", &FX_DESTROYER),
    ("orbit", &FX_ORBIT),
    ("stutter", &FX_STUTTER),
    ("dropout", &FX_DROPOUT),
    ("cloud", &FX_CLOUD),
];

static MIDIFX_SCALE: [ParamSpec; 0] = [
];

static MIDIFX_CHORD: [ParamSpec; 3] = [
    ParamSpec { key: "i1", label: "+ Semi 1", min: -12.0, max: 24.0, def: 4.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "i2", label: "+ Semi 2", min: -12.0, max: 24.0, def: 7.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "i3", label: "+ Semi 3", min: -12.0, max: 24.0, def: 0.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
];

static MIDIFX_ARP: [ParamSpec; 5] = [
    ParamSpec { key: "rate", label: "Rate", min: 0.0, max: 5.0, def: 3.0, curve: Curve::Linear, int: true, steps: Some(&["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"]), rate_switch: false },
    ParamSpec { key: "mode", label: "Mode", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Up", "Down", "Up-Dn", "Rand"]), rate_switch: false },
    ParamSpec { key: "pat", label: "Pattern", min: 0.0, max: 3.0, def: 0.0, curve: Curve::Linear, int: true, steps: Some(&["Octave", "5ths", "Scale", "Select"]), rate_switch: false },
    ParamSpec { key: "oct", label: "Octaves", min: 1.0, max: 4.0, def: 1.0, curve: Curve::Linear, int: true, steps: None, rate_switch: false },
    ParamSpec { key: "gate", label: "Gate", min: 0.1, max: 1.0, def: 0.8, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static MIDIFX_VELO: [ParamSpec; 2] = [
    ParamSpec { key: "scale", label: "Scale", min: 0.0, max: 2.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "rand", label: "Random", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

static MIDIFX_RAND: [ParamSpec; 2] = [
    ParamSpec { key: "chance", label: "Chance", min: 0.0, max: 1.0, def: 1.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
    ParamSpec { key: "octave", label: "Oct Jump", min: 0.0, max: 1.0, def: 0.0, curve: Curve::Linear, int: false, steps: None, rate_switch: false },
];

/// Every MIDI fx type, in schema.ts order.
pub static MIDI_FX: [(&str, &[ParamSpec]); 5] = [
    ("scale", &MIDIFX_SCALE),
    ("chord", &MIDIFX_CHORD),
    ("arp", &MIDIFX_ARP),
    ("velo", &MIDIFX_VELO),
    ("rand", &MIDIFX_RAND),
];

fn lookup(table: &'static [(&'static str, &'static [ParamSpec])], ty: &str) -> &'static [ParamSpec] {
    // Unknown types fall back to the first entry, mirroring schema.ts
    // instSchema()/fxSchema()/midiFxSchema().
    table
        .iter()
        .find(|(t, _)| *t == ty)
        .unwrap_or(&table[0])
        .1
}

/// Param specs for an instrument type (schema.ts `instSchema(type).params`).
pub fn inst_params(ty: &str) -> &'static [ParamSpec] {
    lookup(&INSTRUMENTS, ty)
}

/// Param specs for an effect type (schema.ts `fxSchema(type).params`).
pub fn fx_params(ty: &str) -> &'static [ParamSpec] {
    lookup(&EFFECTS, ty)
}

/// Param specs for a MIDI fx type (schema.ts `midiFxSchema(type).params`).
pub fn midifx_params(ty: &str) -> &'static [ParamSpec] {
    lookup(&MIDI_FX, ty)
}

/// `(key, default)` pairs for a spec list (schema.ts `defaultsFor`).
pub fn default_params(
    specs: &'static [ParamSpec],
) -> impl Iterator<Item = (&'static str, f32)> {
    specs.iter().map(|s| (s.key, s.def))
}

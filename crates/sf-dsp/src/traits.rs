//! Device trait contract — verbatim from docs/RUST_ARCH.md ("Device traits").
//! When this file and the doc disagree, fix this file.

pub trait EffectDsp: Send {
    fn prepare(&mut self, sample_rate: f32);
    /// Param keys are the FROZEN schema keys (src/audio/schema.ts). Values are
    /// raw (unnormalized) spec-range values. Called at block boundaries only.
    fn set_param(&mut self, key: &str, value: f32);
    fn process(&mut self, l: &mut [f32], r: &mut [f32]);
    /// Tempo-synced devices (duck, autofilt, trem…): transport position in ticks.
    fn tick(&mut self, _pos_ticks: f64, _playing: bool, _bpm: f64) {}
    /// Sidechain trigger (duck): a source note fired.
    fn trigger(&mut self) {}
    /// Gain reduction in dB (≤ 0) for GR meters; per-band variant for mbcomp.
    fn gr_db(&self) -> f32 {
        0.0
    }
    fn gr_bands(&self) -> [f32; 3] {
        [0.0; 3]
    }
    fn reset(&mut self) {}
    /// Load/clear the device's audio file (Reverb: an impulse response).
    /// Control path only.
    fn set_sample(&mut self, _buf: Option<std::sync::Arc<crate::sample::SampleBuf>>) {}
    /// Control path, once, after the saved params (and sample) are set: may
    /// allocate and finish slow preparation before the audio thread gets it.
    fn settle(&mut self) {}
}

pub trait InstrumentDsp: Send {
    fn prepare(&mut self, sample_rate: f32);
    fn set_param(&mut self, key: &str, value: f32);
    fn note_on(&mut self, pitch: u8, vel: f32);
    fn note_off(&mut self, pitch: u8);
    /// Fixed-length trigger (scheduler path): duration in seconds.
    fn trigger(&mut self, pitch: u8, dur_sec: f32, vel: f32);
    /// ADDITIVE render: mix into l/r (the track buffer may carry other voices).
    fn process(&mut self, l: &mut [f32], r: &mut [f32]);
    /// Per-pad outputs (Drum Kit, Kitbash): pads whose bit is set in `mask`
    /// render ADDITIVELY into `pads_l[pad]` / `pads_r[pad]` instead of l/r.
    /// Defaulted: instruments without pads ignore the mask.
    fn process_split(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        _mask: u32,
        _pads_l: &mut [Vec<f32>],
        _pads_r: &mut [Vec<f32>],
    ) {
        self.process(l, r)
    }
    /// Load/clear a sample (control path — Arc clone is fine here). Slot 0 is
    /// the instrument's main sample; drum pads use slots 0–7. Defaulted no-op
    /// so non-sampled instruments ignore it.
    fn set_sample(&mut self, _slot: u32, _buf: Option<std::sync::Arc<crate::sample::SampleBuf>>) {}
    /// Non-numeric state (inst.data: drawn shapes, patterns…). Control path:
    /// may allocate. Defaulted no-op.
    fn set_data(&mut self, _key: &str, _value: &str) {}
    /// Called once per block with the song tempo (tempo-synced instruments).
    fn set_tempo(&mut self, _bpm: f64) {}
    /// Live display values (Velcro's window). True = wrote `out`.
    fn monitor_into(&mut self, _out: &mut [f32]) -> bool {
        false
    }
    fn reset(&mut self);
}

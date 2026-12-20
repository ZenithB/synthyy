//! Kitbash through the whole native graph: inst.layers ("pad.layer" → sample
//! id) are injected from the sample bank at build time, the scheduled notes
//! (pitch = pad) play them, and a layer whose sample is missing stays silent.

use std::sync::Arc;

use sf_render::{render_project_with_bank, Fixture};

fn fixture() -> Fixture {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-kitbash.json"),
    )
    .unwrap();
    serde_json::from_str(&json).unwrap()
}

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

#[test]
fn layers_from_the_bank_play_and_missing_ones_are_silent() {
    let fx = fixture();
    let sr = 48_000.0f32;
    // no bank: the fixture's layer ids don't exist → silence, no panic
    let (l0, _) = render_project_with_bank(&fx.project, &fx.scope, sr, &sf_engine::SampleBank::new()).unwrap();
    assert!(rms(&l0) < 1e-7, "missing samples must render silent: {}", rms(&l0));

    // the same ids in the bank → pad 1 sounds
    let mut bank = sf_engine::SampleBank::new();
    let tone: Vec<f32> = (0..(sr as usize / 2))
        .map(|i| (std::f32::consts::TAU * 110.0 * i as f32 / sr).sin() * 0.5)
        .collect();
    for id in ["kb-missing-a", "kb-missing-b"] {
        bank.insert(id.to_string(), Arc::new(sf_dsp::sample::SampleBuf { sample_rate: sr, l: tone.clone(), r: vec![] }));
    }
    let (l, r) = render_project_with_bank(&fx.project, &fx.scope, sr, &bank).unwrap();
    assert!(l.iter().chain(r.iter()).all(|s| s.is_finite()));
    assert!(rms(&l) > 1e-3, "kitbash layers render: rms {}", rms(&l));
}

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

#[test]
fn pad_pan_reaches_the_output_through_the_track() {
    let fx = fixture();
    let sr = 48_000.0f32;
    let mut bank = sf_engine::SampleBank::new();
    let tone: Vec<f32> = (0..(sr as usize / 2))
        .map(|i| (std::f32::consts::TAU * 110.0 * i as f32 / sr).sin() * 0.5)
        .collect();
    for id in ["kb-missing-a", "kb-missing-b"] {
        bank.insert(id.to_string(), Arc::new(sf_dsp::sample::SampleBuf { sample_rate: sr, l: tone.clone(), r: vec![] }));
    }
    let peak = |v: &[f32]| v.iter().fold(0.0f32, |m, x| m.max(x.abs()));

    // 1) pan saved in the project
    let mut p = fx.project.clone();
    p.tracks[0].inst.params.insert("p0_pan".into(), -1.0);
    let (l, r) = render_project_with_bank(&p, &fx.scope, sr, &bank).unwrap();
    assert!(peak(&l) > 0.1, "left sounds: {}", peak(&l));
    assert!(peak(&r) < 1e-6, "pad 1 panned hard left must leave the right silent: {}", peak(&r));

    // 2) pan changed live (the desktop param fast path: resolver → SetParam)
    let (mut eng, _) = sf_render::prepare_engine(&fx.project, &fx.scope, sr, &bank).unwrap();
    let tid = fx.project.tracks[0].id.clone().unwrap();
    let a = eng.resolver().param(&format!("{tid}|inst|p0_pan")).expect("pan is addressable");
    assert!(eng.push_cmd(sf_engine::Cmd::SetParam { target: a.target, slot: a.slot, param: a.param, value: 1.0 }));
    let (mut bl, mut br) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    let (mut pl, mut pr) = (0.0f32, 0.0f32);
    for _ in 0..(sr as usize * 2 / 512) {
        eng.process(&mut bl, &mut br);
        pl = pl.max(peak(&bl));
        pr = pr.max(peak(&br));
    }
    assert!(pr > 0.1 && pl < 1e-6, "live pan hard right: L {pl} R {pr}");
}

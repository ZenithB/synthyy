//! Track envelopes (`envs`): note-triggered modulation of any parameter.

use sf_project::project::{ProjectJSON, TrackJSON};
use sf_render::{render_project_with_bank, Fixture};

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn set_env(t: &mut TrackJSON, amt: f64, src: &str, pitch: i32, on: u8) {
    t.envs = serde_json::from_value(serde_json::json!([{
        "id": "e1", "on": on, "a": 0.001, "h": 0.5, "d": 0.3, "s": 1, "r": 0.5, "amt": amt, "vel": 0,
        "src": src, "srcPitch": pitch, "targets": [{ "dest": "mix", "fxId": "", "pkey": "gain" }]
    }]))
    .unwrap();
}

#[test]
fn notes_open_the_envelope() {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-drum.json"),
    )
    .unwrap();
    let fx: Fixture = serde_json::from_str(&json).unwrap();
    let render = |p: &ProjectJSON| {
        let (l, r) = render_project_with_bank(p, &fx.scope, 48_000.0, &sf_engine::SampleBank::new()).unwrap();
        rms(&l) + rms(&r)
    };
    let mut p = fx.project.clone();
    p.tracks[0].gain = -48.0;
    let shut = render(&p);
    set_env(&mut p.tracks[0], 0.7, "", -1, 1);
    let open = render(&p);
    assert!(open > shut * 10.0, "each hit opens the fader: {open} vs {shut}");
    set_env(&mut p.tracks[0], 0.7, "", -1, 0);
    assert!((render(&p) - shut).abs() < 1e-6, "switched off = no change");
    set_env(&mut p.tracks[0], 0.7, "", 15, 1);
    assert!(render(&p) < shut * 1.05, "a pad that never plays doesn't trigger it");
    set_env(&mut p.tracks[0], 0.7, "gone", -1, 1);
    assert!(render(&p) < shut * 1.05, "nor does a deleted track");

    // triggered by another track, even a muted one
    let mut src = p.tracks[0].clone();
    src.id = Some("ghost".into());
    src.envs = None;
    src.mute = true;
    for (k, c) in p.clips.clone() {
        let (_, scene) = k.split_once('|').unwrap();
        p.clips.insert(format!("ghost|{scene}"), c);
    }
    p.tracks.push(src);
    set_env(&mut p.tracks[0], 0.7, "ghost", -1, 1);
    let keyed = render(&p);
    assert!(keyed > shut * 10.0, "triggered from another track: {keyed}");
}

//! Velcro inside the desktop engine: plays from a project, survives rebuilds
//! mid-note, treats a removed param as its default, publishes its display
//! values, and never allocates on the audio thread.

use sf_project::project::ProjectJSON;
use sf_render::Fixture;

#[global_allocator]
static A: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn fixture(params: serde_json::Value, data: serde_json::Value) -> Fixture {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-drum.json"),
    )
    .unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v["project"]["tracks"][0]["inst"] = serde_json::json!({ "type": "velcro", "params": params, "data": data });
    let notes = &mut v["project"]["clips"]["t1|s1"]["notes"];
    for (i, n) in notes.as_object_mut().unwrap().values_mut().enumerate() {
        n["p"] = serde_json::json!(48 + 5 * i);
        n["d"] = serde_json::json!(90);
    }
    serde_json::from_value(v).unwrap()
}

/// Three oscillators, both filters, matrix, drawn LFO, effects.
fn big() -> Fixture {
    fixture(
        serde_json::json!({
            "a_on": 1, "a_wt": 1, "a_uni": 7, "a_w1": 2, "a_w1a": 0.4, "b_on": 1, "b_wt": 9, "b_w1": 33, "b_w1a": 0.3,
            "s_on": 1, "n_on": 1, "f1_on": 1, "f1_cut": 900, "f2_on": 1, "f2_type": 35, "f1_rt": 1,
            "m1_src": 11, "m1_dst": 3, "m1_amt": 0.6, "m2_src": 12, "m2_dst": 11, "m2_amt": 0.2, "l1_shape": 6,
            "x1_type": 1, "x2_type": 6, "x3_type": 9, "x4_type": 10, "x5_type": 13, "g_poly": 8, "e1_r": 0.3
        }),
        serde_json::json!({ "lfo1": "0,0,0;0.3,1,0.4;1,0,0" }),
    )
}

fn play(fx: &Fixture, secs: f32, every: Option<usize>, edit: impl Fn(usize) -> ProjectJSON) -> Vec<f32> {
    let sr = 48_000.0;
    let bank = sf_engine::SampleBank::new();
    let (mut eng, _) = sf_render::prepare_engine(&fx.project, &fx.scope, sr, &bank).unwrap();
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let mut out = Vec::new();
    for b in 0..(secs * sr / 256.0) as usize {
        if every.is_some_and(|k| b > 0 && b % k == 0) {
            eng.load_project_with_bank(&edit(b), &bank);
        }
        assert_no_alloc::assert_no_alloc(|| eng.process(&mut l, &mut r));
        out.extend_from_slice(&l);
    }
    out
}
fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

#[test]
fn plays_and_rebuilds_mid_note_are_inaudible_without_allocating() {
    let fx = big();
    let p = sf_render::with_defaults(&fx.project);
    let a = play(&fx, 3.0, None, |_| p.clone());
    assert!(rms(&a) > 0.01 && a.iter().all(|s| s.is_finite()), "sounds: {}", rms(&a));
    let b = play(&fx, 3.0, Some(40), |_| p.clone());
    let diff = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
    assert!(diff < 1e-4, "an unchanged rebuild must not be heard: {diff}");
}

#[test]
fn a_removed_param_returns_to_its_default_on_the_live_instance() {
    // osc A silenced by a stored level; the edit deletes the key (= default)
    let fx = fixture(serde_json::json!({ "a_level": 0.0 }), serde_json::json!({}));
    let p = sf_render::with_defaults(&fx.project);
    assert!(rms(&play(&fx, 1.0, None, |_| p.clone())) < 1e-6);
    let mut q = p.clone();
    q.tracks[0].inst.params.remove("a_level");
    let out = play(&fx, 2.5, Some(50), |_| q.clone());
    assert!(rms(&out[out.len() / 2..]) > 1e-3, "default level restored");
}

#[test]
fn live_midi_params_resolve_and_the_window_gets_display_values() {
    let fx = big();
    let (mut eng, _) = sf_render::prepare_engine(&fx.project, &fx.scope, 48_000.0, &sf_engine::SampleBank::new()).unwrap();
    let tid = fx.project.tracks[0].id.clone().unwrap();
    for k in ["k_bend", "k_wheel", "k_sus", "k_px", "k_rvel", "m48_amt", "x10_p6"] {
        assert!(eng.resolver().param(&format!("{tid}|inst|{k}")).is_some(), "{k} addressable");
    }
    let m = eng.meters();
    m.watch_monitor(0);
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    for _ in 0..40 {
        eng.process(&mut l, &mut r);
    }
    let f = eng.meters().watch_monitor(0);
    assert_eq!(f.len(), 1024);
    assert!(f[0] >= 1.0, "a voice is reported: {}", f[0]);
    assert!(f[64..192].iter().any(|x| x.abs() > 0.1), "waveform published");
}

//! The extended Reverb inside the desktop graph (docs/REVERB.md).

use sf_dsp::sample::SampleBuf;
use sf_engine::SampleBank;
use sf_project::project::{FxJSON, ProjectJSON};
use sf_project::registry::fx_params;
use sf_render::{render_project_with_bank, Fixture};
use std::sync::Arc;

#[test]
fn dsp_params_match_the_schema() {
    let reg = fx_params("reverb");
    assert_eq!(reg.len(), sf_dsp::fx::space::PARAMS.len());
    for (r, d) in reg.iter().zip(sf_dsp::fx::space::PARAMS) {
        assert_eq!((r.key, r.min, r.max, r.def), d);
    }
}

#[test]
fn modes_and_files_render() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-drum.json");
    let fx: Fixture = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut bank = SampleBank::new();
    bank.insert("ir1".into(), Arc::new(SampleBuf { sample_rate: 48_000.0, l: (0..24_000).map(|i| if i % 4000 == 100 { 1.0 } else { 0.0 }).collect(), r: vec![] }));
    let render = |params: serde_json::Value, file: Option<&str>| {
        let mut p: ProjectJSON = fx.project.clone();
        let mut v = serde_json::json!({ "id": "rv", "type": "reverb", "on": true, "params": params });
        if let Some(f) = file {
            v["sampleId"] = f.into();
        }
        p.tracks[0].fx = vec![serde_json::from_value::<FxJSON>(v).unwrap()];
        render_project_with_bank(&p, &fx.scope, 48_000.0, &bank).unwrap().0
    };
    let e = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
    let classic = render(serde_json::json!({ "size": 2.2, "mix": 1 }), None);
    // unknown to old projects, harmless in new ones: the extra keys change nothing in Classic
    let same = render(serde_json::json!({ "size": 2.2, "mix": 1, "mode": 0, "plate": 2, "damp": 1, "preFb": 1 }), None);
    assert_eq!(classic, same);
    for mode in 1..=6 {
        let w = render(serde_json::json!({ "size": 2.2, "mix": 1, "mode": mode }), None);
        let db = 10.0 * (e(&w) / e(&classic)).log10();
        assert!(db.abs() < 6.0, "mode {mode} is {db} dB from Classic");
        assert_ne!(w, classic);
    }
    assert!(e(&render(serde_json::json!({ "mix": 1, "mode": 7, "damp": 0 }), Some("ir1"))) > 1e-3);
    assert_eq!(e(&render(serde_json::json!({ "mix": 1, "mode": 7 }), Some("missing"))), 0.0);
}

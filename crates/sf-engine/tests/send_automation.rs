//! Automation of a single bus's send knob ("send|<bus id>|lvl").

use sf_project::project::{ProjectJSON, TrackJSON};
use sf_render::{render_project_with_bank, Fixture};

#[test]
fn a_clip_opens_one_bus_send() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-drum.json");
    let fx: Fixture = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut p = fx.project.clone();
    let mut bus: TrackJSON = p.tracks[0].clone();
    bus.id = Some("b1".into());
    bus.kind = serde_json::from_value(serde_json::json!("bus")).unwrap();
    bus.inst.r#type = "audiobus".into();
    p.tracks.push(bus);
    let tid = p.tracks[0].id.clone().unwrap_or(p.tracks[0].name.clone());
    // heard only through the bus: its own output goes nowhere audible
    let render = |p: &ProjectJSON| {
        let (l, _) = render_project_with_bank(p, &fx.scope, 48_000.0, &sf_engine::SampleBank::new()).unwrap();
        l.iter().map(|s| s * s).sum::<f32>()
    };
    let set = |p: &mut ProjectJSON, v: Option<f64>| {
        p.tracks[0].sends = Some([("b1".to_string(), 0.0)].into_iter().collect());
        for (k, c) in p.clips.iter_mut().filter(|(k, _)| k.starts_with(&format!("{tid}|"))) {
            assert!(!k.is_empty());
            c.env = v.map(|v| serde_json::from_value(serde_json::json!({ "send|b1|lvl": [{ "t": 0, "v": v }] })).unwrap());
        }
    };
    set(&mut p, None);
    let dry = render(&p);
    set(&mut p, Some(0.0));
    assert_eq!(render(&p), dry, "a closed send adds nothing");
    set(&mut p, Some(1.0));
    assert!(render(&p) > dry * 1.5, "the automated send opens");
}

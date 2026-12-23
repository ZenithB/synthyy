//! Per-pad outputs (`padOut`): a routed Kitbash / Drum Kit pad leaves its
//! track entirely (no track fader, pan, fx or mute) and plays at its target —
//! master input, past the master chain ("post", into the limiter), or a bus.
//! A route to a bus that doesn't exist leaves the pad on its track.

use std::sync::Arc;

use sf_render::{render_project_with_bank, Fixture};

fn fixture() -> Fixture {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-kitbash.json"),
    )
    .unwrap();
    serde_json::from_str(&json).unwrap()
}

fn bank(sr: f32) -> sf_engine::SampleBank {
    let mut bank = sf_engine::SampleBank::new();
    let tone: Vec<f32> = (0..(sr as usize / 2))
        .map(|i| (std::f32::consts::TAU * 110.0 * i as f32 / sr).sin() * 0.5)
        .collect();
    for id in ["kb-missing-a", "kb-missing-b"] {
        bank.insert(id.to_string(), Arc::new(sf_dsp::sample::SampleBuf { sample_rate: sr, l: tone.clone(), r: vec![] }));
    }
    bank
}

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

/// Every pad the fixture can play, routed to `to`.
fn route_all(p: &mut sf_project::project::ProjectJSON, to: &str) {
    p.tracks[0].pad_out = Some((0..16).map(|i| (i.to_string(), to.to_string())).collect());
}

fn add_bus(p: &mut sf_project::project::ProjectJSON, gain_db: f64, mute: bool) {
    let bus: sf_project::project::TrackJSON = serde_json::from_value(serde_json::json!({
        "id": "bus1", "name": "Bus", "color": 0, "kind": "bus",
        "inst": { "type": "audiobus", "params": {} }, "fx": [],
        "gain": gain_db, "pan": 0, "mute": mute, "solo": false, "output": "master"
    }))
    .unwrap();
    p.tracks.push(bus);
}

#[test]
fn routed_pads_leave_the_track_and_play_at_their_target() {
    let fx = fixture();
    let sr = 48_000.0f32;
    let bank = bank(sr);
    let render = |p: &sf_project::project::ProjectJSON| {
        let (l, r) = render_project_with_bank(p, &fx.scope, sr, &bank).unwrap();
        assert!(l.iter().chain(r.iter()).all(|s| s.is_finite()));
        rms(&l) + rms(&r)
    };
    let base = render(&fx.project);
    assert!(base > 1e-3, "fixture sounds: {base}");

    // muted track, nothing routed → silent
    let mut p = fx.project.clone();
    p.tracks[0].mute = true;
    assert!(render(&p) < 1e-7);

    // muted, fader at −60 dB, pads → master: they left the track, so they
    // sound exactly as the unrouted, unmuted track at 0 dB (no fx, centred pan)
    p.tracks[0].gain = -60.0;
    route_all(&mut p, "master");
    let to_master = render(&p);
    assert!((to_master - base).abs() < 0.02 * base, "→ master {to_master} vs track {base}");

    // master volume −40 dB: pads on master follow it; "post" skips it
    p.meta.master_gain = Some(-40.0);
    let quiet = render(&p);
    route_all(&mut p, "post");
    let post = render(&p);
    assert!(quiet < 0.05 * base, "master gain applies to → master pads: {quiet}");
    assert!((post - base).abs() < 0.02 * base, "post skips the master gain: {post} vs {base}");
    p.meta.master_gain = None;

    // → a bus: the bus fader applies; a muted bus silences them
    add_bus(&mut p, -12.0, false);
    route_all(&mut p, "bus1");
    let via_bus = render(&p);
    let want = base * 10f32.powf(-12.0 / 20.0);
    assert!((via_bus - want).abs() < 0.03 * base, "→ bus at −12 dB: {via_bus}, want {want}");
    p.tracks[1].mute = true;
    assert!(render(&p) < 1e-7, "a muted bus silences its routed pads");

    // a route to a bus that doesn't exist stays on the (muted) track
    let mut q = fx.project.clone();
    q.tracks[0].mute = true;
    route_all(&mut q, "no-such-bus");
    assert!(render(&q) < 1e-7);
}

#[test]
fn drum_kit_pads_route_too() {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-drum.json"),
    )
    .unwrap();
    let fx: Fixture = serde_json::from_str(&json).unwrap();
    let sr = 48_000.0f32;
    let render = |p: &sf_project::project::ProjectJSON| {
        let (l, r) = render_project_with_bank(p, &fx.scope, sr, &sf_engine::SampleBank::new()).unwrap();
        rms(&l) + rms(&r)
    };
    let i = fx.project.tracks.iter().position(|t| t.inst.r#type == "drum").unwrap();
    let base = render(&fx.project);
    let mut p = fx.project.clone();
    p.tracks[i].mute = true;
    let muted = render(&p);
    p.tracks[i].pad_out = Some((0..8).map(|k| (k.to_string(), "post".to_string())).collect());
    let routed = render(&p);
    assert!(base > 1e-3 && muted < 0.01 * base, "base {base}, muted {muted}");
    assert!(routed > 0.5 * base, "routed pads play with the track muted: {routed} vs {base}");
}

#[test]
fn a_track_plays_into_its_chosen_output() {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/inst-drum.json"),
    )
    .unwrap();
    let fx: Fixture = serde_json::from_str(&json).unwrap();
    let render = |p: &sf_project::project::ProjectJSON| {
        let (l, r) = render_project_with_bank(p, &fx.scope, 48_000.0, &sf_engine::SampleBank::new()).unwrap();
        rms(&l) + rms(&r)
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.03 * b;
    let db = |x: f32| 10f32.powf(x / 20.0);
    let mut p = fx.project.clone();
    // quiet, so the limiter stays out of the comparison
    p.tracks[0].gain = -12.0;
    let base = render(&p);
    assert!(base > 1e-4);

    // a bus: its fader applies, and the track no longer reaches master itself
    add_bus(&mut p, -12.0, false);
    p.tracks[0].output = Some("bus1".into());
    let v = render(&p);
    assert!(near(v, base * db(-12.0)), "bus at −12 dB: {v} vs {base}");
    p.tracks[1].mute = true;
    assert!(render(&p) < 1e-7, "muted bus silences the track");
    p.tracks[1].mute = false;

    // solo the track: its bus must not be muted. Solo the bus: its feeder plays
    p.tracks[0].solo = true;
    assert!(near(render(&p), v), "soloed track is heard through its bus");
    p.tracks[0].solo = false;
    p.tracks[1].solo = true;
    assert!(near(render(&p), v), "soloed bus keeps what feeds it");
    p.tracks[0].output = Some("master".into());
    assert!(render(&p) < 1e-7, "a track that doesn't feed the soloed bus is muted");
    p.tracks[1].solo = false;

    // post-master skips the master volume; master follows it
    p.meta.master_gain = Some(-24.0);
    assert!(near(render(&p), base * db(-24.0)), "→ master follows the master volume");
    p.tracks[0].output = Some("post".into());
    assert!(near(render(&p), base), "→ post skips it");
    // a bus can go post-master too
    p.tracks[0].output = Some("bus1".into());
    p.tracks[1].output = Some("post".into());
    assert!(near(render(&p), v), "bus → post skips it");
    // an unknown bus falls back to master
    p.tracks[0].output = Some("gone".into());
    assert!(near(render(&p), base * db(-24.0)));
}

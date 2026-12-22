//! Grab on the native engine: the rings record what the engine plays (track
//! post-fader + master post-limiter), carry the transport position for bar
//! grabs, and keep their history across a project re-push (the desktop
//! rebuilds the graph on most edits).

use sf_engine::{Cmd, PreviewClip, GRAB_MASTER};
use sf_render::{prepare_engine, with_defaults, Fixture};

fn fixture() -> Fixture {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/projects/smoke-mono.json"),
    )
    .unwrap();
    serde_json::from_str(&json).unwrap()
}

fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0.0f32, |m, x| m.max(x.abs()))
}

#[test]
fn rings_capture_track_and_master_and_survive_reload() {
    let fx = fixture();
    let sr = 48_000.0f32;
    let bank = sf_engine::SampleBank::new();
    let (mut engine, _) = prepare_engine(&fx.project, &fx.scope, sr, &bank).unwrap();
    let tid = fx.project.tracks[0].id.clone().unwrap();
    let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    let mut out_peak = 0.0f32;
    for _ in 0..(sr as usize * 2 / 512) {
        engine.process(&mut l, &mut r);
        out_peak = out_peak.max(peak(&l));
    }
    let m = engine.grab(GRAB_MASTER).expect("master ring");
    let t = engine.grab(&tid).expect("track ring");
    assert!(out_peak > 0.01, "fixture renders sound");
    assert!((peak(&m.l) - out_peak).abs() < 1e-6, "master ring = output: {} vs {}", peak(&m.l), out_peak);
    assert!(peak(&t.l) > 0.01, "track ring has audio");
    assert_eq!(m.l.len(), (sr as usize * 2 / 512) * 512);
    // transport position of the last frame: 2 s @ the fixture bpm (+/- a block)
    let bpm = fx.project.meta.bpm;
    let frames = (sr as usize * 2 / 512 * 512) as f64;
    let want = frames / sr as f64 * bpm / 60.0 * 96.0;
    let got = m.end_ticks.expect("playing");
    assert!((got - want).abs() < 1e-6, "end ticks {got} vs {want}");

    // re-push the project (as the desktop does on an edit): same ring
    let before = t.l.len();
    engine.load_project_with_bank(&with_defaults(&fx.project), &bank);
    for _ in 0..4 {
        engine.process(&mut l, &mut r);
    }
    let t2 = engine.grab(&tid).unwrap();
    assert_eq!(t2.l.len(), before + 4 * 512, "history kept across the rebuild");

    // a track removed from the project loses its ring; the master stays
    let mut p2 = with_defaults(&fx.project);
    p2.tracks.clear();
    engine.load_project_with_bank(&p2, &bank);
    engine.process(&mut l, &mut r);
    assert!(engine.grab(&tid).is_none());
    assert!(engine.grab(GRAB_MASTER).is_some());

    // stopped transport → no tick position
    engine.push_cmd(Cmd::TransportStop);
    engine.process(&mut l, &mut r);
    assert!(engine.grab(GRAB_MASTER).unwrap().end_ticks.is_none());
}

#[test]
fn preview_plays_after_the_master_chain_and_is_not_grabbed() {
    let fx = fixture();
    let sr = 48_000.0f32;
    let bank = sf_engine::SampleBank::new();
    let mut p = with_defaults(&fx.project);
    p.tracks.clear(); // silent project: anything in the output is the preview
    let mut engine = sf_engine::Engine::new(sr);
    engine.load_project_with_bank(&p, &bank);
    // a 24 kHz clip: 0.5 at every sample, 100 ms long
    let clip: Vec<f32> = vec![0.5; 2400];
    engine.play_preview(PreviewClip::new(clip.clone(), clip, 24_000.0, sr));
    let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    engine.process(&mut l, &mut r);
    // previews play at PREVIEW_GAIN (−6 dB)
    let want = 0.5 * sf_engine::PREVIEW_GAIN;
    assert!((l[10] - want).abs() < 1e-6 && (r[10] - want).abs() < 1e-6, "preview audible: {}", l[10]);
    assert!(peak(&engine.grab(GRAB_MASTER).unwrap().l) < 1e-9, "preview must not be grabbed");
    // 2400 frames @24k = 4800 output frames: finished after ~10 blocks
    for _ in 0..12 {
        engine.process(&mut l, &mut r);
    }
    assert!(peak(&l) < 1e-9, "preview ended");
}

#[test]
fn a_loud_preview_over_a_loud_song_never_clips() {
    // the preview sums AFTER the master limiter: the safety limiter must
    // keep the output under 0 dBFS, and stay out of the way when quiet
    let fx = fixture();
    let sr = 48_000.0f32;
    let bank = sf_engine::SampleBank::new();
    let (mut engine, _) = prepare_engine(&fx.project, &fx.scope, sr, &bank).unwrap();
    let full: Vec<f32> = (0..(sr as usize)).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect();
    engine.play_preview(PreviewClip::new(full.clone(), full, sr, sr));
    let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
    let mut pk = 0.0f32;
    for _ in 0..60 {
        engine.process(&mut l, &mut r);
        pk = pk.max(peak(&l)).max(peak(&r));
    }
    assert!(pk < 1.0, "output must stay under 0 dBFS: {pk}");
    assert_eq!(sf_engine::safety_limit(0.5), 0.5, "transparent below the knee");
    assert!(sf_engine::safety_limit(10.0) < 0.99 + 1e-6);
}

#[test]
fn preview_modes_layer_restart_and_stop() {
    use sf_engine::{Engine, PreviewMode, PREVIEW_GAIN, PREVIEW_VOICES};
    let sr = 48_000.0f32;
    let bank = sf_engine::SampleBank::new();
    let mut p = with_defaults(&fixture().project);
    p.tracks.clear();
    let mut eng = Engine::new(sr);
    eng.load_project_with_bank(&p, &bank);
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    let dc = |v: f32| vec![v; 48_000];
    let clip = |v: f32, mode, key| PreviewClip::with_mode(dc(v), dc(v), sr, sr, mode, key);
    let mut run = |eng: &mut Engine| { eng.process(&mut l, &mut r); l[32] };

    // Poly: two pads layer
    eng.play_preview(clip(0.2, PreviewMode::Poly, 1));
    eng.play_preview(clip(0.1, PreviewMode::Poly, 2));
    assert!((run(&mut eng) - 0.3 * PREVIEW_GAIN).abs() < 1e-6);
    // Restart: hitting pad 1 again cuts only pad 1's previous voice
    eng.play_preview(clip(0.2, PreviewMode::Restart, 1));
    assert!((run(&mut eng) - 0.3 * PREVIEW_GAIN).abs() < 1e-6, "pad 2 keeps ringing, pad 1 restarted once");
    // Poly on the same key overlaps instead
    eng.play_preview(clip(0.2, PreviewMode::Poly, 1));
    assert!((run(&mut eng) - 0.5 * PREVIEW_GAIN).abs() < 1e-6);
    // Exclusive (a mouse audition) replaces everything
    eng.play_preview(clip(0.05, PreviewMode::Exclusive, 0));
    assert!((run(&mut eng) - 0.05 * PREVIEW_GAIN).abs() < 1e-6);
    // an empty exclusive clip stops all
    eng.play_preview(PreviewClip::new(vec![], vec![], sr, sr));
    assert!(run(&mut eng).abs() < 1e-9);
    // more voices than PREVIEW_VOICES: the oldest are stolen, the sum is capped
    for k in 0..(PREVIEW_VOICES as u32 + 4) {
        eng.play_preview(clip(0.01, PreviewMode::Poly, k));
    }
    assert!((run(&mut eng) - 0.01 * PREVIEW_VOICES as f32 * PREVIEW_GAIN).abs() < 1e-5);
}

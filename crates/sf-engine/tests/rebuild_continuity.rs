//! Rebuilding the graph while playing (any project edit on desktop re-pushes
//! the whole project) must not drop or cut notes: the new graph continues
//! the old one's playback, and unchanged instruments keep their voices.
//! Before this, every rebuild left a gap in which scheduled drum hits were
//! lost ("the drum machine misses triggers on complex tracks").

use sf_render::Fixture;

fn fixture(name: &str) -> Fixture {
    let json = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/projects/{name}.json")),
    )
    .unwrap();
    serde_json::from_str(&json).unwrap()
}

/// Play `secs`, calling `rebuild` every `every` blocks of 256 frames.
fn play(fx: &Fixture, secs: f32, every: Option<usize>, edit: impl Fn(usize) -> sf_project::project::ProjectJSON) -> Vec<f32> {
    let sr = 48_000.0f32;
    let bank = sf_engine::SampleBank::new();
    let (mut eng, _) = sf_render::prepare_engine(&fx.project, &fx.scope, sr, &bank).unwrap();
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let mut out = Vec::new();
    let blocks = (secs * sr / 256.0) as usize;
    for b in 0..blocks {
        if let Some(k) = every {
            if b > 0 && b % k == 0 {
                eng.load_project_with_bank(&edit(b), &bank);
            }
        }
        eng.process(&mut l, &mut r);
        out.extend_from_slice(&l);
    }
    out
}

/// Onsets: 10 ms windows whose peak jumps well above the previous window's.
fn onsets(x: &[f32]) -> usize {
    let w = 480;
    let peaks: Vec<f32> = x.chunks(w).map(|c| c.iter().fold(0.0f32, |m, s| m.max(s.abs()))).collect();
    peaks.windows(2).filter(|p| p[1] > 0.05 && p[1] > p[0] * 2.0).count()
}

#[test]
fn unchanged_rebuilds_mid_play_are_inaudible() {
    let fx = fixture("inst-drum");
    let p = sf_render::with_defaults(&fx.project);
    let base = play(&fx, 6.0, None, |_| p.clone());
    // a rebuild every ~107 ms, far more often than any real editing
    let rebuilt = play(&fx, 6.0, Some(20), |_| p.clone());
    let diff = base.iter().zip(&rebuilt).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(onsets(&base) >= 8, "fixture plays hits: {}", onsets(&base));
    assert!(diff < 1e-4, "rebuilding an unchanged project must not change the audio: max diff {diff}");
}

#[test]
fn edits_mid_play_keep_every_hit() {
    let fx = fixture("inst-drum");
    let p = sf_render::with_defaults(&fx.project);
    let i = p.tracks.iter().position(|t| t.inst.r#type == "drum").unwrap();
    let base = play(&fx, 6.0, None, |_| p.clone());
    // every rebuild changes the drum track (mute a different fx / nudge a
    // pad level) — the instrument is kept and its new values applied
    let rebuilt = play(&fx, 6.0, Some(20), |b| {
        let mut q = p.clone();
        q.tracks[i].inst.params.insert("p0_level".into(), -((b % 3) as f64) * 0.5);
        q
    });
    let (a, b) = (onsets(&base), onsets(&rebuilt));
    assert!(a >= 8 && b == a, "every hit still plays across edits: {b} of {a}");
}


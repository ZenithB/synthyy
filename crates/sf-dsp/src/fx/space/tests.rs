use super::*;

const SR: f32 = 44_100.0;

fn make(sets: &[(&str, f32)]) -> SpaceVerb {
    let mut v = SpaceVerb::new();
    v.prepare(SR);
    v.set_param("mix", 1.0);
    for (k, x) in sets {
        v.set_param(k, *x);
    }
    v.settle();
    v
}
fn run(v: &mut SpaceVerb, l: &mut [f32], r: &mut [f32]) {
    for (l, r) in l.chunks_mut(300).zip(r.chunks_mut(300)) {
        v.process(l, r);
    }
}
fn impulse(v: &mut SpaceVerb, secs: f32) -> [Vec<f32>; 2] {
    let n = (secs * SR) as usize;
    let mut o = [vec![0.0; n], vec![0.0; n]];
    o[0][0] = 1.0;
    o[1][0] = 1.0;
    let [l, r] = &mut o;
    run(v, l, r);
    o
}
fn energy(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum()
}
/// T20-based decay time of a band around `hz` (0 = broadband).
fn t60(x: &[f32], hz: f32) -> f32 {
    let mut y = x.to_vec();
    if hz > 0.0 {
        let g = libm::tanf(core::f32::consts::PI * hz / SR);
        for _ in 0..2 {
            let mut f = Svf::default();
            let mut h = Svf::default();
            for v in y.iter_mut() {
                *v = h.run(f.run(*v, g * 1.41).0, g / 1.41).1;
            }
        }
    }
    ir::measure(&SampleBuf { sample_rate: SR, l: y, r: vec![] })
}
fn noise(n: usize, a: f32) -> Vec<f32> {
    let mut r = ir::Rng(77);
    (0..n).map(|_| r.roll() * a).collect()
}

#[test]
fn decay_time_is_what_the_knob_says() {
    for mode in [ROOM, HALL, PLATE, CHAMBER, PLACE] {
        for t in [0.8, 2.5] {
            let mut v = make(&[("mode", mode as f32), ("size", t), ("damp", 0.0), ("mod", 0.0)]);
            let o = impulse(&mut v, t * 1.6 + 0.3);
            let got = t60(&o[0], 1000.0);
            assert!((got / t - 1.0).abs() < 0.25, "mode {mode}: wanted {t} s, got {got}");
        }
    }
}

#[test]
fn every_choice_sounds_and_levels_match() {
    let mut list = vec![(ROOM, "plate", 0), (HALL, "plate", 0), (NEBULA, "plate", 0)];
    list.extend((0..4).map(|i| (PLATE, "plate", i)));
    list.extend((0..3).map(|i| (CHAMBER, "chamber", i)));
    list.extend((0..9).map(|i| (PLACE, "place", i)));
    let mut worst = 0.0f32;
    for (mode, key, i) in list {
        let mut v = make(&[("mode", mode as f32), (key, i as f32)]);
        let n = SR as usize * 4;
        // pink, like music
        let mut z = [0.0; 3];
        let mut l: Vec<f32> = noise(n, 0.3).iter().map(|x| ir::pink(&mut z, *x) * 0.4).collect();
        let mut r = l.clone();
        r.rotate_left(71_234);
        // the lowest octave of a short clip is luck, not level
        let mut hp = [0.0f32; 2];
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            hp[0] += (*l - hp[0]) * 0.007;
            hp[1] += (*r - hp[1]) * 0.007;
            *l -= hp[0];
            *r -= hp[1];
        }
        let want = energy(&l[n / 2..]) * 0.15;
        run(&mut v, &mut l, &mut r);
        let db = 10.0 * libm::log10f(energy(&l[n / 2..]) / want);
        let peak = l.iter().chain(&r).fold(0.0f32, |a, x| a.max(x.abs()));
        println!("mode {mode} {key} {i}: {db:+.1} dB re target, peak {peak:.2}");
        worst = worst.max(db.abs());
        assert!(peak < 2.0);
    }
    assert!(worst < 4.0, "{worst} dB off");
}

#[test]
fn damping_types_act_where_they_say() {
    // (type, band that must shorten, band that must not)
    let cases = [(0, 9000.0, 300.0), (1, 9000.0, 300.0), (2, 9000.0, 80.0), (4, 80.0, 6000.0), (5, 9000.0, 1000.0), (6, 1200.0, 12000.0), (7, 200.0, 12000.0)];
    for mode in [ROOM, PLATE] {
        for (ty, hit, keep) in cases {
            let f = |a: f32| {
                let mut v = make(&[("mode", mode as f32), ("size", 2.0), ("mod", 0.0), ("dampType", ty as f32), ("damp", a), ("dampHz", if ty == 4 { 400.0 } else { 4000.0 })]);
                impulse(&mut v, 3.0)[0].clone()
            };
            let (dry, wet) = (f(0.0), f(1.0));
            let (h, k) = (t60(&wet, hit) / t60(&dry, hit), t60(&wet, keep) / t60(&dry, keep));
            println!("mode {mode} type {ty}: {hit} Hz x{h:.2}, {keep} Hz x{k:.2}");
            assert!(h < 0.8 && h < k * 0.85, "mode {mode} type {ty}: {hit} Hz x{h}, {keep} Hz x{k}");
        }
    }
}

#[test]
fn predelay_is_exact_and_dry_is_untouched() {
    for mode in [PLATE, HALL] {
        for pre in [0.0005f32, 0.05, 0.5] {
            let mut v = make(&[("mode", mode as f32), ("pre", pre), ("verb", 0.0)]);
            let o = impulse(&mut v, 1.0);
            let at = o[0].iter().position(|x| x.abs() > 0.3).unwrap() as f32 / SR;
            assert!((at - pre.max(HB as f32 / SR)).abs() < 0.0001, "{pre} -> {at}");
        }
    }
    let mut v = make(&[("mode", HALL as f32), ("mix", 0.0)]);
    let o = impulse(&mut v, 0.2);
    assert_eq!(o[0][0], 1.0);
    assert!(o[0][1..].iter().all(|x| *x == 0.0));
}

#[test]
fn synced_feedback_repeats_hold_their_level() {
    let mut v = make(&[("mode", PLATE as f32), ("preSync", 7.0), ("preFb", 1.0), ("verb", 0.0)]);
    v.tick(0.0, true, 120.0); // 1/8 = 0.25 s
    let n = (SR * 5.2) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    v.process(&mut l[..4000], &mut r[..4000]); // tempo glide settles
    let mut v = make(&[("mode", PLATE as f32), ("pre", 0.25), ("preFb", 1.0), ("verb", 0.0)]);
    l.fill(0.0);
    r.fill(0.0);
    l[0] = 0.5;
    run(&mut v, &mut l, &mut r);
    let d = (0.25 * SR).round() as usize;
    for k in [1usize, 5, 20] {
        assert!((l[k * d] - 0.5).abs() < 0.01, "repeat {k}: {}", l[k * d]);
    }
}

#[test]
fn freeze_holds_for_a_minute_and_lets_go() {
    for mode in [ROOM, HALL] {
        for dens in [0.0, 1.0] {
            let mut v = make(&[("mode", mode as f32), ("size", 2.0), ("dens", dens)]);
            let n = SR as usize;
            let (mut l, mut r) = (noise(n, 0.3), noise(n, 0.3));
            run(&mut v, &mut l, &mut r);
            v.set_param("freeze", 1.0);
            let mut lev = vec![];
            for _ in 0..60 {
                let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
                run(&mut v, &mut l, &mut r);
                lev.push(energy(&l) + energy(&r));
            }
            let db = 10.0 * libm::log10f(lev[59] / lev[2]);
            assert!(db.abs() < 1.0, "mode {mode} dens {dens}: drifted {db} dB");
            v.set_param("freeze", 0.0);
            let (mut l, mut r) = (vec![0.0; 6 * n], vec![0.0; 6 * n]);
            run(&mut v, &mut l, &mut r);
            assert!(energy(&l[5 * n..]) < lev[59] * 1e-4);
        }
    }
}

#[test]
fn extremes_stay_bounded_while_everything_moves() {
    let mut r0 = ir::Rng(5);
    for mode in 1..=6 {
        let mut v = make(&[("mode", mode as f32), ("preFb", 1.0), ("size", 10.0)]);
        for step in 0..60 {
            let k = 2 + ((r0.roll().abs() * 29.99) as usize) + 1;
            let (key, lo, hi, _) = PARAMS[k.min(31)];
            if key != "mode" {
                let u = [0.0, 1.0, r0.roll().abs()][step % 3];
                v.set_param(key, lo + (hi - lo) * u);
            }
            let (mut l, mut r) = (noise(4000, 0.9), noise(4000, 0.9));
            run(&mut v, &mut l, &mut r);
            let pk = l.iter().chain(&r).fold(0.0f32, |a, x| if x.is_finite() { a.max(x.abs()) } else { f32::MAX });
            assert!(pk < 12.0, "mode {mode} step {step} {key}: peak {pk}");
        }
    }
}

#[test]
fn a_loaded_impulse_is_reproduced() {
    // three clean spikes, at another sample rate
    let mut f = vec![0.0f32; 48_000];
    for (t, a) in [(480, 1.0), (4800, 0.5), (24_000, 0.25)] {
        f[t] = a;
    }
    let mut v = SpaceVerb::new();
    v.prepare(SR);
    for (k, x) in [("mode", 7.0), ("mix", 1.0), ("damp", 0.0), ("mod", 0.0), ("pre", 0.0005)] {
        v.set_param(k, x);
    }
    v.set_sample(Some(Arc::new(SampleBuf { sample_rate: 48_000.0, l: f, r: vec![] })));
    v.settle();
    let o = impulse(&mut v, 1.2);
    let near = |t: f32| {
        let i = (t * SR) as usize + HB;
        o[0][i - 4..i + 8].iter().sum::<f32>()
    };
    let a = near(0.01);
    assert!(a > 0.05);
    assert!((near(0.1) / a - 0.5).abs() < 0.03, "{}", near(0.1) / a);
    assert!((near(0.5) / a - 0.25).abs() < 0.03, "{}", near(0.5) / a);
    // reversed: the quiet one comes first
    v.set_param("rev", 1.0);
    v.settle();
    let o = impulse(&mut v, 1.2);
    let (e, l) = (energy(&o[0][..(SR * 0.7) as usize]), energy(&o[0][(SR * 0.85) as usize..]));
    assert!(l > e * 2.0, "reverse: {e} then {l}");
    // no file loaded: silence, not noise
    v.set_sample(None);
    v.settle();
    assert!(energy(&impulse(&mut v, 0.5)[0]) < 1e-9);
}

#[test]
fn moving_the_decay_does_not_click() {
    let mut v = make(&[("mode", PLATE as f32), ("mod", 0.0)]);
    let n = SR as usize * 3;
    let tone = |i: usize| libm::sinf(core::f32::consts::TAU * 220.0 * i as f32 / SR) * 0.5;
    let mut l: Vec<f32> = (0..n).map(tone).collect();
    let mut r = l.clone();
    let mut at = 0;
    while at < n {
        if at > n / 3 {
            v.set_param("size", 1.0 + 3.0 * (at as f32 / n as f32));
        }
        let e = (at + 512).min(n);
        v.process(&mut l[at..e], &mut r[at..e]);
        at = e;
    }
    let jump = |x: &[f32]| x.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f32::max);
    let (still, moving) = (jump(&l[n / 6..n / 3]), jump(&l[n / 3..]));
    assert!(moving < still * 2.5, "steps of {moving} against {still}");
}

#[test]
fn block_size_does_not_matter() {
    let go = |bs: usize| {
        let mut v = make(&[("mode", CHAMBER as f32), ("preFb", 0.4)]);
        let (mut l, mut r) = (noise(20_000, 0.3), noise(20_000, 0.3));
        for (l, r) in l.chunks_mut(bs).zip(r.chunks_mut(bs)) {
            v.process(l, r);
        }
        l
    };
    assert_eq!(go(37), go(512));
}

#[test]
#[ignore = "speed report: cargo test --release -- --ignored --nocapture speed"]
fn speed() {
    for sr in [44_100.0f32, 88_200.0] {
        for (name, mode, size) in [("Room", ROOM, 2.0), ("Hall", HALL, 5.0), ("Plate", PLATE, 2.0), ("Cathedral", PLACE, 10.0)] {
            let mut v = SpaceVerb::new();
            v.prepare(sr);
            v.set_param("mode", mode as f32);
            v.set_param("size", size);
            v.set_param("place", 3.0);
            let t = std::time::Instant::now();
            v.settle();
            let build = t.elapsed();
            let n = sr as usize * 5;
            let (mut l, mut r) = (noise(n, 0.3), noise(n, 0.3));
            let mut worst = std::time::Duration::ZERO;
            let t = std::time::Instant::now();
            for (i, (l, r)) in l.chunks_mut(128).zip(r.chunks_mut(128)).enumerate() {
                if i == 400 {
                    v.set_param("size", size * 0.9); // rebuild while playing
                }
                let t = std::time::Instant::now();
                v.process(l, r);
                worst = worst.max(t.elapsed());
            }
            let load = t.elapsed().as_secs_f32() / 5.0 * 100.0;
            println!("{sr} {name}: build {build:?}, load {load:.1}%, worst block {worst:?} of {:.0} us", 128e6 / sr);
        }
    }
}

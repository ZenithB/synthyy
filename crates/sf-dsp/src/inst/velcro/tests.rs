use super::*;
use std::f32::consts::TAU;

const SR: f32 = 48000.0;
fn synth(ps: &[(&str, f32)]) -> VelcroInst {
    let mut s = VelcroInst::new();
    for (k, v) in ps {
        assert!(index(k).is_some(), "{k}");
        s.set_param(k, *v);
    }
    s.prepare(SR);
    s
}
fn run(s: &mut VelcroInst, n: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for (a, b) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        s.process(a, b);
    }
    for x in l.iter().chain(&r) {
        assert!(x.is_finite() && x.abs() < 8.0, "unbounded {x}");
    }
    (l, r)
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}
fn step_max(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}
/// Amplitude at one frequency (Hann window).
fn amp(x: &[f32], hz: f32) -> f32 {
    let n = x.len() as f64;
    let (mut a, mut b) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let w = 1.0 - (std::f64::consts::TAU * i as f64 / n).cos();
        let p = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
        a += *v as f64 * w * p.cos();
        b += *v as f64 * w * p.sin();
    }
    (2.0 * (a * a + b * b).sqrt() / n) as f32
}
/// Frequency of a clean tone near `hz`, from the phase advance between halves.
fn freq(x: &[f32], hz: f32) -> f32 {
    let mut best = (0.0, hz);
    for i in -200..=200 {
        let f = hz * (1.0 + i as f32 * 2e-4);
        let a = amp(x, f);
        if a > best.0 {
            best = (a, f);
        }
    }
    best.1
}
fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}
fn sine_sample(hz: f32, sr: f32, sec: f32) -> Arc<SampleBuf> {
    let n = (sr * sec) as usize;
    Arc::new(SampleBuf { sample_rate: sr, l: (0..n).map(|i| 0.8 * (TAU * hz * i as f32 / sr).sin()).collect(), r: vec![] })
}
fn steps(key: &str) -> usize {
    PARAMS[index(key).unwrap()].max as usize + 1
}
fn dst(key: &str) -> f32 {
    index(key).unwrap() as f32
}

#[test]
fn default_note_is_clean_and_ends() {
    let mut s = synth(&[]);
    s.trigger(60, 0.3, 0.8);
    let (l, r) = run(&mut s, 14400);
    let p = peak(&l);
    assert!((-14.0..-10.0).contains(&(20.0 * p.log10())), "{p}");
    assert_eq!(l, r);
    assert!(cents(freq(&l[2000..14000], 261.63), 261.626).abs() < 1.0);
    // sine: no steps, no DC
    assert!(step_max(&l) < p * TAU * 262.0 / SR * 1.5);
    let (l, _) = run(&mut s, 9600);
    assert_eq!(peak(&l[4800..]), 0.0);
    // manual note, prepare first, awkward block sizes
    let mut s = VelcroInst::new();
    s.prepare(SR);
    s.set_param("a_wt", 3.0);
    s.note_on(48, 1.0);
    let mut e = 0.0;
    for n in [1, 7, 33, 64, 127, 128, 5] {
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        s.process(&mut l, &mut r);
        e += rms(&l);
    }
    assert!(e > 0.05 && s.c.osc[0].have == 3);
    s.note_off(48);
    run(&mut s, 4800);
    let mut m = vec![0.0; 1024];
    assert!(s.monitor_into(&mut m) && m[0] == 0.0);
}

#[test]
fn process_is_additive_and_deterministic() {
    let go = || {
        let mut s = synth(&[("a_uni", 5.0), ("n_on", 1.0)]);
        s.note_on(50, 0.7);
        let (mut l, mut r) = (vec![0.5; 128], vec![0.5; 128]);
        s.process(&mut l, &mut r);
        s.reset();
        l
    };
    let a = go();
    assert_eq!(a, go());
    assert!((a[0] - 0.5).abs() < 0.05);
}

#[test]
fn high_saw_does_not_alias() {
    // Basic Shapes at two thirds is a saw
    for (note, hz) in [(96u8, 2093.0f32), (90, 1479.98), (103, 3135.96)] {
        let mut s = synth(&[("a_pos", 0.667)]);
        s.note_on(note, 1.0);
        run(&mut s, 4800);
        let (l, _) = run(&mut s, 24000);
        let f = freq(&l, hz);
        let mut x = l.clone();
        let mut total = 0.0;
        // subtract every harmonic by least squares on sin/cos
        for h in 1..12 {
            let w = std::f64::consts::TAU * (f * h as f32) as f64 / SR as f64;
            if f * h as f32 >= SR / 2.0 {
                break;
            }
            total += amp(&l, f * h as f32).powi(2) / 2.0;
            // refine over small detunes to remove the estimation error of f
            for _ in 0..2 {
                let (mut a, mut b) = (0.0f64, 0.0f64);
                for (i, v) in x.iter().enumerate() {
                    a += *v as f64 * (w * i as f64).cos();
                    b += *v as f64 * (w * i as f64).sin();
                }
                let k = 2.0 / x.len() as f64;
                for (i, v) in x.iter_mut().enumerate() {
                    *v -= ((a * (w * i as f64).cos() + b * (w * i as f64).sin()) * k) as f32;
                }
            }
        }
        // what folds back lands between harmonics: scan for it
        let mut worst = 0.0f32;
        let mut q = 100.0;
        while q < 20000.0 {
            let d = (q / f - (q / f).round()).abs() * f;
            if d > 60.0 {
                worst = worst.max(amp(&l[..6000], q));
            }
            q += 40.0;
        }
        let db = 20.0 * (worst / total.sqrt()).log10();
        assert!(db < -50.0, "{note}: {db} dB");
    }
}

#[test]
fn sampler_pitch_and_loops() {
    for ty in [1.0, 2.0] {
        let mut s = synth(&[("a_type", ty), ("a_root", 69.0)]);
        s.set_data("ms0", "0,69,0,127,0,127");
        s.set_sample(0, Some(sine_sample(440.0, 44100.0, 1.0)));
        s.note_on(76, 1.0);
        let (l, _) = run(&mut s, 24000);
        assert!(cents(freq(&l[2000..22000], 659.26), 659.255).abs() < 1.5);
    }
    for mode in 0..steps("a_loop") {
        for scan in [1.0, -1.5] {
            let mut s = synth(&[("a_type", 1.0), ("a_loop", mode as f32), ("a_scan", scan), ("a_ls", 0.3), ("a_le", 0.6), ("a_uni", 3.0)]);
            s.set_sample(0, Some(sine_sample(262.0, 48000.0, 0.2)));
            s.note_on(60, 1.0);
            let (l, _) = run(&mut s, 24000);
            assert!(rms(&l[..4000]) > 0.02, "loop {mode}");
            assert_eq!(rms(&l[20000..]) > 0.02, mode != 0, "loop {mode} scan {scan}");
        }
    }
    // zones pick different samples; a gap is silent
    let mut s = synth(&[("a_type", 2.0)]);
    s.set_data("ms0", "0,60,0,59,0,127;1,60,60,80,0,127");
    s.set_sample(0, Some(sine_sample(262.0, SR, 0.5)));
    s.set_sample(1, Some(sine_sample(524.0, SR, 0.5)));
    s.note_on(60, 1.0);
    let (l, _) = run(&mut s, 9600);
    assert!(amp(&l, 524.0) > 10.0 * amp(&l, 262.0));
    s.reset();
    run(&mut s, 1000);
    s.note_on(90, 1.0);
    assert!(rms(&run(&mut s, 2000).0) < 1e-6);
}

#[test]
fn warps_leave_no_dc() {
    for w in [5.0, 27.0, 28.0, 22.0] {
        let mut s = synth(&[("a_w1", w), ("a_w1a", 0.7), ("a_w1v", 0.6)]);
        s.note_on(60, 1.0);
        run(&mut s, 24000);
        let (l, _) = run(&mut s, 24000);
        assert!(l.iter().sum::<f32>().abs() / 24000.0 < 0.01, "warp {w}");
    }
}

#[test]
fn granular_and_spectral() {
    for ty in [3.0, 4.0] {
        for extra in [&[][..], &[("a_uni", 4.0), ("a_grt", 5.0), ("a_grv", 0.5), ("a_sblr", 0.7), ("a_scan", -2.0), ("a_gden", 200.0), ("a_glen", 0.4)][..]] {
            let mut ps = vec![("a_type", ty), ("a_root", 69.0), ("a_grp", 0.2)];
            ps.extend_from_slice(extra);
            let mut s = synth(&ps);
            s.set_sample(0, Some(sine_sample(440.0, 44100.0, 1.0)));
            s.note_on(76, 1.0);
            let (l, _) = run(&mut s, 24000);
            assert!(rms(&l[4000..]) > 0.02, "type {ty}: {}", rms(&l));
            if extra.is_empty() {
                assert!(cents(freq(&l[4000..24000], 659.26), 659.255).abs() < 8.0, "type {ty} {}", freq(&l[4000..], 659.26));
            }
        }
    }
    // spectral shift and cut
    let mut s = synth(&[("a_type", 4.0), ("a_root", 69.0), ("a_sshf", 12.0)]);
    s.set_sample(0, Some(sine_sample(440.0, SR, 1.0)));
    s.note_on(69, 1.0);
    let (l, _) = run(&mut s, 12000);
    let a = amp(&l[2000..], 880.0);
    assert!(a > 0.08 && a > 20.0 * amp(&l[2000..], 440.0), "{a}");
    s.set_param("a_shi", 0.3);
    run(&mut s, 4096);
    assert!(rms(&run(&mut s, 8000).0) < 0.01);
}

#[test]
fn every_wavetable() {
    let mut s = synth(&[("a_uni", 3.0), ("a_uwt", 0.5)]);
    s.note_on(45, 1.0);
    for w in 0..steps("a_wt") - 1 {
        s.set_param("a_wt", w as f32);
        // builds in the background, then swaps
        let mut n = 0;
        while !s.c.osc[0].settled(w as i32) {
            run(&mut s, 128);
            n += 1;
            assert!(n < 60, "table {w}");
        }
        for pos in [0.0, 0.37, 1.0] {
            s.set_param("a_pos", pos);
            let (l, _) = run(&mut s, 512);
            assert!(rms(&l) > 0.015, "table {w} pos {pos}: {}", rms(&l));
        }
    }
}

#[test]
fn custom_wavetable() {
    // two cycles: a sine, then its octave; resampled length is fractional
    let sr = 48000.0;
    let cyc = 2048.0 * sr / 44100.0;
    let n = (2.0f32 * cyc).round() as usize;
    let buf = |i: usize| {
        let p = i as f32 / cyc;
        if p < 1.0 {
            (TAU * p).sin()
        } else {
            (2.0 * TAU * p).sin()
        }
    };
    let smp = Arc::new(SampleBuf { sample_rate: sr, l: (0..n).map(buf).collect(), r: vec![] });
    for wtn in ["2", ""] {
        let mut s = synth(&[("a_wt", tables::WT_COUNT as f32), ("a_pos", 1.0)]);
        s.set_sample(0, Some(smp.clone()));
        s.set_data("wtn0", wtn);
        assert_eq!(s.c.osc[0].tabs[s.c.osc[0].cur].frames, 2);
        s.note_on(69, 1.0);
        let (l, _) = run(&mut s, 9600);
        assert!(amp(&l, 880.0) > 0.1 && amp(&l, 440.0) < 0.002, "{} {}", amp(&l, 880.0), amp(&l, 440.0));
        // live switch away and back
        s.set_param("a_wt", 0.0);
        run(&mut s, 128 * 40);
        s.set_param("a_wt", tables::WT_COUNT as f32);
        run(&mut s, 128 * 4);
        assert!(amp(&run(&mut s, 9600).0, 880.0) > 0.1);
    }
}

#[test]
fn live_table_change_has_no_click() {
    let mut s = synth(&[]);
    s.note_on(48, 1.0);
    let base = step_max(&run(&mut s, 4800).0);
    s.set_param("a_wt", 12.0); // starts as a sine as well
    let (l, _) = run(&mut s, 9600);
    assert!(s.c.osc[0].settled(12));
    assert!(step_max(&l) < base * 3.0);
}

#[test]
fn every_warp() {
    for w in 0..steps("a_w1") {
        for (second, v) in [(false, 0.0), (true, 0.8)] {
            let k: [&str; 3] = if second { ["a_w2", "a_w2a", "a_w2v"] } else { ["a_w1", "a_w1a", "a_w1v"] };
            let mut s = synth(&[(k[0], w as f32), (k[1], 0.6), (k[2], v), ("a_pos", 0.5), ("b_on", 1.0), ("c_on", 1.0), ("b_rt", 7.0), ("c_rt", 7.0)]);
            for (k, v) in [("n_on", 1.0), ("n_rt", 7.0), ("s_on", 1.0), ("s_rt", 7.0), ("f1_on", 1.0), ("f2_on", 1.0), ("a_uni", 3.0), ("a_uw1", 0.4), ("a_uw2", 0.4), ("a_w1k", (w % 3) as f32)] {
                s.set_param(k, v);
            }
            s.note_on(48, 1.0);
            let (l, _) = run(&mut s, 2400);
            assert!(rms(&l) > 0.002, "warp {w}: {}", rms(&l));
        }
    }
    // a feedback loop A ← B ← A
    let mut s = synth(&[("a_w1", 34.0), ("a_w1a", 0.4), ("b_on", 1.0), ("b_w1", 40.0), ("b_w1a", 0.5)]);
    s.note_on(48, 1.0);
    assert!(rms(&run(&mut s, 4800).0) > 0.01);
}

#[test]
fn fm_makes_sidebands_and_keeps_pitch() {
    let mut s = synth(&[("b_on", 1.0), ("b_rt", 7.0), ("b_semi", 7.0), ("a_w1", 34.0), ("a_w1a", 0.2)]);
    s.note_on(57, 1.0);
    let (l, _) = run(&mut s, 24000);
    let (a, side) = (amp(&l, 220.0), amp(&l, 220.0 + 329.63));
    assert!(a > 0.05 && side > 0.02, "{a} {side}");
}

#[test]
fn every_filter() {
    let mut s = synth(&[("a_pos", 0.667), ("f1_on", 1.0), ("f1_cut", 900.0)]);
    s.note_on(40, 1.0);
    let mut m = vec![0.0; 1024];
    for f in 0..filter::FILTER_COUNT {
        s.set_param("f1_type", f as f32);
        for (res, var, drv, cut) in [(0.1, 0.5, 0.0, 700.0), (1.0, 1.0, 1.0, 3000.0), (1.0, 0.0, 0.3, 60.0), (0.7, 0.3, 0.5, 20000.0)] {
            for (k, v) in [("f1_res", res), ("f1_var", var), ("f1_drv", drv), ("f1_cut", cut)] {
                s.set_param(k, v);
            }
            let (l, _) = run(&mut s, 1024);
            if cut == 700.0 {
                assert!(rms(&l) > 0.003, "filter {f}: {}", rms(&l));
            }
        }
        s.set_param("f1_cut", 700.0);
        s.monitor(&mut m);
        assert!(m[448..576].iter().all(|x| x.is_finite()));
        assert!(m[448..576].iter().any(|x| *x > -40.0), "response {f}");
    }
}

#[test]
fn filters_filter() {
    let resp = |ty: f32| {
        let mut s = synth(&[("f1_type", ty), ("f1_cut", 1000.0)]);
        s.note_on(60, 1.0);
        run(&mut s, 256);
        let mut m = vec![0.0; 1024];
        s.monitor(&mut m);
        // 100 Hz, 1 kHz, 10 kHz
        (m[448 + 30], m[448 + 72], m[448 + 114])
    };
    for (ty, slope) in [(0.0, 15.0), (3.0, 60.0), (4.0, 15.0), (5.0, 33.0), (7.0, 65.0), (72.0, 60.0)] {
        let (a, _, c) = resp(ty);
        assert!(a.abs() < 4.0 && c < -slope, "LP {ty}: {a} {c}");
    }
    let (a, _, c) = resp(11.0);
    assert!(a < -65.0 && c.abs() < 3.0, "HP {a} {c}");
    let (a, b, c) = resp(12.0);
    assert!(a < b - 12.0 && c < b - 12.0, "BP {a} {b} {c}");
    let (a, _, c) = resp(16.0);
    assert!(a.abs() < 3.0 && c.abs() < 3.0);
}

#[test]
fn every_effect() {
    let mut s = synth(&[("a_pos", 0.667)]);
    for x in 1..steps("x1_type") {
        for (band, p) in [(0.0, 0.5), (2.0, 1.0), (5.0, 0.0), (4.0, 0.9)] {
            s.reset();
            s.set_param("x1_type", x as f32);
            s.set_param("x1_band", band);
            for i in 1..=6 {
                s.set_param(&format!("x1_p{i}"), p);
            }
            if x == 9 {
                s.set_param("x1_p1", 0.2);
            }
            if x == 13 {
                s.set_param("x1_p3", 0.1);
                s.set_param("x1_p4", 0.2);
                run(&mut s, 24000); // impulse response builds in the background
            }
            s.trigger(48, 0.05, 1.0);
            let (l, r) = run(&mut s, 7200);
            assert!(rms(&l) + rms(&r) > 0.002, "fx {x} band {band}: {}", rms(&l));
        }
    }
    // every distortion, reverb, space, delay mode, shimmer at extremes
    for (x, n) in [(1, 11), (10, 4), (13, 8), (9, 3)] {
        for k in 0..n {
            s.reset();
            s.set_param("x1_type", x as f32);
            s.set_param("x1_band", 0.0);
            for i in 1..=6 {
                s.set_param(&format!("x1_p{i}"), 0.5);
            }
            s.set_param(if x == 9 { "x1_p3" } else { "x1_p1" }, k as f32 / (n - 1) as f32);
            s.set_param("x1_p2", 1.0);
            if x == 13 {
                run(&mut s, 24000);
            }
            s.trigger(48, 0.05, 1.0);
            let (l, _) = run(&mut s, 24000);
            assert!(rms(&l) > 0.002, "fx {x}/{k}: {}", rms(&l));
        }
    }
}

#[test]
fn effects_do_their_job() {
    // band split sums back to a flat signal; bypassed slot is transparent
    let dry = {
        let mut s = synth(&[("a_rand", 0.0)]);
        s.note_on(60, 1.0);
        rms(&run(&mut s, 9600).0[4800..])
    };
    for band in 0..6 {
        let mut s = synth(&[("a_rand", 0.0), ("x1_type", 14.0), ("x1_band", band as f32)]);
        s.note_on(60, 1.0);
        let w = rms(&run(&mut s, 9600).0[4800..]);
        assert!((w / dry - 1.0).abs() < 0.03, "band {band}: {w} vs {dry}");
    }
    // Bode: 440 → 440 + 250 Hz, other sideband rejected
    let mut s = synth(&[("x1_type", 12.0), ("x1_p1", 0.75), ("x1_p2", 0.0), ("x1_p3", 0.0), ("x1_p4", 0.0)]);
    s.note_on(69, 1.0);
    run(&mut s, 4800);
    let (l, _) = run(&mut s, 19200);
    let (up, dn) = (amp(&l, 690.0), amp(&l, 190.0));
    assert!(up > 0.1 && dn < up * 0.01, "{up} {dn}");
    // convolution and reverb leave a tail that dies
    for x in [10.0, 13.0, 9.0] {
        let mut s = synth(&[("x1_type", x), ("x1_p1", 0.0), ("x1_p2", 0.3), ("x1_p3", 0.3)]);
        s.trigger(60, 0.1, 1.0);
        let (l, _) = run(&mut s, 12000);
        assert!(rms(&l[6500..8500]) > 1e-4, "tail {x}");
        run(&mut s, 48000 * 8);
        assert!(rms(&run(&mut s, 4800).0) < 1e-4);
    }
    // bus routing: bus 1 → direct skips the main effects
    let mut s = synth(&[("a_rt", 5.0), ("b1_to", 1.0), ("x1_type", 14.0), ("x1_p1", 0.0)]);
    s.note_on(60, 1.0);
    let w = rms(&run(&mut s, 9600).0[4800..]);
    assert!((w / dry / 0.5625 - 1.0).abs() < 0.05, "{w} {dry}");
}

#[test]
fn lfos() {
    let mut s = synth(&[("l1_sync", 0.0), ("l1_rate", 6.0), ("m1_src", 11.0), ("m1_dst", dst("a_pos")), ("m1_amt", 1.0)]);
    s.set_data("lfo1", "0,0,0.5;0.3,1,-0.5;0.8,0.2,0;1,0.9,0");
    let mut m = vec![0.0; 1024];
    for ty in 0..steps("l1_type") {
        for shape in 0..if ty == 0 { steps("l1_shape") } else { 1 } {
            for trig in 0..3 {
                s.reset();
                for (k, v) in [("l1_type", ty as f32), ("l1_shape", shape as f32), ("l1_trig", trig as f32), ("l1_mono", (trig == 2) as u8 as f32)] {
                    s.set_param(k, v);
                }
                s.note_on(60, 1.0);
                let (mut lo, mut hi, mut plo, mut phi) = (9.0f32, -9.0f32, 9.0f32, -9.0f32);
                for _ in 0..if ty == 4 && trig == 1 { 1 } else { 160 } {
                    run(&mut s, 128);
                    s.monitor(&mut m);
                    (lo, hi) = (lo.min(m[12]), hi.max(m[12]));
                    (plo, phi) = (plo.min(m[42]), phi.max(m[42]));
                }
                assert!(lo >= -1.0 && hi <= 1.0);
                if !(ty == 4 && trig == 1) {
                    assert!(hi - lo > 0.4 && phi - plo > 0.2, "lfo {ty}/{shape}/{trig}: {lo}..{hi} pos {plo}..{phi}");
                }
            }
        }
    }
    // delay and rise
    let mut s = synth(&[("l1_dly", 0.1), ("l1_rise", 0.2), ("l1_shape", 4.0), ("l1_sync", 0.0), ("l1_rate", 0.5)]);
    s.note_on(60, 1.0);
    let mut at = |n| {
        run(&mut s, n);
        s.monitor(&mut m);
        m[12]
    };
    assert_eq!(at(4736), 0.0);
    assert!((at(4864) - 0.5).abs() < 0.05);
    assert!(at(4992) > 0.98);
}

#[test]
fn matrix() {
    let mut m = vec![0.0; 1024];
    let mut pos = |ps: &[(&str, f32)]| {
        let mut s = synth(&[("m1_dst", dst("a_pos")), ("a_pos", 0.2)]);
        for (k, v) in ps {
            s.set_param(k, *v);
        }
        s.note_on(60, 0.5);
        run(&mut s, 512);
        s.monitor(&mut m);
        m[42]
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} {b}");
    near(pos(&[("m1_src", 63.0), ("m1_amt", 0.5)]), 0.7);
    near(pos(&[("m1_src", 39.0), ("m1_amt", 0.4)]), 0.4); // velocity .5
    near(pos(&[("m1_src", 31.0), ("mc1", 0.0), ("m1_amt", -0.3), ("m1_pol", 1.0)]), 0.35); // macro at 0, bipolar
    near(pos(&[("m1_src", 63.0), ("m1_amt", 0.5), ("m1_aux", 39.0)]), 0.45);
    near(pos(&[("m1_src", 63.0), ("m1_amt", 0.5), ("m1_aux", 41.0), ("k_wheel", 0.8), ("m1_inv", 1.0)]), 0.3);
    near(pos(&[("m1_src", 63.0), ("m1_amt", 0.5), ("m1_on", 0.0)]), 0.2);
    near(pos(&[("m1_src", 39.0), ("m1_amt", 0.8), ("m1_crv", 1.0 / 3.0)]), 0.4); // .5² · .8
    // matrix → matrix amount, macro → macro
    near(pos(&[("m1_src", 63.0), ("m2_src", 63.0), ("m2_dst", dst("m1_amt")), ("m2_amt", 0.25)]), 0.7);
    near(pos(&[("m1_src", 31.0), ("m1_amt", 0.5), ("m2_src", 32.0), ("mc2", 1.0), ("m2_dst", dst("mc1")), ("m2_amt", 1.0)]), 0.7);
    // every source is accepted
    for i in 0..steps("m1_src") {
        let v = pos(&[("m1_src", i as f32), ("m1_amt", 1.0), ("b_on", 1.0), ("n_on", 1.0)]);
        assert!((0.0..=1.0).contains(&v));
    }
    // LFO → envelope time: a square LFO's high half stretches the attack
    let level = |amt: f32| {
        let mut s = synth(&[("e1_a", 0.01), ("m1_src", 63.0), ("m1_dst", dst("e1_a")), ("m1_amt", 0.0), ("l1_shape", 4.0)]);
        s.set_param("m1_src", 11.0);
        s.set_param("m1_amt", amt);
        s.note_on(60, 1.0);
        rms(&run(&mut s, 2400).0)
    };
    assert!(level(0.5) < 0.3 * level(0.0));
    // global destination follows, and returns to base when the route goes
    let mut s = synth(&[("m1_src", 63.0), ("m1_dst", dst("g_vol")), ("m1_amt", -1.0)]);
    s.note_on(60, 1.0);
    run(&mut s, 256);
    assert!(rms(&run(&mut s, 2048).0) < 1e-6);
    s.set_param("m1_on", 0.0);
    run(&mut s, 128);
    assert!(rms(&run(&mut s, 2048).0) > 0.05);
}

#[test]
fn mono_legato_porta() {
    let mut s = synth(&[("g_mono", 1.0), ("g_leg", 1.0), ("g_porta", 0.1), ("e1_d", 0.2), ("e1_s", 0.5)]);
    let mut m = vec![0.0; 1024];
    let mut look = |s: &VelcroInst| {
        s.monitor(&mut m);
        (m[0], m[1], m[2])
    };
    s.note_on(48, 1.0);
    run(&mut s, 24000);
    s.note_on(60, 1.0);
    run(&mut s, 2400);
    let (n, p, e) = look(&s);
    assert!(n == 1.0 && (p - 54.0).abs() < 1.0 && (e - 0.5).abs() < 0.01, "{n} {p} {e}");
    run(&mut s, 4800);
    assert_eq!(look(&s).1, 60.0);
    // releasing falls back to the held key
    s.note_off(60);
    run(&mut s, 9600);
    assert_eq!(look(&s).1, 48.0);
    s.note_off(48);
    run(&mut s, 4800);
    assert_eq!(look(&s).0, 0.0);
    // without legato the envelope restarts
    s.set_param("g_leg", 0.0);
    s.note_on(48, 1.0);
    run(&mut s, 24000);
    s.note_on(60, 1.0);
    run(&mut s, 480);
    assert!(look(&s).2 > 0.8);
}

#[test]
fn stealing_is_smooth_and_bounded() {
    for mode in 0..5 {
        let mut s = synth(&[("g_poly", 3.0), ("g_steal", mode as f32), ("a_rand", 0.0), ("e1_a", 0.02)]);
        for n in [45, 47, 49] {
            s.note_on(n, 1.0);
        }
        let base = step_max(&run(&mut s, 9600).0);
        for n in [40, 52, 43, 55, 41, 50] {
            s.note_on(n, 1.0);
            let (l, _) = run(&mut s, 640);
            assert!(step_max(&l) < base * 1.8, "mode {mode}: {} vs {base}", step_max(&l));
            assert_eq!(s.voices.iter().filter(|v| v.active && !v.dying).count(), 3);
        }
    }
}

#[test]
fn overlapping_triggers_and_sustain() {
    let mut s = synth(&[]);
    s.trigger(60, 0.1, 1.0);
    run(&mut s, 2400);
    s.trigger(60, 0.3, 1.0);
    run(&mut s, 7200);
    assert!(rms(&run(&mut s, 2400).0) > 0.05);
    run(&mut s, 9600);
    assert_eq!(peak(&run(&mut s, 1200).0), 0.0);
    s.set_param("k_sus", 1.0);
    s.note_on(60, 1.0);
    run(&mut s, 1200);
    s.note_off(60);
    run(&mut s, 4800);
    assert!(rms(&run(&mut s, 2400).0) > 0.05);
    s.set_param("k_sus", 0.0);
    run(&mut s, 4800);
    assert_eq!(peak(&run(&mut s, 1200).0), 0.0);
}

#[test]
fn mpe_and_bend() {
    let mut s = synth(&[]);
    s.set_param("k_px", 69.0 + 0.999 * (0.5 + 2.0 / 96.0)); // remembered for the note to come: +2 st
    s.note_on(69, 1.0);
    let (l, _) = run(&mut s, 12000);
    assert!(cents(freq(&l[1000..], 493.88), 493.883).abs() < 3.0);
    s.set_param("k_px", 69.0 + 0.999 * 0.5);
    s.set_param("k_bend", -1.0);
    run(&mut s, 128);
    let (l, _) = run(&mut s, 12000);
    assert!(cents(freq(&l, 392.0), 391.995).abs() < 3.0);
}

#[test]
fn arp_shapes_and_timing() {
    for shape in 0..steps("r_shape") {
        let mut s = synth(&[("r_on", 1.0), ("r_shape", shape as f32), ("r_range", 2.0), ("r_gate", 0.5)]);
        s.set_data("arp0", "1,0,1,1;0,0,1,1;1,7,0.5,0.5");
        for n in [60, 64, 67] {
            s.note_on(n, 1.0);
        }
        // 1/16 at 120 bpm = 6000 samples
        let mut seen = vec![];
        let mut m = vec![0.0; 1024];
        for _ in 0..12 {
            run(&mut s, 1000);
            s.monitor(&mut m);
            if m[0] > 0.0 {
                seen.push(m[1] as i32);
            }
            run(&mut s, 5000);
        }
        match shape {
            0 => assert_eq!(seen[..8], [60, 64, 67, 72, 76, 79, 60, 64]),
            1 => assert_eq!(seen[..4], [79, 76, 72, 67]),
            2 => assert_eq!(seen[..8], [60, 64, 67, 72, 76, 79, 76, 72]),
            4 => assert_eq!(seen[..6], [60, 79, 64, 76, 67, 72]),
            9 => assert_eq!(seen[..3], [60, 74, 72]),
            _ => assert!(seen.len() == 12, "{shape} {seen:?}"),
        }
        for n in [60, 64, 67] {
            s.note_off(n);
        }
        run(&mut s, 12000);
        assert_eq!(peak(&run(&mut s, 6000).0), 0.0);
    }
    // latch keeps going, unlatching stops it
    let mut s = synth(&[("r_on", 1.0), ("r_latch", 1.0), ("r_vdec", 0.2), ("r_swing", 0.5), ("r_rep", 2.0)]);
    s.note_on(60, 1.0);
    run(&mut s, 1000);
    s.note_off(60);
    run(&mut s, 24000);
    assert!(rms(&run(&mut s, 24000).0) > 0.005);
    s.set_param("r_latch", 0.0);
    run(&mut s, 12000);
    assert_eq!(peak(&run(&mut s, 6000).0), 0.0);
}

#[test]
fn unison_sub_noise_quality() {
    for (k, n) in [("a_umode", steps("a_umode")), ("a_ustk", steps("a_ustk")), ("s_wave", steps("s_wave")), ("n_type", steps("n_type") - 1)] {
        for i in 0..n {
            let mut s = synth(&[("a_uni", 7.0), ("s_on", 1.0), ("n_on", 1.0), ("g_os", (i % 2) as f32), (k, i as f32)]);
            if k != "a_umode" && k != "a_ustk" {
                s.set_param("a_on", 0.0);
                s.set_param(if k == "s_wave" { "n_on" } else { "s_on" }, 0.0);
            }
            s.note_on(48, 1.0);
            let (l, _) = run(&mut s, 24000);
            assert!(rms(&l) > 0.0005, "{k} {i}: {}", rms(&l));
        }
    }
    let mut s = synth(&[("a_on", 0.0), ("n_on", 1.0), ("n_type", 6.0), ("n_one", 1.0)]);
    s.set_sample(48, Some(sine_sample(440.0, SR, 0.1)));
    s.note_on(60, 1.0);
    let (l, _) = run(&mut s, 9600);
    assert!(rms(&l[..4000]) > 0.01 && peak(&l[6000..]) == 0.0);
    // oversampling keeps pitch and level
    let mut s = synth(&[("g_os", 1.0)]);
    s.note_on(69, 0.8);
    let (l, _) = run(&mut s, 12000);
    assert!((0.22..0.27).contains(&amp(&l[1000..], 440.0)));
}

#[test]
fn level_moves_without_zipper() {
    let mut s = synth(&[]);
    s.note_on(36, 1.0);
    let base = step_max(&run(&mut s, 4800).0);
    for i in 0..40 {
        s.set_param("a_level", if i % 2 == 0 { 0.2 } else { 0.75 });
        s.set_param("a_pan", if i % 3 == 0 { -0.8 } else { 0.8 });
        let (l, _) = run(&mut s, 128);
        assert!(step_max(&l) < base * 4.0 + 0.012);
    }
}

#[test]
fn monitor_layout() {
    let mut s = synth(&[("a_pos", 0.25), ("f1_cut", 632.4555), ("f1_on", 1.0), ("e1_d", 0.05)]);
    s.note_on(64, 1.0);
    run(&mut s, 4800);
    let mut m = vec![9.0; 1024];
    s.monitor(&mut m);
    assert_eq!((m[0], m[1], m[2], m[32]), (1.0, 64.0, 1.0, 4.0));
    assert!((m[42] - 0.25).abs() < 1e-6 && (m[48] - 0.5).abs() < 1e-3);
    assert!(m[51] > 0.01 && m[52] > 0.01);
    assert!(peak(&m[64..192]) > 0.8 && peak(&m[704..]) > 0.05);
    assert_eq!(m[50], -1.0);
    assert!(m.iter().all(|x| x.is_finite()));
}

/// Loud, resonant and fast-moving: nothing may run away.
#[test]
fn stress_every_filter_and_warp_with_modulation() {
    let mut s = synth(&[("a_pos", 0.667), ("a_uni", 4.0), ("f1_on", 1.0), ("f1_res", 1.0), ("f1_var", 0.7), ("g_os", 1.0)]);
    for (k, v) in [("l1_sync", 0.0), ("l1_rate", 40.0), ("l1_shape", 4.0), ("m1_src", 11.0), ("m1_dst", dst("f1_cut")), ("m1_amt", 1.0), ("m1_pol", 1.0)] {
        s.set_param(k, v);
    }
    for (k, v) in [("m2_src", 11.0), ("m2_dst", dst("a_w1a")), ("m2_amt", 1.0), ("b_on", 1.0), ("x1_type", 2.0), ("x1_p3", 1.0)] {
        s.set_param(k, v);
    }
    for n in [28, 60, 100] {
        s.note_on(n, 1.0);
    }
    for f in 0..filter::FILTER_COUNT {
        s.set_param("f1_type", f as f32);
        s.set_param("x1_p1", f as f32 / 78.0);
        s.set_param("a_w1", (f % steps("a_w1")) as f32);
        run(&mut s, 1200);
        // the NaN guard would have silenced the voices
        assert!(s.voices.iter().filter(|v| v.active).count() == 3, "filter {f}");
    }
}

#[test]
fn garbage_in() {
    let mut s = synth(&[]);
    s.set_param("nope", 1.0);
    s.set_param("a_pos", f32::NAN);
    s.set_data("lfo1", ";;x,y;1");
    s.set_data("ms0", "99,1;-4,,;a");
    s.set_data("arp99", "1");
    s.set_data("wtn0", "nan");
    s.set_sample(999, None);
    s.set_sample(0, Some(Arc::new(SampleBuf { sample_rate: 0.0, l: vec![], r: vec![] })));
    s.set_param("a_type", 4.0);
    s.note_on(200, f32::NAN);
    run(&mut s, 1000);
    // every param at both extremes, all at once
    for hi in [false, true] {
        for p in PARAMS.iter() {
            s.set_param(p.key, if hi { p.max } else { p.min });
        }
        s.set_param("r_on", 0.0);
        for i in 0..48 {
            s.set_param(&format!("m{}_dst", i + 1), (i * 20) as f32);
        }
        for n in 30..50 {
            s.trigger(n, 0.05, 1.0);
        }
        run(&mut s, 2400);
    }
}

/// cargo test --release -p sf-dsp velcro_benchmark -- --ignored --nocapture
#[test]
#[ignore]
fn velcro_benchmark() {
    let mut s = synth(&[]);
    for o in ["a", "b", "c"] {
        for (k, v) in [("on", 1.0), ("uni", 7.0), ("pos", 0.4)] {
            s.set_param(&format!("{o}_{k}"), v);
        }
    }
    s.set_param("b_rt", 1.0);
    for (k, v) in [("f1_on", 1.0), ("f2_on", 1.0), ("x1_type", 1.0), ("x2_type", 6.0), ("x3_type", 9.0), ("x4_type", 10.0), ("x5_type", 5.0)] {
        s.set_param(k, v);
    }
    let d = ["a_pos", "b_pos", "c_pos", "f1_cut", "f2_cut", "a_det", "b_level", "c_pan", "f1_res", "l2_rate", "e2_a", "x1_p2", "x4_mix", "a_fine", "f2_drv", "m1_amt"];
    for (i, k) in d.iter().enumerate() {
        s.set_param(&format!("m{}_src", i + 1), if i % 2 == 0 { 11.0 + i as f32 / 2.0 } else { 2.0 + i as f32 / 2.0 });
        s.set_param(&format!("m{}_dst", i + 1), dst(k));
        s.set_param(&format!("m{}_amt", i + 1), 0.3);
    }
    for i in 0..8 {
        s.note_on(40 + i * 5, 0.8);
    }
    let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
    let mut worst = 0.0f64;
    let t = std::time::Instant::now();
    let blocks = 3750;
    for _ in 0..blocks {
        l.fill(0.0);
        r.fill(0.0);
        let q = std::time::Instant::now();
        s.process(&mut l, &mut r);
        worst = worst.max(q.elapsed().as_secs_f64());
    }
    let load = t.elapsed().as_secs_f64() / (blocks as f64 * 128.0 / 48000.0);
    println!("target patch: {:.1}% of a core ({:.1}x realtime), worst block {:.2} ms of 2.67", load * 100.0, 1.0 / load, worst * 1e3);
}

// ---------------- amplifiers ----------------

const HELD: [(&str, f32); 4] = [("a_rand", 0.0), ("e1_a", 0.001), ("e1_r", 0.05), ("g_vamp", 0.0)];
fn with(ps: &[(&str, f32)]) -> VelcroInst {
    synth(&[&HELD[..], ps].concat())
}
#[test]
fn each_amp_follows_its_own_envelope() {
    // A keeps Env 1 (sustains); B is an octave and a half up on a short Env 2
    let mut s = with(&[("b_on", 1.0), ("b_rand", 0.0), ("b_semi", 7.0), ("m50_src", 2.0), ("e2_d", 0.1)]);
    s.note_on(69, 1.0);
    let (l, _) = run(&mut s, 48000);
    let b = 440.0 * 2f32.powf(7.0 / 12.0);
    assert!(amp(&l[..4800], b) > 0.02);
    assert!(amp(&l[24000..], b) < 1e-3 && amp(&l[24000..], 440.0) > 0.05);
}
#[test]
fn an_lfo_can_drive_an_amp_and_the_note_still_ends() {
    // square LFO at 5 Hz: silent half the time, and gone shortly after release
    let mut s = with(&[("m49_src", 11.0), ("l1_shape", 4.0), ("l1_sync", 0.0), ("l1_rate", 5.0)]);
    s.note_on(69, 1.0);
    let (l, _) = run(&mut s, 48000);
    let w: Vec<f32> = l.chunks(480).map(rms).collect();
    let (quiet, loud) = (w.iter().filter(|x| **x < 1e-3).count(), w.iter().filter(|x| **x > 0.05).count());
    assert!(quiet > 35 && loud > 35, "{quiet} {loud}");
    s.note_off(69);
    run(&mut s, 960);
    assert!(peak(&run(&mut s, 4800).0) < 1e-4);
    assert_eq!(s.voices.iter().filter(|v| v.active).count(), 0);
}
#[test]
fn an_amp_with_nothing_assigned_is_its_knob() {
    let bare = [("m49_src", 0.0), ("m49_dst", -1.0), ("m49_amt", 0.0)];
    let go = |k: f32| {
        let mut s = with(&[&bare[..], &[("amp_a", k)]].concat());
        s.note_on(69, 1.0);
        let on = rms(&run(&mut s, 24000).0[4800..]);
        s.note_off(69);
        let (tail, _) = run(&mut s, 4800);
        assert!(step_max(&tail) < 0.2 && peak(&tail[960..]) < 1e-4);
        on
    };
    let (full, half) = (go(1.0), go(0.5));
    assert!(go(0.0) < 1e-6 && full > 0.05 && (half / full - 0.5).abs() < 0.01, "{half} {full}");
}
#[test]
fn a_longer_release_on_one_amp_outlives_the_others() {
    let mut s = with(&[("b_on", 1.0), ("b_semi", 7.0), ("m50_src", 2.0), ("e2_s", 1.0), ("e2_r", 1.0)]);
    s.note_on(69, 1.0);
    run(&mut s, 9600);
    s.note_off(69);
    let (l, _) = run(&mut s, 14400);
    let b = 440.0 * 2f32.powf(7.0 / 12.0);
    assert!(amp(&l[4800..], 440.0) < 1e-3 && amp(&l[4800..], b) > 0.01);
    run(&mut s, 48000);
    assert!(!s.voices.iter().any(|v| v.active));
}

//! Parity harness: run DriveCore over the JS harness's input and compare to
//! the worklet's outputs. `cargo run -p sf-dsp --example drive_parity -- <dir>`
use sf_dsp::fx::drive::DriveCore;
use std::fs;

fn read(p: &str) -> Vec<f32> {
    fs::read(p).unwrap().as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

fn main() {
    let dir = std::env::args().nth(1).expect("dir");
    let inp = read(&format!("{dir}/in.f32"));
    let n = inp.len() / 2;
    let mut worst = 0f32;
    for line in fs::read_to_string(format!("{dir}/configs.txt")).unwrap().lines() {
        let mut it = line.split_whitespace();
        let name = it.next().unwrap();
        let mut d = DriveCore::new(48_000.0);
        for kv in it {
            let (k, v) = kv.split_once('=').unwrap();
            d.set_param(k, v.parse::<f32>().unwrap() as f64);
        }
        let (mut l, mut r) = (inp[..n].to_vec(), inp[n..].to_vec());
        for (cl, cr) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
            d.process(cl, cr);
        }
        let js = read(&format!("{dir}/js-{name}.f32"));
        let diff = l.iter().chain(r.iter()).zip(js.iter()).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        worst = worst.max(diff);
        println!("{name:14} max |rust - js| = {diff:.3e}");
    }
    println!("WORST {worst:.3e}");
}

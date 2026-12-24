//! C ABI over `sf_dsp::fx::space` for the sf-space AudioWorklet. One wasm
//! instance hosts one reverb; all calls happen on the worklet thread.
#![allow(clippy::missing_safety_doc)]

use sf_dsp::fx::space::SpaceVerb;
use sf_dsp::sample::SampleBuf;
use sf_dsp::traits::EffectDsp;
use std::sync::Arc;

pub const BLOCK: usize = 128;

pub struct Host {
    fx: SpaceVerb,
    l: [f32; BLOCK],
    r: [f32; BLOCK],
}

#[no_mangle]
pub extern "C" fn alloc(bytes: usize) -> *mut u8 {
    let mut v = Vec::<u64>::with_capacity(bytes.div_ceil(8).max(1));
    let p = v.as_mut_ptr() as *mut u8;
    std::mem::forget(v);
    p
}
#[no_mangle]
pub unsafe extern "C" fn dealloc(p: *mut u8, bytes: usize) {
    drop(Vec::<u64>::from_raw_parts(p as *mut u64, 0, bytes.div_ceil(8).max(1)));
}
#[no_mangle]
pub extern "C" fn create(sr: f32) -> *mut Host {
    let mut fx = SpaceVerb::new();
    fx.prepare(sr);
    Box::into_raw(Box::new(Host { fx, l: [0.0; BLOCK], r: [0.0; BLOCK] }))
}
#[no_mangle]
pub unsafe extern "C" fn set_param(h: *mut Host, k: *const u8, n: usize, v: f32) {
    let key = std::str::from_utf8(std::slice::from_raw_parts(k, n)).unwrap_or("");
    (*h).fx.set_param(key, v);
    if key == "mode" {
        (*h).fx.allocate();
    }
}
/// `r` null = mono; `frames` 0 = remove the file.
#[no_mangle]
pub unsafe extern "C" fn set_sample(h: *mut Host, l: *const f32, r: *const f32, frames: usize, sr: f32) {
    let buf = (frames > 0).then(|| {
        let ch = |p: *const f32| if p.is_null() { vec![] } else { std::slice::from_raw_parts(p, frames).to_vec() };
        Arc::new(SampleBuf { sample_rate: sr, l: ch(l), r: ch(r) })
    });
    (*h).fx.set_sample(buf);
}
/// Exports: finish the impulse before the first sample instead of fading in.
#[no_mangle]
pub unsafe extern "C" fn settle(h: *mut Host) {
    (*h).fx.settle();
}
#[no_mangle]
pub unsafe extern "C" fn set_tempo(h: *mut Host, bpm: f64) {
    (*h).fx.tick(0.0, true, bpm);
}
/// Process `n` ≤ BLOCK frames in place in `left` / `right`.
#[no_mangle]
pub unsafe extern "C" fn process(h: *mut Host, n: usize) {
    let h = &mut *h;
    let n = n.min(BLOCK);
    h.fx.process(&mut h.l[..n], &mut h.r[..n]);
}
#[no_mangle]
pub unsafe extern "C" fn left(h: *mut Host) -> *mut f32 {
    (*h).l.as_mut_ptr()
}
#[no_mangle]
pub unsafe extern "C" fn right(h: *mut Host) -> *mut f32 {
    (*h).r.as_mut_ptr()
}

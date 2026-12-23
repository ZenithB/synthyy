//! C ABI over `sf_dsp::inst::velcro` for the sf-velcro AudioWorklet. One wasm
//! instance hosts one synth. The worklet writes strings/PCM into buffers from
//! `alloc` and passes pointers; all calls happen on the worklet thread.
#![allow(clippy::missing_safety_doc)]

use sf_dsp::inst::velcro::VelcroInst;
use sf_dsp::sample::SampleBuf;
use sf_dsp::traits::InstrumentDsp;
use std::sync::Arc;

pub const BLOCK: usize = 128;
pub const MONITOR: usize = 1024;

pub struct Host {
    synth: VelcroInst,
    l: [f32; BLOCK],
    r: [f32; BLOCK],
    mon: [f32; MONITOR],
}

unsafe fn text<'a>(p: *const u8, n: usize) -> &'a str {
    std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap_or("")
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
pub extern "C" fn create() -> *mut Host {
    Box::into_raw(Box::new(Host { synth: VelcroInst::new(), l: [0.0; BLOCK], r: [0.0; BLOCK], mon: [0.0; MONITOR] }))
}
/// Call after the initial params/samples/data are set.
#[no_mangle]
pub unsafe extern "C" fn prepare(h: *mut Host, sr: f32) {
    (*h).synth.prepare(sr);
}
#[no_mangle]
pub unsafe extern "C" fn set_param(h: *mut Host, k: *const u8, n: usize, v: f32) {
    (*h).synth.set_param(text(k, n), v);
}
#[no_mangle]
pub unsafe extern "C" fn set_data(h: *mut Host, k: *const u8, n: usize, v: *const u8, m: usize) {
    (*h).synth.set_data(text(k, n), text(v, m));
}
/// `r` null = mono; `frames` 0 = clear the slot.
#[no_mangle]
pub unsafe extern "C" fn set_sample(h: *mut Host, slot: u32, l: *const f32, r: *const f32, frames: usize, sr: f32) {
    let buf = (frames > 0).then(|| {
        let ch = |p: *const f32| if p.is_null() { vec![] } else { std::slice::from_raw_parts(p, frames).to_vec() };
        Arc::new(SampleBuf { sample_rate: sr, l: ch(l), r: ch(r) })
    });
    (*h).synth.set_sample(slot, buf);
}
#[no_mangle]
pub unsafe extern "C" fn set_tempo(h: *mut Host, bpm: f64) {
    (*h).synth.set_tempo(bpm);
}
#[no_mangle]
pub unsafe extern "C" fn note_on(h: *mut Host, pitch: u32, vel: f32) {
    (*h).synth.note_on(pitch as u8, vel);
}
#[no_mangle]
pub unsafe extern "C" fn note_off(h: *mut Host, pitch: u32) {
    (*h).synth.note_off(pitch as u8);
}
#[no_mangle]
pub unsafe extern "C" fn trigger(h: *mut Host, pitch: u32, dur: f32, vel: f32) {
    (*h).synth.trigger(pitch as u8, dur, vel);
}
#[no_mangle]
pub unsafe extern "C" fn reset(h: *mut Host) {
    (*h).synth.reset();
}
/// Render `n` ≤ BLOCK frames; read them from `left` / `right`.
#[no_mangle]
pub unsafe extern "C" fn process(h: *mut Host, n: usize) {
    let h = &mut *h;
    let n = n.min(BLOCK);
    h.l[..n].fill(0.0);
    h.r[..n].fill(0.0);
    h.synth.process(&mut h.l[..n], &mut h.r[..n]);
}
#[no_mangle]
pub unsafe extern "C" fn left(h: *mut Host) -> *const f32 {
    (*h).l.as_ptr()
}
#[no_mangle]
pub unsafe extern "C" fn right(h: *mut Host) -> *const f32 {
    (*h).r.as_ptr()
}
/// Live display values (docs/VELCRO.md "Monitor"), MONITOR floats.
#[no_mangle]
pub unsafe extern "C" fn monitor(h: *mut Host) -> *const f32 {
    let h = &mut *h;
    h.synth.monitor(&mut h.mon);
    h.mon.as_ptr()
}

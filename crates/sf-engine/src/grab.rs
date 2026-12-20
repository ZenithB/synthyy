//! Grab — retroactive capture rings (the native side of `public/sf-grab.js`).
//!
//! Every track/bus output (post-fader) and the master (post-limiter) write
//! their audio into a [`GrabRing`] holding the last [`GRAB_SECONDS`]. The UI
//! asks for a ring's contents after the user heard something ("Grab"), so the
//! rings must:
//!   * be written from the audio thread without locks or allocation — the
//!     samples are `AtomicU32` (f32 bits, relaxed stores: the same machine
//!     code as a plain store on x86/ARM, but no data race with the reader);
//!   * survive graph rebuilds — the desktop re-pushes the whole project on
//!     most edits, so rings live in a [`GrabRegistry`] keyed by track id and
//!     every new graph is handed the SAME ring for the same track;
//!   * be readable from another thread — [`GrabRing::read`] copies the ring
//!     and drops the oldest frames the writer overwrote during the copy.
//!
//! Memory: seconds × rate × 2 × 4 bytes per ring (8 s @ 48 kHz ≈ 3 MB),
//! allocated on the control thread when a track first appears.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Seconds each ring remembers (matches the browser engine's GRAB_SECONDS).
pub const GRAB_SECONDS: f32 = 8.0;

/// One stereo ring. Written by exactly one audio thread.
pub struct GrabRing {
    /// Interleaved L/R f32 bits.
    buf: Box<[AtomicU32]>,
    frames: usize,
    /// Total frames ever written (the write head is `written % frames`).
    written: AtomicU64,
    /// Seqlock counter around the metadata update (odd = writing).
    seq: AtomicU64,
    /// Transport ticks at the end of the last write (f64 bits; NaN when the
    /// transport was stopped) and the tempo then (f64 bits).
    end_ticks: AtomicU64,
    bpm: AtomicU64,
}

/// A consistent copy of a ring, oldest frame first.
pub struct GrabWindow {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    /// Transport position of the last frame, `None` when stopped.
    pub end_ticks: Option<f64>,
    pub bpm: f64,
}

impl GrabRing {
    pub fn new(sample_rate: f32, seconds: f32) -> Self {
        let frames = ((sample_rate.max(1.0) * seconds.max(0.1)).ceil() as usize).max(128);
        let buf = (0..frames * 2).map(|_| AtomicU32::new(0)).collect::<Vec<_>>().into_boxed_slice();
        Self {
            buf,
            frames,
            written: AtomicU64::new(0),
            seq: AtomicU64::new(0),
            end_ticks: AtomicU64::new(f64::NAN.to_bits()),
            bpm: AtomicU64::new(120f64.to_bits()),
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.frames
    }

    /// Audio thread: append one block. `end_ticks` is the transport position
    /// after the block (NaN when stopped). Lock- and allocation-free.
    pub fn write(&self, l: &[f32], r: &[f32], end_ticks: f64, bpm: f64) {
        let n = l.len().min(r.len());
        let start = self.written.load(Ordering::Relaxed);
        let mut w = (start % self.frames as u64) as usize;
        for k in 0..n {
            self.buf[2 * w].store(l[k].to_bits(), Ordering::Relaxed);
            self.buf[2 * w + 1].store(r[k].to_bits(), Ordering::Relaxed);
            w += 1;
            if w == self.frames {
                w = 0;
            }
        }
        self.seq.fetch_add(1, Ordering::AcqRel);
        self.end_ticks.store(end_ticks.to_bits(), Ordering::Relaxed);
        self.bpm.store(bpm.to_bits(), Ordering::Relaxed);
        self.written.store(start + n as u64, Ordering::Release);
        self.seq.fetch_add(1, Ordering::AcqRel);
    }

    /// Any thread: the ring's contents, oldest first. Frames the writer
    /// overwrote while this copied are dropped from the old end, so every
    /// returned frame is one coherent recording.
    pub fn read(&self) -> GrabWindow {
        // metadata snapshot under the seqlock
        let (w0, end_ticks, bpm) = loop {
            let s0 = self.seq.load(Ordering::Acquire);
            if s0 & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let w = self.written.load(Ordering::Acquire);
            let t = f64::from_bits(self.end_ticks.load(Ordering::Relaxed));
            let b = f64::from_bits(self.bpm.load(Ordering::Relaxed));
            if self.seq.load(Ordering::Acquire) == s0 {
                break (w, t, b);
            }
        };
        let have = (w0 as usize).min(self.frames);
        let mut l = Vec::with_capacity(have);
        let mut r = Vec::with_capacity(have);
        let first = (w0 as usize + self.frames - have) % self.frames;
        for k in 0..have {
            let i = (first + k) % self.frames;
            l.push(f32::from_bits(self.buf[2 * i].load(Ordering::Relaxed)));
            r.push(f32::from_bits(self.buf[2 * i + 1].load(Ordering::Relaxed)));
        }
        // anything written during the copy overwrote our oldest frames
        let w1 = self.written.load(Ordering::Acquire);
        let lost = ((w1 - w0) as usize).min(have);
        if lost > 0 {
            l.drain(..lost);
            r.drain(..lost);
        }
        GrabWindow {
            l,
            r,
            end_ticks: if end_ticks.is_finite() { Some(end_ticks) } else { None },
            bpm,
        }
    }
}

/// Key of the master ring in the registry.
pub const GRAB_MASTER: &str = "master";

/// Control-side owner of the rings, shared by the engine halves. Graph
/// builds call [`GrabRegistry::ring_for`] for every track id (creating rings
/// for new tracks) and [`GrabRegistry::retain`] to forget deleted ones.
pub struct GrabRegistry {
    sample_rate: f32,
    rings: Mutex<HashMap<String, Arc<GrabRing>>>,
}

impl GrabRegistry {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, rings: Mutex::new(HashMap::new()) }
    }

    /// The ring for `id`, created on first use (control thread only).
    pub fn ring_for(&self, id: &str) -> Arc<GrabRing> {
        let mut m = self.rings.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(
            m.entry(id.to_string())
                .or_insert_with(|| Arc::new(GrabRing::new(self.sample_rate, GRAB_SECONDS))),
        )
    }

    /// Drop the rings of tracks no longer in the project (the master stays).
    /// A graph still holding one keeps it alive until that graph is
    /// collected off-thread.
    pub fn retain(&self, keep: &[&str]) {
        let mut m = self.rings.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|k, _| k == GRAB_MASTER || keep.contains(&k.as_str()));
    }

    /// Copy of a ring's window, or `None` if no such ring exists.
    pub fn read(&self, id: &str) -> Option<GrabWindow> {
        let ring = {
            let m = self.rings.lock().unwrap_or_else(|e| e.into_inner());
            m.get(id).cloned()
        }?;
        Some(ring.read())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_frames_in_order() {
        let ring = GrabRing::new(100.0, 1.0); // 128 frames (minimum)
        let n = ring.capacity_frames();
        let mut x = 0.0f32;
        // write 3.5 rings' worth in odd-sized blocks
        let mut total = 0;
        while total < n * 3 + n / 2 {
            let len = 37.min(n * 3 + n / 2 - total);
            let l: Vec<f32> = (0..len).map(|k| x + k as f32).collect();
            let r: Vec<f32> = l.iter().map(|v| -v).collect();
            ring.write(&l, &r, 96.0, 120.0);
            x += len as f32;
            total += len;
        }
        let w = ring.read();
        assert_eq!(w.l.len(), n);
        for k in 0..n {
            assert_eq!(w.l[k], (total - n + k) as f32);
            assert_eq!(w.r[k], -w.l[k]);
        }
        assert_eq!(w.end_ticks, Some(96.0));
    }

    #[test]
    fn partial_fill_and_stopped_transport() {
        let ring = GrabRing::new(1000.0, 1.0);
        ring.write(&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0], f64::NAN, 100.0);
        let w = ring.read();
        assert_eq!(w.l, vec![1.0, 2.0, 3.0]);
        assert_eq!(w.r, vec![4.0, 5.0, 6.0]);
        assert_eq!(w.end_ticks, None);
        assert_eq!(w.bpm, 100.0);
    }

    #[test]
    fn registry_reuses_and_prunes() {
        let reg = GrabRegistry::new(1000.0);
        let a = reg.ring_for("a");
        assert!(Arc::ptr_eq(&a, &reg.ring_for("a")));
        reg.ring_for(GRAB_MASTER);
        reg.retain(&[]);
        assert!(reg.read("a").is_none());
        assert!(reg.read(GRAB_MASTER).is_some());
    }

    #[test]
    fn concurrent_reads_are_coherent() {
        // the writer streams a ramp; every read must be a contiguous ramp
        let ring = Arc::new(GrabRing::new(48_000.0, 0.05));
        let w = Arc::clone(&ring);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s2 = Arc::clone(&stop);
        let t = std::thread::spawn(move || {
            let mut x = 0u32;
            while !s2.load(Ordering::Relaxed) {
                let l: Vec<f32> = (0..64).map(|k| (x + k) as f32).collect();
                w.write(&l, &l, 0.0, 120.0);
                x = (x + 64) % 1_000_000;
            }
        });
        for _ in 0..200 {
            let g = ring.read();
            for k in 1..g.l.len() {
                let d = g.l[k] - g.l[k - 1];
                assert!(d == 1.0 || g.l[k] == 0.0, "torn read at {k}: {} -> {}", g.l[k - 1], g.l[k]);
            }
        }
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap();
    }
}

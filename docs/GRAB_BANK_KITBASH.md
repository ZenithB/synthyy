# Grab, Bank and Kitbash

Capture any sound you hear, keep it in a Bank, edit it, and play it on a
layered drum machine. Works in the browser (Synthtagram), and in the desktop
app on Windows and macOS.

## Grab — capture after you heard it

Every track, bus and the master keep their last **8 seconds** in memory, so
you press Grab *after* the sound played. Nothing needs to be armed.

| How | What it grabs |
| --- | --- |
| **N** | the selected track (or the master if none is selected) |
| **Shift+N** | the master (exactly what you hear) |
| Grab button on a track header | that track |
| Bank → **Grab master** | the master |
| Bank → **Grab outside** | the outside source you are listening to (below) |

Grab modes (Bank panel):

- **Hit** — the last *complete* hit: finds the transient, skips a hit still
  ringing when you pressed, trims silence, ends the tail 60 dB down, −1 dBFS.
- **1 / 2 / 4 bars** — the last whole bars, aligned to the transport (needs Play).
- **Raw** — the whole 8 s, silence trimmed.

**Grab Note** (right-click a piano-roll note, a Drum Kit pad or a Kitbash
pad): re-renders *just that note* through everything it passes — its
devices, every bus and send (reverb tails included), the master chain — with
the rest of the song silent. The clean version of a sound buried in a mix.

### Outside capture

Bank → pick a source → **Listen**, play the sound, **Grab outside**.

- Browser: any microphone / interface input, or *A browser tab or the
  screen* (Chrome/Edge; tick "Share tab audio" or, on Windows, "Share system
  audio" in the picker).
- Desktop: any input of your interface. On **Windows**, the `Loopback: …`
  entries capture whatever that output is playing — any app (YouTube, another
  DAW). On **macOS**, other apps' audio needs a virtual loopback device (for
  example the free BlackHole driver) set as the output in macOS and picked
  here as the input.

## Bank

16 slots per bank; as many banks as you like. Grabs fill the next empty slot
(a full bank rolls over into a new one). Banks live in your library under
`Banks/<name>` — local to this computer/browser, like all samples (they are
not sent to collaborators).

- Click a slot to hear it; drag it onto a pad, sampler, Kitbash layer or the
  timeline; drag slots onto each other to reorder; drop audio files in.
- **Drag bank** onto a Drum Kit (pads 1–8) or Kitbash (pads 1–16).
- **Record** records the microphone straight into the next empty slot.
- **Sound map** plots your whole library — short→long, dark→bright. Click a
  dot to hear it and list the 8 most similar sounds; double-click to put it in
  the selected slot; drag dots onto pads.

### Editor (selected slot)

Trim (drag the waveform handles), fade in/out, gain, normalise, reverse,
pitch (tape-style), detected note, **Chop** (split at the hits into the empty
slots), **Similar**, undo/redo, preview. Nothing changes until **Apply**,
which saves a new version of the sample into the slot.

## Kitbash

A drum track can run the 8-pad **Drum Kit** or **Kitbash** (switch in the
device header; sampled pads carry across).

- **16 pads × 4 layers.** Layer: level (−60 = off), tune, start, delay (put
  a click a few ms ahead of a body), decay (max = whole sample).
- Pad: level, pan, tune, tone (left = darker, right = thinner), drive,
  **choke** group (a hit cuts the other pads in its group — closed hat cuts
  open hat), and **mode**: Stack (all layers together), Velocity (soft →
  layer 1 … hard → last), Cycle (round robin), Random.
- **Flatten pad** renders the pad through this track's effects into the
  Bank as one sample — so you can keep layering sounds on sounds.
- **Drop a loop to slice**: a drum loop's hits go onto pads 1…n and a new
  clip replays the loop note for note.
- **Mutate** (with Amount) varies tune, tone, drive, decay, level and start
  across the kit; **A–D** snapshots (click = recall, right-click = save).
- Keys: home row `A S D F G H J K` = pads 1–8, row above `Q W E R T Y U I` =
  pads 9–16; MIDI from C1 (note 36).

## Notes for maintainers

- Canonical DSP: `public/sf-grab.js`, `public/sf-kitbash.js`; native ports
  `crates/sf-engine/src/grab.rs`, `crates/sf-dsp/src/inst/kitbash.rs`
  (JS vs Rust parity ≤ −146 dB or bit-identical).
- Project format (additive): `inst.layers`, `inst.layerNames` ("pad.layer"
  keys), `inst.kbSnaps`. Banks and grab rings are not part of the project.

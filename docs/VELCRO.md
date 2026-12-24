# Velcro — wavetable synthesizer

Synthyy instrument type `velcro`. Feature set modelled on modern hybrid
wavetable synths; code, wavetables, presets and UI are original. Do not copy
GPL code (Vital, Surge) or any vendor's content.

## Pieces
- `src/audio/velcro/params.ts` — THE contract: every param, enum, data key and
  sample slot. Append-only. Run `node scripts/gen-velcro.mjs` after editing.
- `crates/sf-dsp/src/inst/velcro/` — the one DSP implementation (desktop links
  it; `crates/velcro-wasm` compiles it to `public/velcro.wasm` for browsers:
  `npm run velcro`).
- `public/sf-velcro.js` — thin AudioWorklet host for the wasm.
- `src/ui/velcro/` — the popup window.

## Signal flow
Osc A/B/C, Sub, Noise (per voice) → route (`*_rt`: Filter 1, Filter 2, both,
Main, Direct, Bus 1/2, None) plus sends `*_b1/_b2`. Filter 1/2 (per voice) →
`f*_rt` (Main, Filter 2, Direct, Bus 1/2, None) + sends. Env 1 multiplies each
voice (all paths). Main, Bus 1, Bus 2 (global stereo) each run their FX slots
in slot order; a slot's Band processes only that part (Low/Mid/High split at
x_lo/x_hi, or M / S) and passes the rest by. Buses → Main (after main FX input,
i.e. into Main's FX) or Direct. Direct skips all FX. × g_vol → out.

## Modulation
48 matrix slots. value(dst) = valueFromNorm(norm(base) + Σ amt·shape(src)·aux).
Unipolar: src 0..1 (bipolar sources are mapped (x+1)/2); Bipolar: −1..1
(unipolar sources mapped 2x−1), then ×0.5 so ±100% covers the range.
Curve: sign(x)·|x|^(2^(crv·3)). Aux multiplies (inverted: 1−aux). Destination =
any non-fixed param index, including env/LFO/matrix amounts/FX. Per-voice
params use that voice's sources; FX/bus/global params use the newest voice.
Env 1–10, LFO 1–10 per voice unless Mono. Macros are plain params.

## Amplifiers
Every source (Osc A/B/C, noise, sub) has an Amp knob, `amp_a` … `amp_s`, default
0. Matrix slots 49–53 were appended with defaults that route Env 1 into them, so
an untouched patch plays exactly as before the knobs existed; removing one of
those routes stores `src 0, dst -1, amt 0` explicitly. The gain all sounding
sources share is applied after the filters, the differences in front of them. A
voice lives until the envelopes on its amps finish; an amp with no envelope
(an LFO, or just the knob) closes over 10 ms at note-off.

## Monitor (Float32, 1024 slots) for the UI
0 active voices · 1 newest pitch · 2–11 Env 1–10 value · 12–21 LFO value (−1..1)
· 22–31 LFO phase 0..1 · 32–41 Env time position (0..5: stage index + fraction:
0 delay,1 attack,2 hold,3 decay,4 sustain,5 release, −1 idle) · 42–44 modulated
WT position A/B/C · 45–47 sample playhead A/B/C 0..1 · 48,49 modulated cutoff
norm F1/F2 · 50 arp step · 51/52 output peak L/R · 64–191 current Osc A
waveform after warp (one cycle, 128 pts) · 192–319 B · 320–447 C · 448–575
Filter 1 magnitude response dB (20 Hz–20 kHz log, 128 pts) · 576–703 Filter 2 ·
704–1023 output scope.

## Integration
inst Y.Map gains `data` (Y.Map<string>). Browser params/data go live over the
worklet port; desktop params use the param fast path, data changes rebuild.
Live MIDI (bend, wheel, aftertouch, expression, sustain, MPE) writes the `k_*`
params straight to the engine without touching the document.

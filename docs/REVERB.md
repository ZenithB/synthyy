# Reverb

Effect type `reverb`. `mode` 0 (Classic) is the original reverb, untouched:
projects saved before the other types existed have no `mode` key and sound the
same. Every other type is one Rust DSP, `crates/sf-dsp/src/fx/space`, linked by
the desktop app and compiled to `public/space.wasm` for the browser (live and
export). After touching it run `npm run space`; the web build fails if stale.

The controls follow the published manuals of two kinds of unit: a creative
reverb with a feedback predelay in front of three algorithms, and tape echo into
a plate or an echo chamber. Code, impulses, names and presets are original; no
vendor audio is used.

## Types
| mode | | how |
|---|---|---|
| 1 Room, 2 Hall | early reflections + 16-line loop | `tank.rs` |
| 3 Nebula | the same loop inside the predelay's feedback | `mod.rs` |
| 4 Plate (4), 5 Chamber (3), 6 Real space (9) | convolution with a computed impulse | `ir.rs`, `conv.rs` |
| 7 Impulse file | convolution with the user's file (fx `sampleId`) | |

## Signal path
in + feedback -> drive -> low/high cut -> predelay (wow) -> reverb -> treble ->
width -> duck -> mix. `verb` balances the bare echoes against the reverb.
Feedback at 100% repeats for ever; a limiter holds its level.
Freeze (Room, Hall): input shut, loop gain exactly 1, lines on whole samples.

## Impulses
Reflections of a box room (mirror images) or dense noise or a spring model, split
into 8 bands, each with its own decay, start and level. Rebuilt in slices on the
audio thread and faded in; desktop graph builds and exports finish it up front.
10 s maximum. Loudness is matched on pink noise.

## Damping types (`damp.rs`)
Each gives lows, mids and highs a share of the Decay time. The loop turns that
into filters, the impulse builder into band decay times, so a type acts the same
everywhere, on a loaded file too. `DecayView` in ReverbCard.tsx mirrors the table.

## Rules
Params are append-only: `schema.ts`, `registry.rs` and `space::PARAMS` must
agree (tests check). List entries are saved as numbers: append only. On desktop
a type change re-pushes the project, because its memory is set up at graph build.

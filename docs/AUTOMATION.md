# Automation

Points are `{t, v}`: ticks, and 0..1 along the parameter's own curve. A clip
keeps its envelopes in `env` (t from the clip's start, loops with it); a track
keeps its arrangement lanes in `auto` (t in song time); the master's are in
`masterAuto`. A clip's envelope wins over the lane while that clip plays.

Keys are `dest|id|param`: `inst||cutoff`, `fx|<fxId>|mix`, `mix||gain`,
`macro||<n>`, `midi|<id>|rate`, `lfo|<id>|hz`, and `send|<busId>|lvl` for one
bus's send knob (`send||A`/`send||B` are the older built-in pair).

## Play-in (Ctrl+Alt+Shift, `src/state/playin.ts`)
The document setters offer every move to the recorder first, so knobs, faders,
graphs and mapped MIDI controls all record, in both engines. During a take the
old curve is lifted out and the plain parameter follows the hand; on release the
plain value is restored and the merged curve is written as one undo step.
`src/audio/autorec.ts` holds the pure part: thinning and punch-in.

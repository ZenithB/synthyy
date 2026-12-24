// Velcro — wavetable synthesizer: the parameter contract.
//
// This list is the single source for the UI, automation/LFO/macro/MIDI-learn
// addressing AND the DSP: scripts/gen-velcro.mjs generates the Rust tables
// from it (sf-dsp inst/velcro/params.rs, sf-project velcro_params.rs).
//
// APPEND ONLY. A parameter's index in VELCRO_PARAMS is what the mod matrix
// stores as its destination (`m*_dst`), and enum values (warp, filter, fx,
// source…) are stored as indices, so nothing may be reordered or removed.
//
// Projects store only non-default values (absent = def).

import type { ParamSpec } from '../schema'

const pct = (v: number) => `${Math.round(v * 100)}%`
const sec = (v: number) => (v < 1 ? `${v < 0.01 ? (v * 1000).toFixed(1) : Math.round(v * 1000)}ms` : `${v.toFixed(2)}s`)
const hz = (v: number) => (v >= 1000 ? `${(v / 1000).toFixed(1)}k` : `${v < 10 ? v.toFixed(2) : Math.round(v)}Hz`)
const db = (v: number) => `${v > 0 ? '+' : ''}${v.toFixed(1)}dB`
const bi = (v: number) => `${v > 0 ? '+' : ''}${Math.round(v * 100)}%`
const st = (v: number) => `${v > 0 ? '+' : ''}${Math.round(v)}`

export type VSpec = ParamSpec & {
  /** submenu it is filed under in modulation/automation menus */
  group: string
  /** can't be a modulation destination (structural: types, on/off, routing) */
  fixed?: boolean
}

export const V_OSC = 3, V_ENV = 10, V_LFO = 10, V_FILT = 2, V_MACRO = 8, V_MATRIX = 53, V_FX = 10
/** Slots 49–53 were appended later: they start as "Env 1 → Amp" of each source. */
const V_MATRIX_1 = 48
export const OSC_NAMES = ['A', 'B', 'C']

export const OSC_TYPES = ['Wavetable', 'Sample', 'Multisample', 'Granular', 'Spectral']
/** Index WT_CUSTOM uses the osc's sample slot as a table of 2048-sample cycles. */
export const WAVETABLES = [
  'Basic Shapes', 'Saw Stack', 'Pulse Width', 'Sync Sweep', 'Harmonic Climb', 'Odd to Even', 'Vowel Walk', 'Drawbars',
  'Bell Partials', 'FM Ratios', 'FM Depth', 'Phase Bend', 'Folded Sine', 'Bit Steps', 'Frozen Noise', 'Comb Teeth',
  'Spectral Tilt', 'Resonant Saw', 'Digital Grit', 'Glass Choir', 'Metal Plate', 'Stepped Pulse', 'Chirp', 'Growler',
]
export const WT_CUSTOM = WAVETABLES.length
export const WARPS = [
  'Off', 'Sync', 'Bend +', 'Bend -', 'Bend +/-', 'PWM', 'Asym +', 'Asym -', 'Asym +/-', 'Flip', 'Mirror',
  'Remap 1', 'Remap 2', 'Remap 3', 'Remap 4', 'Quantize', 'Odd/Even', 'LPF', 'HPF',
  'Tube', 'Soft Clip', 'Hard Clip', 'Diode 1', 'Diode 2', 'Linear Fold', 'Sine Fold', 'Zero-Square', 'Asym Shape', 'Rectify', 'Sine Shaper', 'Stomp Box', 'Tape', 'Soft Sat',
  'FM (A)', 'FM (B)', 'FM (C)', 'FM (Noise)', 'FM (Sub)', 'FM (Filter 1)', 'FM (Filter 2)',
  'PD (A)', 'PD (B)', 'PD (C)', 'PD (Noise)', 'PD (Sub)', 'PD (Filter 1)', 'PD (Filter 2)',
  'AM (A)', 'AM (B)', 'AM (C)', 'AM (Noise)', 'AM (Sub)',
  'RM (A)', 'RM (B)', 'RM (C)', 'RM (Noise)', 'RM (Sub)',
]
export const UNI_MODES = ['Linear', 'Super', 'Exp', 'Inverse', 'Random', 'Harmonic', 'Semitone']
export const UNI_STACKS = ['Off', '12 (1x)', '12 (2x)', '12 (3x)', '12+7 (1x)', '12+7 (2x)', '12+7 (3x)', 'Center -12', 'Center -24']
export const LOOP_MODES = ['Off', 'Forward', 'Back', 'Ping-Pong', 'Forward (release)', 'Manual']
export const SUB_WAVES = ['Sine', 'Round Rect', 'Triangle', 'Saw', 'Square', 'Pulse']
export const NOISE_TYPES = ['White', 'Pink', 'Brown', 'Blue', 'Vinyl', 'Digital', 'Sample']
export const ROUTES = ['Filter 1', 'Filter 2', 'Filters 1+2', 'Main', 'Direct', 'Bus 1', 'Bus 2', 'None']
/** Filter outputs: Filter 1 may feed Filter 2 (series). */
export const FILT_ROUTES = ['Main', 'Filter 2', 'Direct', 'Bus 1', 'Bus 2', 'None']

export const FILTERS = [
  'Ladder LP 6', 'Ladder LP 12', 'Ladder LP 18', 'Ladder LP 24',
  'LP 6', 'LP 12', 'LP 18', 'LP 24', 'HP 6', 'HP 12', 'HP 18', 'HP 24',
  'BP 12', 'BP 24', 'Peak 12', 'Peak 24', 'Notch 12', 'Notch 24',
  'LP+HP', 'LP+BP', 'LP+Peak', 'LP+Notch', 'HP+BP', 'HP+Peak', 'HP+Notch', 'BP+Peak', 'BP+Notch', 'Peak+Peak', 'Peak+Notch', 'Notch+Notch', 'LP+LP',
  'Morph LP-BP-HP', 'Morph LP-Peak-HP', 'Morph LP-Notch-HP', 'Morph BP-Peak-Notch',
  'Comb LP', 'Comb HP', 'Comb BP', 'Flange LP', 'Flange HP', 'Flange BP', 'Phase LP', 'Phase HP', 'Phase BP',
  'Low EQ 6', 'Low EQ 12', 'Band EQ 12', 'High EQ 6', 'High EQ 12',
  'Ring Mod', 'Ring Mod x2', 'Samp Hold', 'Samp Hold -', 'Combs', 'Allpasses', 'Reverb',
  'Gallic LP', 'Zero-Delay LP', 'Add Bass', 'Vowel I', 'Vowel II', 'Vowel III', 'Band Reject',
  'Dist Comb 1 LP', 'Dist Comb 1 BP', 'Dist Comb 2 LP', 'Dist Comb 2 BP', 'Scream LP', 'Scream BP',
  'Buzz', 'DJ Sweep', 'Diffusor', 'Clean Ladder', 'Acid Ladder', 'Diode Ladder', 'Dirty Ladder', 'Comb 2', 'Multimode', 'Module BP',
]
/** What the filter's Var knob does, by filter index. */
export function filterVarLabel(type: number): string {
  const n = FILTERS[type] ?? ''
  if (type <= 17) return 'Fat'
  if (type <= 30) return 'Freq 2'
  if (n.startsWith('Morph') || n === 'Buzz' || n === 'Multimode') return 'Morph'
  if (type <= 43) return n.endsWith('BP') ? 'Width' : 'Damp Hz'
  if (n.includes('EQ')) return 'Gain'
  if (n === 'Ring Mod x2') return 'Spread'
  if (['Combs', 'Allpasses', 'Reverb'].includes(n)) return 'Damp'
  if (n === 'Gallic LP') return 'Bite'
  if (n === 'Add Bass') return 'Thru'
  if (n.startsWith('Vowel')) return 'Formant'
  if (n === 'Band Reject') return 'Width'
  if (n.startsWith('Dist Comb')) return 'Comb Hz'
  if (n.startsWith('Scream')) return 'Scream'
  if (n === 'Diffusor') return 'Stages'
  if (n === 'Dirty Ladder') return 'Pain'
  if (n === 'Comb 2') return 'Freq 2'
  return n.endsWith('Ladder') ? 'Smooth' : 'Var'
}

export const LFO_TYPES = ['Shape', 'Path', 'Chaos: Lorenz', 'Chaos: Rossler', 'S&H']
/** Drawn = the points in data key `lfo<n>`. */
export const LFO_SHAPES = ['Sine', 'Triangle', 'Saw Up', 'Saw Down', 'Square', 'Steps 8', 'Drawn']
export const LFO_TRIGS = ['Retrig', 'Envelope', 'Free']
export const LFO_DIVISIONS = ['8 bar', '4 bar', '2 bar', '1 bar', '1/2', '1/4', '1/8', '1/16', '1/32', '1/2.', '1/4.', '1/8.', '1/16.', '1/2T', '1/4T', '1/8T', '1/16T']
/** Length of each LFO_DIVISIONS entry in quarter notes (mirrored in the DSP). */
export const DIV_BEATS = [32, 16, 8, 4, 2, 1, 0.5, 0.25, 0.125, 3, 1.5, 0.75, 0.375, 4 / 3, 2 / 3, 1 / 3, 1 / 6]

export const SOURCES = [
  'None',
  ...Array.from({ length: 10 }, (_, i) => `Env ${i + 1}`),        // 1–10
  ...Array.from({ length: 10 }, (_, i) => `LFO ${i + 1}`),        // 11–20
  ...Array.from({ length: 10 }, (_, i) => `LFO ${i + 1} Y`),      // 21–30 second output of Path / Chaos
  ...Array.from({ length: 8 }, (_, i) => `Macro ${i + 1}`),       // 31–38
  'Velocity', 'Note', 'Mod Wheel', 'Pitch Bend', 'Aftertouch', 'Poly Aftertouch', 'MPE X', 'MPE Y', 'Expression', 'Release Velocity', // 39–48
  'Random 1', 'Random 2', 'Random (each dest)', 'Alternate 1', 'Alternate 2', 'Voice Index', 'Active Voices', // 49–55
  'Osc A', 'Osc B', 'Osc C', 'Sub', 'Noise', 'Filter 1', 'Filter 2', 'Fixed',   // 56–63
]

/** Effects: name + what each generic knob p1…p6 means (all stored 0..1). */
export type VFx = { name: string; p: { label: string; def: number; fmt?: (n: number) => string; steps?: string[] }[] }
const lin = (a: number, b: number, f: (v: number) => string) => (n: number) => f(a + (b - a) * n)
const log = (a: number, b: number, f: (v: number) => string) => (n: number) => f(a * Math.pow(b / a, n))
export const FX_DIST = ['Tube', 'Soft Clip', 'Hard Clip', 'Diode', 'Linear Fold', 'Sine Fold', 'Rectify', 'Tape', 'Fuzz', 'Downsample', 'Bit Crush']
export const VFX: VFx[] = [
  { name: 'Off', p: [] },
  { name: 'Distortion', p: [{ label: 'Type', def: 0, steps: FX_DIST }, { label: 'Drive', def: 0.4, fmt: lin(0, 48, db) }, { label: 'Tone', def: 1, fmt: log(200, 20000, hz) }, { label: 'Low Cut', def: 0, fmt: log(20, 2000, hz) }, { label: 'Output', def: 0.5, fmt: lin(-24, 24, db) }] },
  { name: 'Filter', p: [{ label: 'Type', def: 7 / (FILTERS.length - 1), steps: FILTERS }, { label: 'Cutoff', def: 0.7, fmt: log(20, 20000, hz) }, { label: 'Reso', def: 0.2, fmt: pct }, { label: 'Drive', def: 0, fmt: pct }, { label: 'Var', def: 0, fmt: pct }] },
  { name: 'EQ', p: [{ label: 'Low', def: 0.5, fmt: lin(-18, 18, db) }, { label: 'Low Hz', def: 0.4, fmt: log(30, 800, hz) }, { label: 'Mid', def: 0.5, fmt: lin(-18, 18, db) }, { label: 'Mid Hz', def: 0.5, fmt: log(200, 8000, hz) }, { label: 'High', def: 0.5, fmt: lin(-18, 18, db) }, { label: 'High Hz', def: 0.5, fmt: log(1500, 16000, hz) }] },
  { name: 'Compressor', p: [{ label: 'Threshold', def: 0.6, fmt: lin(-60, 0, db) }, { label: 'Ratio', def: 0.3, fmt: log(1, 20, v => `${v.toFixed(1)}:1`) }, { label: 'Attack', def: 0.4, fmt: log(0.0003, 0.2, sec) }, { label: 'Release', def: 0.4, fmt: log(0.01, 1, sec) }, { label: 'Makeup', def: 0, fmt: lin(0, 30, db) }] },
  { name: 'Multiband', p: [{ label: 'Depth', def: 0.5, fmt: pct }, { label: 'Low', def: 0.5, fmt: lin(-12, 12, db) }, { label: 'Mid', def: 0.5, fmt: lin(-12, 12, db) }, { label: 'High', def: 0.5, fmt: lin(-12, 12, db) }, { label: 'Time', def: 0.5, fmt: pct }] },
  { name: 'Chorus', p: [{ label: 'Rate', def: 0.35, fmt: log(0.05, 10, hz) }, { label: 'Depth', def: 0.4, fmt: pct }, { label: 'Delay', def: 0.3, fmt: lin(1, 30, v => `${v.toFixed(1)}ms`) }, { label: 'Feedback', def: 0, fmt: pct }, { label: 'Low Pass', def: 1, fmt: log(500, 20000, hz) }] },
  { name: 'Flanger', p: [{ label: 'Rate', def: 0.25, fmt: log(0.02, 10, hz) }, { label: 'Depth', def: 0.7, fmt: pct }, { label: 'Feedback', def: 0.6, fmt: pct }, { label: 'Stereo', def: 0.5, fmt: pct }] },
  { name: 'Phaser', p: [{ label: 'Rate', def: 0.25, fmt: log(0.02, 10, hz) }, { label: 'Depth', def: 0.6, fmt: pct }, { label: 'Center', def: 0.45, fmt: log(80, 8000, hz) }, { label: 'Feedback', def: 0.5, fmt: pct }, { label: 'Stereo', def: 0.5, fmt: pct }, { label: 'Poles', def: 0.5, steps: ['4', '6', '8', '12'] }] },
  { name: 'Delay', p: [{ label: 'Time', def: 0.75, steps: ['1/32', '1/16T', '1/16', '1/16.', '1/8T', '1/8', '1/8.', '1/4T', '1/4', '1/4.', '1/2', '1 bar'] }, { label: 'Feedback', def: 0.35, fmt: pct }, { label: 'Mode', def: 0, steps: ['Stereo', 'Ping-Pong', 'Tap > Delay'] }, { label: 'Offset', def: 0.5, fmt: lin(-50, 50, v => `${v.toFixed(0)}%`) }, { label: 'Low Cut', def: 0.2, fmt: log(20, 2000, hz) }, { label: 'High Cut', def: 0.8, fmt: log(500, 20000, hz) }] },
  { name: 'Reverb', p: [{ label: 'Type', def: 0, steps: ['Plate', 'Hall', 'Room', 'Shimmer'] }, { label: 'Size', def: 0.5, fmt: pct }, { label: 'Decay', def: 0.5, fmt: log(0.2, 20, sec) }, { label: 'Pre-Delay', def: 0, fmt: lin(0, 250, v => `${v.toFixed(0)}ms`) }, { label: 'Damp', def: 0.4, fmt: pct }, { label: 'Low Cut', def: 0.2, fmt: log(20, 1000, hz) }] },
  { name: 'Hyper', p: [{ label: 'Rate', def: 0.4, fmt: pct }, { label: 'Detune', def: 0.3, fmt: pct }, { label: 'Voices', def: 0.5, steps: ['1', '2', '3', '4', '5', '6', '7'] }, { label: 'Dimension', def: 0.3, fmt: pct }, { label: 'Dim Mix', def: 0, fmt: pct }] },
  { name: 'Bode Shifter', p: [{ label: 'Shift', def: 0.5, fmt: n => { const x = n * 2 - 1; return `${(Math.sign(x) * Math.pow(Math.abs(x), 3) * 2000).toFixed(1)}Hz` } }, { label: 'Feedback', def: 0, fmt: pct }, { label: 'Delay', def: 0, fmt: lin(0, 500, v => `${v.toFixed(0)}ms`) }, { label: 'Stereo', def: 0, fmt: pct }] },
  { name: 'Convolve', p: [{ label: 'Space', def: 0, steps: ['Small Room', 'Tube', 'Spring', 'Cabinet', 'Metal Tank', 'Dark Hall', 'Reverse', 'Gated'] }, { label: 'Length', def: 0.6, fmt: pct }, { label: 'Pre-Delay', def: 0, fmt: lin(0, 200, v => `${v.toFixed(0)}ms`) }, { label: 'Low Cut', def: 0.2, fmt: log(20, 1000, hz) }, { label: 'High Cut', def: 0.9, fmt: log(500, 20000, hz) }] },
  { name: 'Utility', p: [{ label: 'Gain', def: 0.5, fmt: lin(-24, 24, db) }, { label: 'Pan', def: 0.5, fmt: lin(-1, 1, bi) }, { label: 'Width', def: 0.5, fmt: lin(0, 2, pct) }, { label: 'Mono Below', def: 0, fmt: n => (n <= 0 ? 'Off' : hz(20 * Math.pow(25, n))) }, { label: 'Phase', def: 0, steps: ['Normal', 'Flip L', 'Flip R', 'Flip Both'] }] },
]
export const FX_BUSES = ['Main', 'Bus 1', 'Bus 2']
/** Splitters: which part of the signal a slot processes; the rest passes by. */
export const FX_BANDS = ['Full', 'Low', 'Mid band', 'High', 'Mid (M)', 'Side (S)']

export const ARP_SHAPES = ['Up', 'Down', 'Up-Down', 'Down-Up', 'Converge', 'Diverge', 'As Played', 'Random', 'Chord', 'Pattern']
export const STEAL_MODES = ['Oldest', 'Newest', 'Lowest', 'Highest', 'Quietest']

const P: VSpec[] = []
const add = (group: string, key: string, label: string, min: number, max: number, def: number, x: Partial<VSpec> = {}) =>
  P.push({ key, label: `${group} ${label}`, group, min, max, def, ...x })
const sw = (group: string, key: string, label: string, steps: string[], def = 0, x: Partial<VSpec> = {}) =>
  add(group, key, label, 0, steps.length - 1, def, { int: true, steps, fixed: true, ...x })
const onOff = ['Off', 'On']

// ---- oscillators: keys a_* b_* c_* (same order for each) ----
OSC_NAMES.forEach((N, o) => {
  const g = `Osc ${N}`, k = N.toLowerCase() + '_'
  sw(g, k + 'on', 'On', onOff, o === 0 ? 1 : 0)
  sw(g, k + 'type', 'Type', OSC_TYPES)
  sw(g, k + 'wt', 'Table', [...WAVETABLES, 'Custom'])
  add(g, k + 'pos', 'WT Pos', 0, 1, 0, { fmt: v => `${Math.round(v * 255) + 1}` })
  add(g, k + 'oct', 'Octave', -4, 4, 0, { int: true, fmt: st })
  add(g, k + 'semi', 'Semi', -12, 12, 0, { int: true, fmt: st })
  add(g, k + 'fine', 'Fine', -100, 100, 0, { fmt: v => `${st(v)}ct` })
  add(g, k + 'crs', 'Coarse', -64, 64, 0, { fmt: v => `${v > 0 ? '+' : ''}${v.toFixed(2)}st` })
  sw(g, k + 'trk', 'Key Track', onOff, 1)
  add(g, k + 'level', 'Level', 0, 1, 0.75, { fmt: pct })
  add(g, k + 'pan', 'Pan', -1, 1, 0, { fmt: bi })
  add(g, k + 'phase', 'Phase', 0, 1, 0, { fmt: v => `${Math.round(v * 360)}°` })
  add(g, k + 'rand', 'Rand Phase', 0, 1, 1, { fmt: pct })
  add(g, k + 'uni', 'Unison', 1, 16, 1, { int: true, fmt: v => `${Math.round(v)}` })
  add(g, k + 'det', 'Detune', 0, 1, 0.25, { fmt: pct })
  add(g, k + 'blend', 'Blend', 0, 1, 0.75, { fmt: pct })
  sw(g, k + 'umode', 'Unison Tuning', UNI_MODES)
  sw(g, k + 'ustk', 'Unison Stack', UNI_STACKS)
  add(g, k + 'uwid', 'Unison Width', 0, 1, 1, { fmt: pct })
  add(g, k + 'urng', 'Unison Range', 0.1, 48, 2, { exp: true, fmt: v => `${v.toFixed(1)}st` })
  add(g, k + 'uwt', 'Unison WT Spread', 0, 1, 0, { fmt: pct })
  add(g, k + 'uw1', 'Unison Warp 1 Spread', 0, 1, 0, { fmt: pct })
  add(g, k + 'uw2', 'Unison Warp 2 Spread', 0, 1, 0, { fmt: pct })
  for (const w of [1, 2]) {
    sw(g, `${k}w${w}`, `Warp ${w}`, WARPS)
    add(g, `${k}w${w}a`, `Warp ${w} Amount`, 0, 1, 0, { fmt: pct })
    add(g, `${k}w${w}v`, `Warp ${w} Var`, 0, 1, 0, { fmt: pct })
    sw(g, `${k}w${w}k`, `Warp ${w} FM Kind`, ['Thru-Zero', 'Exp', 'Linear'])
  }
  // sample / multisample / granular / spectral
  add(g, k + 'root', 'Root Note', 0, 127, 60, { int: true, fixed: true, fmt: v => `${Math.round(v)}` })
  add(g, k + 'st', 'Start', 0, 1, 0, { fmt: pct })
  add(g, k + 'en', 'End', 0, 1, 1, { fmt: pct })
  sw(g, k + 'loop', 'Loop', LOOP_MODES, 1)
  add(g, k + 'ls', 'Loop Start', 0, 1, 0, { fmt: pct })
  add(g, k + 'le', 'Loop End', 0, 1, 1, { fmt: pct })
  add(g, k + 'xf', 'Loop Crossfade', 0, 1, 0.05, { fmt: pct })
  add(g, k + 'scan', 'Scan Rate', -4, 4, 1, { fmt: v => `${v.toFixed(2)}x` })
  add(g, k + 'spos', 'Scan Position', 0, 1, 0, { fmt: pct })
  add(g, k + 'gden', 'Grain Density', 1, 200, 25, { exp: true, fmt: hz })
  add(g, k + 'glen', 'Grain Length', 0.005, 0.5, 0.08, { exp: true, fmt: sec })
  add(g, k + 'gwin', 'Grain Window', 0, 1, 0.5, { fmt: pct })
  add(g, k + 'grp', 'Grain Rand Position', 0, 1, 0.05, { fmt: pct })
  add(g, k + 'grt', 'Grain Rand Pitch', 0, 24, 0, { fmt: v => `${v.toFixed(1)}st` })
  add(g, k + 'grn', 'Grain Rand Pan', 0, 1, 0.3, { fmt: pct })
  add(g, k + 'grv', 'Grain Reverse', 0, 1, 0, { fmt: pct })
  add(g, k + 'slo', 'Spectral Low Cut', 0, 1, 0, { fmt: log(20, 20000, hz) })
  add(g, k + 'shi', 'Spectral High Cut', 0, 1, 1, { fmt: log(20, 20000, hz) })
  add(g, k + 'sshf', 'Spectral Shift', -24, 24, 0, { fmt: v => `${v.toFixed(1)}st` })
  add(g, k + 'sblr', 'Spectral Blur', 0, 1, 0, { fmt: pct })
  // routing
  sw(g, k + 'rt', 'Route', ROUTES)
  add(g, k + 'b1', 'Send Bus 1', 0, 1, 0, { fmt: pct })
  add(g, k + 'b2', 'Send Bus 2', 0, 1, 0, { fmt: pct })
})
// ---- sub, noise ----
sw('Sub', 's_on', 'On', onOff)
sw('Sub', 's_wave', 'Wave', SUB_WAVES)
add('Sub', 's_oct', 'Octave', -4, 4, -1, { int: true, fmt: st })
add('Sub', 's_crs', 'Coarse', -64, 64, 0, { fmt: v => `${v.toFixed(2)}st` })
add('Sub', 's_level', 'Level', 0, 1, 0.6, { fmt: pct })
add('Sub', 's_pan', 'Pan', -1, 1, 0, { fmt: bi })
sw('Sub', 's_rt', 'Route', ROUTES, 4)
add('Sub', 's_b1', 'Send Bus 1', 0, 1, 0, { fmt: pct })
add('Sub', 's_b2', 'Send Bus 2', 0, 1, 0, { fmt: pct })
sw('Noise', 'n_on', 'On', onOff)
sw('Noise', 'n_type', 'Type', NOISE_TYPES)
add('Noise', 'n_col', 'Color / Pitch', 0, 1, 0.5, { fmt: pct })
sw('Noise', 'n_trk', 'Key Track', onOff)
sw('Noise', 'n_one', 'One Shot', onOff)
add('Noise', 'n_level', 'Level', 0, 1, 0.3, { fmt: pct })
add('Noise', 'n_pan', 'Pan', -1, 1, 0, { fmt: bi })
sw('Noise', 'n_rt', 'Route', ROUTES)
add('Noise', 'n_b1', 'Send Bus 1', 0, 1, 0, { fmt: pct })
add('Noise', 'n_b2', 'Send Bus 2', 0, 1, 0, { fmt: pct })
// ---- filters: f1_* f2_* ----
for (const f of [1, 2]) {
  const g = `Filter ${f}`, k = `f${f}_`
  sw(g, k + 'on', 'On', onOff)
  sw(g, k + 'type', 'Type', FILTERS, 3)
  add(g, k + 'cut', 'Cutoff', 20, 20000, 1000, { exp: true, fmt: hz })
  add(g, k + 'res', 'Resonance', 0, 1, 0.1, { fmt: pct })
  add(g, k + 'drv', 'Drive', 0, 1, 0, { fmt: pct })
  add(g, k + 'var', 'Var', 0, 1, 0, { fmt: pct })
  add(g, k + 'mix', 'Mix', 0, 1, 1, { fmt: pct })
  add(g, k + 'key', 'Key Track', 0, 1, 0, { fmt: pct })
  add(g, k + 'level', 'Level', 0, 1, 1, { fmt: pct })
  add(g, k + 'pan', 'Pan', -1, 1, 0, { fmt: bi })
  sw(g, k + 'rt', 'Route', FILT_ROUTES)
  add(g, k + 'b1', 'Send Bus 1', 0, 1, 0, { fmt: pct })
  add(g, k + 'b2', 'Send Bus 2', 0, 1, 0, { fmt: pct })
}
// ---- envelopes: e1_* … e10_* (Env 1 = amplitude unless reassigned) ----
for (let i = 1; i <= V_ENV; i++) {
  const g = `Env ${i}`, k = `e${i}_`
  add(g, k + 'dly', 'Delay', 0, 4, 0, { fmt: sec })
  add(g, k + 'a', 'Attack', 0.0005, 16, 0.0005, { exp: true, fmt: sec })
  add(g, k + 'h', 'Hold', 0, 4, 0, { fmt: sec })
  add(g, k + 'd', 'Decay', 0.001, 32, 1, { exp: true, fmt: sec })
  add(g, k + 's', 'Sustain', 0, 1, i === 1 ? 1 : 0, { fmt: pct })
  add(g, k + 'r', 'Release', 0.001, 32, 0.015, { exp: true, fmt: sec })
  add(g, k + 'ac', 'Attack Curve', -1, 1, 0, { fmt: bi })
  add(g, k + 'dc', 'Decay Curve', -1, 1, 0.6, { fmt: bi })
  add(g, k + 'rc', 'Release Curve', -1, 1, 0.6, { fmt: bi })
  sw(g, k + 'leg', 'Legato Inverted', onOff)
}
// ---- LFOs: l1_* … l10_* ----
for (let i = 1; i <= V_LFO; i++) {
  const g = `LFO ${i}`, k = `l${i}_`
  sw(g, k + 'type', 'Type', LFO_TYPES)
  sw(g, k + 'shape', 'Shape', LFO_SHAPES, 1)
  sw(g, k + 'trig', 'Trigger', LFO_TRIGS)
  sw(g, k + 'sync', 'Tempo Sync', onOff, 1)
  add(g, k + 'rate', 'Rate', 0.01, 100, 1, { exp: true, fmt: hz })
  add(g, k + 'div', 'Division', 0, LFO_DIVISIONS.length - 1, 5, { int: true, steps: LFO_DIVISIONS })
  add(g, k + 'phase', 'Phase', 0, 1, 0, { fmt: v => `${Math.round(v * 360)}°` })
  add(g, k + 'dly', 'Delay', 0, 4, 0, { fmt: sec })
  add(g, k + 'rise', 'Rise', 0, 4, 0, { fmt: sec })
  add(g, k + 'smth', 'Smooth', 0, 1, 0, { fmt: pct })
  sw(g, k + 'mono', 'Mono (shared by all voices)', onOff)
}
for (let i = 1; i <= V_MACRO; i++) add('Macros', `mc${i}`, `${i}`, 0, 1, 0, { fmt: pct })
// ---- mod matrix: m1_* … m48_* ----
const slot = (i: number, src = 0, dst = -1, amt = 0) => {
  const g = `Matrix ${i}`, k = `m${i}_`
  sw(g, k + 'src', 'Source', SOURCES, src)
  add(g, k + 'dst', 'Destination', -1, 1999, dst, { int: true, fixed: true })
  add(g, k + 'amt', 'Amount', -1, 1, amt, { fmt: bi })
  sw(g, k + 'pol', 'Polarity', ['Unipolar', 'Bipolar'])
  add(g, k + 'crv', 'Curve', -1, 1, 0, { fmt: bi })
  sw(g, k + 'aux', 'Aux Source', SOURCES)
  sw(g, k + 'inv', 'Aux Invert', onOff)
  sw(g, k + 'on', 'Enabled', onOff, 1)
}
for (let i = 1; i <= V_MATRIX_1; i++) slot(i)
// ---- effects: x1_* … x10_*, processed in slot order within each bus ----
for (let i = 1; i <= V_FX; i++) {
  const g = `FX ${i}`, k = `x${i}_`
  sw(g, k + 'type', 'Type', VFX.map(f => f.name))
  sw(g, k + 'on', 'On', onOff, 1)
  sw(g, k + 'bus', 'Bus', FX_BUSES)
  sw(g, k + 'band', 'Band', FX_BANDS)
  add(g, k + 'mix', 'Mix', 0, 1, 1, { fmt: pct })
  for (let p = 1; p <= 6; p++) add(g, k + 'p' + p, `Param ${p}`, 0, 1, 0.5, { fmt: pct })
}
add('FX', 'x_lo', 'Split Low', 40, 1000, 200, { exp: true, fmt: hz })
add('FX', 'x_hi', 'Split High', 800, 12000, 2500, { exp: true, fmt: hz })
add('FX', 'b1_level', 'Bus 1 Level', 0, 1, 0.75, { fmt: pct })
add('FX', 'b2_level', 'Bus 2 Level', 0, 1, 0.75, { fmt: pct })
sw('FX', 'b1_to', 'Bus 1 Out', ['Main', 'Direct'])
sw('FX', 'b2_to', 'Bus 2 Out', ['Main', 'Direct'])
// ---- voicing / global ----
add('Global', 'g_vol', 'Master', 0, 1, 0.7, { fmt: pct })
add('Global', 'g_tune', 'Tune', -100, 100, 0, { fmt: v => `${st(v)}ct` })
add('Global', 'g_poly', 'Polyphony', 1, 16, 8, { int: true, fixed: true, fmt: v => `${Math.round(v)}` })
sw('Global', 'g_mono', 'Mono', onOff)
sw('Global', 'g_leg', 'Legato', onOff)
sw('Global', 'g_same', 'One Voice Per Note', onOff)
sw('Global', 'g_steal', 'Voice Steal', STEAL_MODES)
add('Global', 'g_porta', 'Portamento', 0, 4, 0, { fmt: sec })
add('Global', 'g_pcrv', 'Portamento Curve', -1, 1, 0, { fmt: bi })
sw('Global', 'g_palw', 'Portamento Always', onOff)
sw('Global', 'g_pscl', 'Portamento Scaled', onOff)
add('Global', 'g_bup', 'Bend Up', 0, 48, 2, { int: true, fixed: true, fmt: st })
add('Global', 'g_bdn', 'Bend Down', 0, 48, 2, { int: true, fixed: true, fmt: st })
add('Global', 'g_rpan', 'Random Pan', 0, 1, 0, { fmt: pct })
add('Global', 'g_rdet', 'Random Detune', 0, 100, 0, { fmt: v => `${v.toFixed(0)}ct` })
add('Global', 'g_rcut', 'Random Cutoff', 0, 1, 0, { fmt: pct })
add('Global', 'g_renv', 'Random Envelopes', 0, 1, 0, { fmt: pct })
add('Global', 'g_escl', 'Envelope Time Scale', 0.1, 10, 1, { exp: true, fmt: v => `${v.toFixed(2)}x` })
add('Global', 'g_lscl', 'LFO Rate Scale', 0.1, 10, 1, { exp: true, fmt: v => `${v.toFixed(2)}x` })
sw('Global', 'g_os', 'Quality', ['Normal', '2x Oversampling'])
add('Global', 'g_vamp', 'Velocity to Volume', 0, 1, 0.6, { fmt: pct })
// ---- arpeggiator (custom step patterns in data keys arp0…arp11) ----
sw('Arp', 'r_on', 'On', onOff)
sw('Arp', 'r_slot', 'Slot', Array.from({ length: 12 }, (_, i) => `${i + 1}`))
sw('Arp', 'r_shape', 'Shape', ARP_SHAPES)
add('Arp', 'r_div', 'Rate', 0, LFO_DIVISIONS.length - 1, 7, { int: true, steps: LFO_DIVISIONS })
add('Arp', 'r_gate', 'Gate', 0.05, 2, 0.6, { fmt: pct })
add('Arp', 'r_swing', 'Swing', 0, 1, 0, { fmt: pct })
add('Arp', 'r_shift', 'Transpose', -24, 24, 12, { int: true, fmt: st })
add('Arp', 'r_range', 'Transpose Range', 1, 8, 1, { int: true, fmt: v => `${Math.round(v)}` })
add('Arp', 'r_rep', 'Repeats', 1, 8, 1, { int: true, fmt: v => `${Math.round(v)}` })
add('Arp', 'r_off', 'Offset', 0, 15, 0, { int: true, fmt: v => `${Math.round(v)}` })
add('Arp', 'r_prob', 'Chance', 0, 1, 1, { fmt: pct })
sw('Arp', 'r_latch', 'Latch', onOff)
add('Arp', 'r_vdec', 'Velocity Decay', 0, 1, 0, { fmt: pct })
add('Arp', 'r_vtgt', 'Velocity Target', 0, 1, 0.3, { fmt: pct })
sw('Arp', 'r_retr', 'Retrigger', ['Off', 'First Note', 'Every Note'], 1)
// ---- live MIDI (driven by the controller; also automatable). Packed ones
// carry a note: floor = note number, fraction / 0.999 = value 0..1 ----
add('MIDI', 'k_bend', 'Pitch Bend', -1, 1, 0, { fmt: bi })
add('MIDI', 'k_wheel', 'Mod Wheel', 0, 1, 0, { fmt: pct })
add('MIDI', 'k_at', 'Aftertouch', 0, 1, 0, { fmt: pct })
add('MIDI', 'k_expr', 'Expression', 0, 1, 1, { fmt: pct })
sw('MIDI', 'k_sus', 'Sustain Pedal', onOff)
add('MIDI', 'k_pz', 'Poly Aftertouch (packed)', 0, 128, 0, { fixed: true })
add('MIDI', 'k_px', 'MPE X (packed)', 0, 128, 0, { fixed: true })
add('MIDI', 'k_py', 'MPE Y (packed)', 0, 128, 0, { fixed: true })
add('MIDI', 'k_rvel', 'Release Velocity', 0, 1, 0.5, { fixed: true, fmt: pct })

// ---- amplifiers: one per source, moved by matrix slots 49–53 unless changed.
// Order = the DSP's source order ----
for (const [k, g] of [['a', 'Osc A'], ['b', 'Osc B'], ['c', 'Osc C'], ['n', 'Noise'], ['s', 'Sub']]) add(g, 'amp_' + k, 'Amp', 0, 1, 0, { fmt: pct })
for (let i = 1; i <= V_MATRIX - V_MATRIX_1; i++) slot(V_MATRIX_1 + i, 1, P.findIndex(s => s.key === 'amp_a') + i - 1, 1)

export const VELCRO_PARAMS: VSpec[] = P
export const V_INDEX: Record<string, number> = Object.fromEntries(P.map((s, i) => [s.key, i]))
export const vspec = (key: string): VSpec => P[V_INDEX[key]]

// ---- non-numeric state: inst.data (string map) ----
//   lfo1 … lfo10   drawn LFO points   "x,y,c;x,y,c;…"  x,y 0..1, c = curve −1..1 to the next point
//                  (Path type: x,y are the 2-D path points; outputs X = LFO n, Y = LFO n Y)
//   rm0 … rm5      Remap 1/2/4 graph for osc A w1, A w2, B w1, B w2, C w1, C w2 (same format)
//   velc, notec    velocity / note response graphs (same format)
//   arp0 … arp11   arp pattern slots: "on,semi,vel,gate;…" up to 32 steps
//   ms0 … ms2      multisample zones: "zone,root,lo,hi,vlo,vhi;…"
//   wtn0 … wtn2    number of 2048-sample cycles in the osc's Custom table
// ---- samples: inst.layers "pad.layer" → sample id, slot = pad × 4 + layer ----
//   osc o zone z (0–15) → slot o × 16 + z; Sample/Granular/Spectral/Custom table
//   use zone 0; noise sample → slot 48
export const V_NOISE_SLOT = 48
export const vSlotKey = (slot: number) => `${slot >> 2}.${slot & 3}`
export const vOscSlot = (osc: number, zone = 0) => osc * 16 + zone

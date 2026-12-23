// Velcro factory presets — all original, written in a small builder language.
// A preset is sparse: only non-default params, plus the string data it needs.

import {
  VELCRO_PARAMS, V_INDEX, VFX, FILTERS, V_FX, V_MATRIX, WAVETABLES, vspec,
} from './params'
import { rng } from './wt'

export const PRESET_CATS = ['Bass', 'Lead', 'Pad', 'Keys', 'Pluck', 'Arp/Seq', 'FX', 'Init'] as const
export type PresetCat = typeof PRESET_CATS[number]
export type VPatch = { params: Record<string, number>; data?: Record<string, string>; layers?: Record<string, string>; layerNames?: Record<string, string> }
export type VPreset = VPatch & { name: string; cat: PresetCat }

// ---------------- builder ----------------

type V = number | string   // a string is an option name of that param
type Opts = Record<string, V>
type B = { params: Record<string, number>; data: Record<string, string>; slot: number; fx: string[]; errors: string[] }
type Op = (b: B) => void

const put = (b: B, key: string, v: V) => {
  const s = vspec(key)
  if (!s) { b.errors.push(`unknown param ${key}`); return }
  const n = typeof v === 'number' ? v : (s.steps ?? []).indexOf(v)
  if (typeof v === 'string' && n < 0) { b.errors.push(`${key}: no option "${v}"`); return }
  b.params[key] = n
}
const putAll = (b: B, prefix: string, o: Opts) => { for (const [k, v] of Object.entries(o)) put(b, prefix + k, v) }

/** Raw params by full key. */
export const set = (o: Opts): Op => b => putAll(b, '', o)
export const osc = (id: 'a' | 'b' | 'c', table: string, o: Opts = {}): Op => b => putAll(b, id + '_', { on: 1, wt: table, ...o })
export const sub = (wave: string, level: number, o: Opts = {}): Op => b => putAll(b, 's_', { on: 1, wave, level, ...o })
export const noise = (type: string, level: number, o: Opts = {}): Op => b => putAll(b, 'n_', { on: 1, type, level, ...o })
export const filt = (n: 1 | 2, type: string, cut: number, res = 0.1, o: Opts = {}): Op => b => putAll(b, `f${n}_`, { on: 1, type, cut, res, ...o })
export const env = (n: number, a: number, d: number, s: number, r: number, o: Opts = {}): Op => b => putAll(b, `e${n}_`, { a, d, s, r, ...o })
/** speed: a division name (synced) or a number of Hz (free). */
export const lfo = (n: number, shape: string, speed: V, o: Opts = {}): Op => b =>
  putAll(b, `l${n}_`, { shape, ...(typeof speed === 'string' ? { div: speed } : { sync: 0, rate: speed }), ...o })
export const data = (key: string, v: string): Op => b => { b.data[key] = v }
/** Arp pattern: semitones per step ('.' = rest); accents on `!`. Fills slot 1 and selects Pattern. */
export const pattern = (steps: string, o: Opts = {}): Op => b => {
  b.data.arp0 = steps.trim().split(/\s+/).map(t => (t === '.' ? '0,0,0.8,0.5' : `1,${parseInt(t)},${t.endsWith('!') ? 1 : 0.7},${t.endsWith('!') ? 0.8 : 0.5}`)).join(';')
  putAll(b, 'r_', { on: 1, shape: 'Pattern', ...o })
}
export const arp = (shape: string, div: string, o: Opts = {}): Op => b => putAll(b, 'r_', { on: 1, shape, div, ...o })

/** Next free effect slot. Knobs by their label (0..1 or an option name). */
export const fx = (name: string, mix: number, knobs: Opts = {}, o: Opts = {}): Op => b => {
  const t = VFX.findIndex(f => f.name === name)
  b.fx.push(name)
  const i = b.fx.length
  if (t < 0 || i > V_FX) { b.errors.push(`effect ${name}`); return }
  putAll(b, `x${i}_`, { type: t, mix, ...o })
  VFX[t].p.forEach((p, j) => put(b, `x${i}_p${j + 1}`, p.def))
  for (const [label, v] of Object.entries(knobs)) {
    const j = VFX[t].p.findIndex(p => p.label === label), steps = VFX[t].p[j]?.steps
    const n = typeof v === 'number' ? v : steps ? steps.indexOf(v) / (steps.length - 1) : -1
    if (j < 0 || n < 0) b.errors.push(`${name}: ${label} = ${v}`); else put(b, `x${i}_p${j + 1}`, n)
  }
}
/** A destination is a param key, or "Reverb.mix" / "Delay.Feedback" for an effect already added. */
const resolve = (b: B, dst: string): string => {
  const [name, knob] = dst.split('.')
  if (!knob) return dst
  const i = b.fx.lastIndexOf(name), f = VFX.find(q => q.name === name)
  if (i < 0 || !f) return dst
  return `x${i + 1}_${knob === 'mix' ? 'mix' : 'p' + (f.p.findIndex(p => p.label === knob) + 1)}`
}
/** Matrix route into the next free slot. o: pol, crv, aux, inv. */
export const route = (src: string, dst: string, amt: number, o: Opts = {}): Op => b => {
  const key = resolve(b, dst), i = V_INDEX[key]
  if (i === undefined || b.slot >= V_MATRIX) { b.errors.push(`route to ${dst}`); return }
  putAll(b, `m${++b.slot}_`, { src, dst: i, amt, ...o })
}
/** Vibrato-style route: swings both ways around the knob. */
export const sway = (src: string, dst: string, amt: number, o: Opts = {}): Op => route(src, dst, amt, { pol: 'Bipolar', ...o })
/** Macros 1–4 in order: brightness, movement, character, space. Each entry is dst, amount, dst, amount… */
export const macros = (...m: (string | number)[][]): Op => b =>
  m.forEach((l, i) => { for (let q = 0; q < l.length; q += 2) route(`Macro ${i + 1}`, l[q] as string, l[q + 1] as number)(b) })

const buildErrors: string[] = []
const TRIM: Record<string, number> = { 'Glacier Hinge': 0.42, 'Lorenz Drift': 1, 'Kelp String': 1, 'Pebble Gate': 1, 'Falling Shed': 1, 'Slow Harbour': 1, 'Loose Change': 1, 'Velour Harp': 1 }
export function build(name: string, cat: PresetCat, ops: Op[]): VPreset {
  const b: B = { params: {}, data: {}, slot: 0, fx: [], errors: [] }
  ops.forEach(o => o(b))
  buildErrors.push(...b.errors.map(e => `${name}: ${e}`))
  // level trims, measured with scripts/check-velcro.mjs
  if (TRIM[name]) b.params.g_vol = TRIM[name]
  for (const [k, v] of Object.entries(b.params)) if (v === vspec(k).def) delete b.params[k]
  return { name, cat, params: b.params, ...(Object.keys(b.data).length ? { data: b.data } : {}) }
}

// ---------------- the presets ----------------

const mono = (porta = 0): Op => set({ g_mono: 1, g_leg: 1, g_porta: porta })
const VIB = [lfo(9, 'Sine', 5.2, { rise: 0.4 }), sway('LFO 9', 'a_crs', 0.008, { aux: 'Mod Wheel' })]

export const VELCRO_PRESETS: VPreset[] = [
  // ---- Bass ----
  build('Loam Sub', 'Bass', [mono(0.04), osc('a', 'Basic Shapes', { pos: 0.15, oct: -1, rand: 0, w1: 'Soft Sat', w1a: 0.25 }), sub('Sine', 0.55, { oct: -2 }),
    filt(1, 'Ladder LP 24', 420, 0.12, { key: 0.4 }), env(1, 0.002, 1.2, 0.8, 0.12), env(2, 0.001, 0.25, 0, 0.1), route('Env 2', 'f1_cut', 0.18), fx('Distortion', 0.35, { Type: 'Tape', Drive: 0.3 }),
    macros(['f1_cut', 0.35], ['m1_amt', 0.25], ['a_w1a', 0.6], ['Distortion.mix', 0.5])]),
  build('Gravel Hauler', 'Bass', [mono(0.05), osc('a', 'Growler', { pos: 0.3, oct: -1, uni: 3, det: 0.12, w1: 'Bend +/-', w1a: 0.4 }), osc('b', 'Digital Grit', { pos: 0.5, oct: -1, level: 0.45, w1: 'FM (A)', w1a: 0.25 }), sub('Sine', 0.6),
    filt(1, 'Dirty Ladder', 900, 0.35, { drv: 0.4, var: 0.3 }), lfo(1, 'Triangle', '1/8'), route('LFO 1', 'a_pos', 0.45), route('LFO 1', 'f1_cut', 0.22), env(1, 0.002, 1, 0.9, 0.1),
    fx('Multiband', 0.6, { Depth: 0.6 }), fx('Distortion', 0.4, { Type: 'Diode', Drive: 0.35 }), fx('Reverb', 0.06, { Type: 'Room', Size: 0.3 }),
    macros(['f1_cut', 0.35], ['l1_div', 0.12], ['a_w1a', 0.5, 'b_w1a', 0.4], ['Reverb.mix', 0.3])]),
  build('Zip Tie Reese', 'Bass', [mono(0.08), osc('a', 'Saw Stack', { pos: 0.2, oct: -1, uni: 5, det: 0.22, umode: 'Super' }), osc('b', 'Saw Stack', { oct: -1, fine: 9, level: 0.6, rt: 'Filter 1' }), sub('Sine', 0.5),
    filt(1, 'LP+Notch', 700, 0.2, { var: 0.45 }), lfo(1, 'Sine', '2 bar', { trig: 'Free' }), route('LFO 1', 'f1_var', 0.4), env(1, 0.004, 1, 1, 0.15), fx('Phaser', 0.3, { Rate: 0.15 }), fx('Utility', 1, { 'Mono Below': 0.6 }),
    macros(['f1_cut', 0.4], ['m1_amt', 0.4, 'Phaser.Depth', 0.3], ['a_det', 0.4], ['Phaser.mix', 0.5])]),
  build('Rubber Notary', 'Bass', [mono(0.06), osc('a', 'Pulse Width', { pos: 0.25, oct: -1, rand: 0 }), filt(1, 'Acid Ladder', 260, 0.68, { drv: 0.35, key: 0.3 }), env(1, 0.001, 0.4, 0.5, 0.06), env(2, 0.001, 0.22, 0, 0.08, { dc: 0.8 }),
    route('Env 2', 'f1_cut', 0.42), route('Velocity', 'f1_cut', 0.12), fx('Distortion', 0.5, { Type: 'Tube', Drive: 0.35 }), fx('Delay', 0.12, { Time: '1/8.' }),
    macros(['f1_cut', 0.35], ['m1_amt', 0.4, 'e2_d', 0.2], ['f1_res', 0.25, 'Distortion.Drive', 0.3], ['Delay.mix', 0.35])]),
  build('Foil Wobble', 'Bass', [mono(), osc('a', 'Folded Sine', { pos: 0.4, oct: -1, w1: 'Sync', w1a: 0.2 }), osc('b', 'Vowel Walk', { pos: 0.2, oct: -1, level: 0.5 }), sub('Sine', 0.6), filt(1, 'Vowel II', 700, 0.45, { var: 0.3 }),
    lfo(1, 'Drawn', '1/4', { smth: 0.1 }), data('lfo1', '0,0,0.3;0.35,1,0;0.5,0.3,-0.2;0.7,0.8,0;1,0,0'), route('LFO 1', 'f1_cut', 0.35), route('LFO 1', 'a_pos', 0.3), fx('Multiband', 0.5), fx('Hyper', 0.2),
    macros(['f1_cut', 0.35], ['m1_amt', 0.4, 'm2_amt', 0.3], ['a_w1a', 0.5, 'f1_var', 0.5], ['Hyper.mix', 0.5])]),
  build('Fault Line FM', 'Bass', [mono(), osc('a', 'Basic Shapes', { oct: -1, rand: 0, w1: 'FM (B)', w1a: 0.12, w2: 'Tube', w2a: 0.2 }), osc('b', 'Basic Shapes', { rand: 0, rt: 'None' }), env(1, 0.001, 0.9, 0.55, 0.08), env(2, 0.001, 0.18, 0.1, 0.1),
    route('Env 2', 'a_w1a', 0.4), route('Velocity', 'm1_amt', 0.15), filt(1, 'LP 12', 5000, 0.05), fx('Compressor', 0.6, { Makeup: 0.15 }), fx('Reverb', 0.05, { Type: 'Room', Decay: 0.2 }),
    macros(['f1_cut', 0.2, 'a_w2a', 0.3], ['e2_d', 0.25], ['a_w1a', 0.35, 'b_semi', 0.3], ['Reverb.mix', 0.25])]),
  build('Pit Diode', 'Bass', [mono(0.03), osc('a', 'Resonant Saw', { pos: 0.35, oct: -1, w1: 'Diode 1', w1a: 0.35, w2: 'LPF', w2a: 0.25 }), sub('Square', 0.35, { rt: 'Filter 1' }), filt(1, 'Diode Ladder', 600, 0.45, { drv: 0.3 }), env(2, 0.001, 0.35, 0.1, 0.1), route('Env 2', 'f1_cut', 0.3),
    fx('EQ', 1, { Low: 0.62, High: 0.55 }), fx('Distortion', 0.3, { Type: 'Fuzz', Drive: 0.3 }), macros(['f1_cut', 0.35], ['m1_amt', 0.35], ['a_w1a', 0.5, 'a_pos', 0.4], ['Distortion.mix', 0.6])]),
  build('Knuckle Pluck Bass', 'Bass', [mono(), osc('a', 'Metal Plate', { pos: 0.1, oct: -1, rand: 0, w1: 'Asym +', w1a: 0.2 }), sub('Triangle', 0.6), filt(1, 'Zero-Delay LP', 320, 0.25), env(1, 0.001, 0.5, 0.15, 0.08), env(2, 0.001, 0.12, 0, 0.06), route('Env 2', 'f1_cut', 0.45), route('Velocity', 'f1_cut', 0.12),
    fx('Compressor', 0.7, { Threshold: 0.5, Makeup: 0.2 }), fx('Chorus', 0.1), macros(['f1_cut', 0.35], ['e1_d', 0.2, 'e2_d', 0.2], ['a_w1a', 0.6, 'a_pos', 0.5], ['Chorus.mix', 0.5])]),
  // ---- Lead ----
  build('Copper Kite', 'Lead', [mono(0.07), ...VIB, osc('a', 'Saw Stack', { uni: 7, det: 0.18, pos: 0.25 }), osc('b', 'Pulse Width', { pos: 0.3, oct: 1, level: 0.35 }), filt(1, 'Gallic LP', 3200, 0.3, { var: 0.4, key: 0.5 }), env(1, 0.004, 0.6, 0.85, 0.2), env(2, 0.01, 0.5, 0.2, 0.2), route('Env 2', 'f1_cut', 0.15),
    fx('Delay', 0.22, { Time: '1/8.', Mode: 'Ping-Pong' }), fx('Reverb', 0.18, { Type: 'Hall' }), macros(['f1_cut', 0.25], ['a_det', 0.35], ['f1_var', 0.5, 'f1_res', 0.25], ['Delay.mix', 0.25, 'Reverb.mix', 0.25])]),
  build('Splinter Sync', 'Lead', [mono(0.05), ...VIB, osc('a', 'Saw Stack', { w1: 'Sync', w1a: 0.3, rand: 0, uni: 2, det: 0.1 }), env(2, 0.002, 0.7, 0.2, 0.2), route('Env 2', 'a_w1a', 0.45), filt(1, 'LP 12', 9000, 0.1), fx('Distortion', 0.3, { Type: 'Hard Clip', Drive: 0.25 }), fx('Delay', 0.2, { Time: '1/4' }),
    macros(['f1_cut', -0.35], ['m2_amt', 0.4], ['a_w1a', 0.5], ['Delay.mix', 0.4])]),
  build('Paper Lantern', 'Lead', [...VIB, osc('a', 'Glass Choir', { pos: 0.3, uni: 4, det: 0.12 }), osc('b', 'Basic Shapes', { oct: 1, level: 0.3 }), filt(1, 'Peak 12', 2200, 0.35, { mix: 0.5 }), env(1, 0.03, 0.8, 0.8, 0.45), lfo(1, 'Sine', 0.3, { trig: 'Free' }), route('LFO 1', 'a_pos', 0.3), fx('Chorus', 0.35), fx('Reverb', 0.3, { Type: 'Shimmer', Decay: 0.55 }),
    macros(['f1_cut', 0.25], ['m2_amt', 0.5], ['a_pos', 0.5, 'b_level', 0.3], ['Reverb.mix', 0.4])]),
  build('Hex Whistle', 'Lead', [mono(0.12), ...VIB, osc('a', 'Basic Shapes', { rand: 0, w1: 'PD (B)', w1a: 0.12 }), osc('b', 'Basic Shapes', { oct: 1, rt: 'None' }), noise('Pink', 0.06, { rt: 'Filter 2' }), filt(1, 'LP 24', 6000), filt(2, 'BP 24', 2500, 0.55, { key: 1 }), env(1, 0.03, 0.5, 0.9, 0.15), fx('Delay', 0.18), fx('Reverb', 0.22),
    macros(['f1_cut', -0.3], ['f2_cut', 0.2], ['a_w1a', 0.45, 'n_level', 0.3], ['Reverb.mix', 0.4])]),
  build('Static Orchid', 'Lead', [osc('a', 'Bit Steps', { pos: 0.4, w1: 'Quantize', w1a: 0.35, uni: 3, det: 0.15 }), osc('b', 'Stepped Pulse', { pos: 0.6, semi: 7, level: 0.4 }), filt(1, 'Samp Hold', 5200, 0.2, { mix: 0.4 }), env(1, 0.002, 0.4, 0.7, 0.18), fx('Distortion', 0.25, { Type: 'Bit Crush', Drive: 0.3 }), fx('Delay', 0.25, { Time: '1/16.' }),
    macros(['f1_cut', 0.18], ['a_pos', 0.5], ['a_w1a', 0.6, 'Distortion.mix', 0.4], ['Delay.mix', 0.4])]),
  build('Brass Tack', 'Lead', [osc('a', 'Saw Stack', { uni: 3, det: 0.1 }), osc('b', 'Saw Stack', { fine: -7, level: 0.6 }), filt(1, 'Clean Ladder', 900, 0.15, { key: 0.5 }), env(1, 0.03, 0.6, 0.8, 0.2), env(2, 0.06, 0.5, 0.4, 0.2), route('Env 2', 'f1_cut', 0.28), route('Velocity', 'm1_amt', 0.15), fx('Chorus', 0.2), fx('Reverb', 0.16, { Type: 'Plate' }),
    macros(['f1_cut', 0.35], ['e2_a', 0.25], ['f1_drv', 0.7, 'a_det', 0.25], ['Reverb.mix', 0.4])]),
  build('Wire Mother', 'Lead', [mono(0.09), ...VIB, osc('a', 'Comb Teeth', { pos: 0.3, w1: 'Linear Fold', w1a: 0.3, w2: 'RM (B)', w2a: 0.15 }), osc('b', 'Basic Shapes', { semi: 7, rt: 'None' }), filt(1, 'Scream LP', 2600, 0.4, { var: 0.3 }), env(1, 0.002, 1, 0.9, 0.15), fx('Flanger', 0.25), fx('Convolve', 0.18, { Space: 'Cabinet' }),
    macros(['f1_cut', 0.28], ['Flanger.Rate', 0.4, 'Flanger.mix', 0.3], ['a_w1a', 0.5, 'a_w2a', 0.6], ['Convolve.mix', 0.5])]),
  // ---- Pad ----
  build('Slow Harbour', 'Pad', [osc('a', 'Saw Stack', { uni: 7, det: 0.28, level: 0.55 }), osc('b', 'Glass Choir', { pos: 0.3, oct: 1, uni: 4, level: 0.4 }), filt(1, 'LP 24', 1100, 0.12, { key: 0.3 }), env(1, 1.2, 2, 0.85, 2.4), lfo(1, 'Sine', 0.12, { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.12), route('LFO 1', 'b_pos', 0.5), fx('Chorus', 0.4), fx('Reverb', 0.4, { Type: 'Hall', Decay: 0.65 }),
    macros(['f1_cut', 0.35], ['m1_amt', 0.25, 'm2_amt', 0.4], ['b_level', 0.5, 'a_det', 0.3], ['Reverb.mix', 0.4])]),
  build('Moss Cathedral', 'Pad', [osc('a', 'Vowel Walk', { pos: 0.2, uni: 5, det: 0.2 }), osc('b', 'Drawbars', { pos: 0.6, oct: -1, level: 0.45 }), noise('Pink', 0.05), filt(1, 'Morph LP-BP-HP', 1400, 0.2), env(1, 0.9, 2, 0.9, 3), lfo(1, 'Triangle', '4 bar', { trig: 'Free' }), route('LFO 1', 'a_pos', 0.6), route('LFO 1', 'f1_var', 0.25), fx('Reverb', 0.5, { Type: 'Shimmer', Decay: 0.7, Size: 0.8 }),
    macros(['f1_cut', 0.3], ['m1_amt', 0.4], ['f1_var', 0.6], ['Reverb.mix', 0.4])]),
  build('Undertow Choir', 'Pad', [osc('a', 'Glass Choir', { uni: 6, det: 0.22, uwt: 0.3 }), filt(1, 'Vowel I', 900, 0.3, { mix: 0.7 }), env(1, 0.6, 1.5, 0.9, 1.8), lfo(1, 'Sine', 0.2, { trig: 'Free' }), route('LFO 1', 'f1_var', 0.5), lfo(2, 'Sine', 4.6, { rise: 1 }), sway('LFO 2', 'a_crs', 0.0015), fx('Phaser', 0.25, { Rate: 0.12 }), fx('Reverb', 0.42, { Type: 'Hall', Decay: 0.6 }),
    macros(['f1_cut', 0.3], ['m1_amt', 0.4], ['a_pos', 0.7, 'a_uwt', 0.5], ['Reverb.mix', 0.4])]),
  build('Lorenz Drift', 'Pad', [osc('a', 'Frozen Noise', { pos: 0.2, uni: 4, det: 0.15, level: 0.5 }), osc('b', 'Harmonic Climb', { pos: 0.2, level: 0.6, w1: 'Mirror', w1a: 0.3 }), filt(1, 'LP+Peak', 1800, 0.25, { var: 0.6 }), env(1, 1.4, 3, 0.8, 3), set({ l1_type: 'Chaos: Lorenz' }), lfo(1, 'Sine', 0.25, { trig: 'Free' }), route('LFO 1', 'b_pos', 0.6), route('LFO 1 Y', 'f1_cut', 0.22), sway('LFO 1', 'a_pan', 0.5),
    fx('Delay', 0.25, { Time: '1/4.', Mode: 'Ping-Pong' }), fx('Reverb', 0.45, { Type: 'Hall', Decay: 0.75 }), macros(['f1_cut', 0.3], ['l1_rate', 0.35], ['b_w1a', 0.6, 'a_level', 0.3], ['Reverb.mix', 0.35, 'Delay.mix', 0.3])]),
  build('Cinder Strings', 'Pad', [osc('a', 'Saw Stack', { uni: 8, det: 0.2, umode: 'Random', blend: 0.9 }), osc('b', 'Resonant Saw', { pos: 0.1, oct: -1, level: 0.4, uni: 3 }), filt(1, 'LP 12', 2600, 0.08, { key: 0.4 }), filt(2, 'High EQ 6', 6000, 0.1, { var: 0.6 }), set({ f1_rt: 'Filter 2', g_rdet: 6, g_rpan: 0.25 }), env(1, 0.35, 1, 0.9, 0.7), route('Mod Wheel', 'f1_cut', 0.2), fx('Hyper', 0.3), fx('Reverb', 0.28, { Type: 'Room', Size: 0.7 }),
    macros(['f1_cut', 0.28], ['e1_a', 0.25, 'e1_r', 0.2], ['a_det', 0.35, 'f2_var', 0.3], ['Reverb.mix', 0.45])]),
  build('Vapour Ledger', 'Pad', [osc('a', 'Spectral Tilt', { pos: 0.4, uni: 5, det: 0.3, w1: 'HPF', w1a: 0.1 }), osc('b', 'FM Ratios', { pos: 0.15, oct: 1, level: 0.25 }), filt(1, 'Flange LP', 1500, 0.4, { var: 0.6, mix: 0.6 }), env(1, 0.8, 2, 0.85, 2.2), lfo(1, 'Sine', 0.08, { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.3), fx('Bode Shifter', 0.25, { Shift: 0.56, Stereo: 1 }), fx('Reverb', 0.45, { Decay: 0.65 }),
    macros(['a_pos', 0.5], ['m1_amt', 0.4], ['Bode Shifter.mix', 0.5, 'b_level', 0.3], ['Reverb.mix', 0.4])]),
  build('Hollow Tide', 'Pad', [osc('a', 'Odd to Even', { pos: 0.1, uni: 4, det: 0.18, w1: 'Odd/Even', w1a: 0.3 }), osc('c', 'Basic Shapes', { oct: -1, level: 0.5 }), noise('Brown', 0.12, { rt: 'Filter 2' }), filt(1, 'Phase LP', 2000, 0.3, { var: 0.7 }), filt(2, 'LP+HP', 900, 0.2, { var: 0.4 }), env(1, 1, 2, 0.9, 2.5), lfo(1, 'Triangle', '2 bar', { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.2), route('LFO 1', 'n_level', 0.12), fx('Chorus', 0.3), fx('Reverb', 0.35, { Type: 'Hall' }),
    macros(['f1_cut', 0.25], ['m1_amt', 0.4, 'm2_amt', 0.3], ['a_w1a', 0.6, 'a_pos', 0.6], ['Reverb.mix', 0.45])]),
  // ---- Keys ----
  build('Tin Roof Electric', 'Keys', [osc('a', 'Basic Shapes', { rand: 0, w1: 'FM (B)', w1a: 0.08 }), osc('b', 'Basic Shapes', { rand: 0, crs: 24, rt: 'None' }), osc('c', 'Bell Partials', { pos: 0.2, oct: 1, level: 0.12 }), filt(1, 'LP 12', 5000, 0.05, { key: 0.3 }), env(1, 0.001, 2.4, 0.1, 0.25), env(2, 0.001, 0.6, 0.1, 0.2), route('Env 2', 'a_w1a', 0.14, { aux: 'Velocity' }), lfo(1, 'Sine', 4.5), sway('LFO 1', 'a_pan', 0.25), fx('Chorus', 0.25), fx('Reverb', 0.14, { Type: 'Room' }),
    macros(['f1_cut', 0.2, 'c_level', 0.2], ['m2_amt', 0.6], ['a_w1a', 0.25], ['Chorus.mix', 0.3, 'Reverb.mix', 0.3])]),
  build('Attic Organ', 'Keys', [osc('a', 'Drawbars', { pos: 0.35, rand: 1 }), osc('b', 'Drawbars', { pos: 0.7, oct: 1, level: 0.3 }), noise('Digital', 0.06, { rt: 'Main', one: 1 }), filt(1, 'Low EQ 12', 180, 0.1, { var: 0.62 }), env(1, 0.002, 0.3, 0.95, 0.04), lfo(1, 'Sine', 6.4, { trig: 'Free', mono: 1 }), sway('LFO 1', 'a_crs', 0.0015), sway('LFO 1', 'a_pan', 0.3), fx('Distortion', 0.25, { Type: 'Tube', Drive: 0.2 }), fx('Convolve', 0.2, { Space: 'Spring' }),
    macros(['a_pos', 0.5, 'b_level', 0.4], ['l1_rate', -0.25, 'm2_amt', 0.4], ['Distortion.Drive', 0.4], ['Convolve.mix', 0.45])]),
  build('Porcelain Bell', 'Keys', [osc('a', 'Bell Partials', { pos: 0.3, rand: 0 }), osc('b', 'FM Ratios', { pos: 0.4, oct: 1, level: 0.25 }), filt(1, 'High EQ 12', 5000, 0.1, { var: 0.45 }), env(1, 0.001, 3.5, 0, 2.5), env(2, 0.001, 0.8, 0, 0.5), route('Env 2', 'b_level', 0.3), route('Velocity', 'a_pos', 0.2), fx('Delay', 0.15, { Time: '1/4' }), fx('Reverb', 0.35, { Type: 'Plate', Decay: 0.6 }),
    macros(['f1_var', 0.35], ['e1_d', -0.2, 'e1_r', -0.25], ['a_pos', 0.5, 'b_pos', 0.4], ['Reverb.mix', 0.4])]),
  build('Dusty Upright', 'Keys', [osc('a', 'Metal Plate', { pos: 0.05, uni: 2, det: 0.06, w1: 'LPF', w1a: 0.3 }), osc('b', 'Harmonic Climb', { pos: 0.15, level: 0.4 }), noise('Vinyl', 0.08, { rt: 'Main' }), filt(1, 'LP 18', 2400, 0.05, { key: 0.6 }), env(1, 0.001, 2.2, 0, 0.3), env(2, 0.001, 0.4, 0, 0.2), route('Env 2', 'f1_cut', 0.2), route('Velocity', 'f1_cut', 0.15), fx('EQ', 1, { Low: 0.56, High: 0.42 }), fx('Reverb', 0.16, { Type: 'Room' }),
    macros(['f1_cut', 0.25], ['m1_amt', 0.25], ['a_pos', 0.4, 'n_level', 0.35], ['Reverb.mix', 0.4])]),
  build('Clavicle', 'Keys', [osc('a', 'Pulse Width', { pos: 0.65, rand: 0 }), osc('b', 'Comb Teeth', { pos: 0.2, level: 0.3 }), filt(1, 'BP+Peak', 1500, 0.3, { var: 0.6 }), env(1, 0.001, 0.9, 0.1, 0.06), env(2, 0.001, 0.15, 0, 0.05), route('Env 2', 'f1_cut', 0.2, { aux: 'Velocity' }), fx('Phaser', 0.3, { Rate: 0.3, Poles: '4' }), fx('Compressor', 0.6, { Makeup: 0.15 }), fx('Delay', 0.05, { Time: '1/16' }),
    macros(['f1_cut', 0.25], ['Phaser.Rate', 0.4], ['a_pos', -0.45, 'f1_res', 0.3], ['Phaser.mix', 0.4, 'Delay.mix', 0.25])]),
  build('Music Box Oxide', 'Keys', [osc('a', 'Bell Partials', { oct: 1, pos: 0.1, rand: 0, w1: 'Tape', w1a: 0.3 }), filt(1, 'Allpasses', 2200, 0.3, { mix: 0.4, var: 0.4 }), env(1, 0.001, 1.6, 0, 0.8), set({ g_rdet: 9 }), lfo(1, 'Sine', 0.7, { trig: 'Free', mono: 1 }), sway('LFO 1', 'a_crs', 0.002), fx('Distortion', 0.2, { Type: 'Tape' }), fx('Reverb', 0.3, { Type: 'Room', Size: 0.6 }),
    macros(['f1_mix', 0.6], ['m1_amt', 0.004], ['a_pos', 0.6, 'a_w1a', 0.5], ['Reverb.mix', 0.4])]),
  // ---- Pluck ----
  build('Thimble Rain', 'Pluck', [osc('a', 'Saw Stack', { uni: 5, det: 0.16 }), osc('b', 'Basic Shapes', { oct: 1, pos: 0.6, level: 0.35 }), filt(1, 'LP 24', 500, 0.18, { key: 0.4 }), env(1, 0.001, 0.6, 0, 0.35), env(2, 0.001, 0.2, 0, 0.2), route('Env 2', 'f1_cut', 0.42), fx('Delay', 0.3, { Time: '1/8.', Mode: 'Ping-Pong' }), fx('Reverb', 0.25),
    macros(['f1_cut', 0.35], ['e2_d', 0.25, 'e1_d', 0.15], ['a_det', 0.4, 'b_level', 0.3], ['Delay.mix', 0.25, 'Reverb.mix', 0.25])]),
  build('Kelp String', 'Pluck', [noise('White', 0.5, { rt: 'Filter 1' }), osc('a', 'Basic Shapes', { level: 0.2 }), filt(1, 'Comb LP', 262, 0.93, { key: 1, var: 0.75 }), env(1, 0.001, 2.2, 0, 0.6), env(2, 0.0005, 0.03, 0, 0.02), route('Env 2', 'n_level', 0.6), set({ n_level: 0 }), fx('Compressor', 0.5, { Makeup: 0.2 }), fx('Reverb', 0.2, { Type: 'Hall' }),
    macros(['f1_var', 0.25], ['e2_d', 0.25], ['f1_res', -0.25, 'a_level', 0.4], ['Reverb.mix', 0.45])]),
  build('Marble Skip', 'Pluck', [osc('a', 'FM Ratios', { pos: 0.25, rand: 0, w1: 'Bend +', w1a: 0.2 }), filt(1, 'BP 12', 1200, 0.25, { key: 0.8 }), env(1, 0.001, 0.35, 0, 0.25), env(2, 0.001, 0.09, 0, 0.1), route('Env 2', 'a_pos', 0.4), route('Random 1', 'a_pan', 0.3, { pol: 'Bipolar' }), fx('Delay', 0.28, { Time: '1/16.', Feedback: 0.45 }), fx('Reverb', 0.2, { Type: 'Room' }),
    macros(['f1_cut', 0.25], ['m1_amt', 0.4], ['a_w1a', 0.6, 'a_pos', 0.4], ['Delay.mix', 0.35])]),
  build('Velour Harp', 'Pluck', [osc('a', 'Harmonic Climb', { pos: 0.35, rand: 0.2 }), osc('b', 'Glass Choir', { oct: 1, level: 0.25 }), filt(1, 'LP 6', 3000, 0, { key: 0.5 }), env(1, 0.001, 1.8, 0, 1.4), env(2, 0.001, 0.5, 0, 0.3), route('Env 2', 'a_pos', 0.3), route('Note', 'a_pan', 0.4, { pol: 'Bipolar' }), fx('Chorus', 0.2), fx('Reverb', 0.32, { Type: 'Hall', Decay: 0.55 }),
    macros(['f1_cut', 0.25], ['m1_amt', 0.4], ['b_level', 0.4, 'a_pos', 0.3], ['Reverb.mix', 0.4])]),
  build('Pebble Gate', 'Pluck', [osc('a', 'Stepped Pulse', { pos: 0.3, w1: 'PWM', w1a: 0.3 }), osc('b', 'Phase Bend', { pos: 0.5, semi: 7, level: 0.35, w1: 'Asym Shape', w1a: 0.3 }), filt(1, 'Multimode', 1600, 0.3, { var: 0.2 }), env(1, 0.001, 0.28, 0, 0.18), env(2, 0.001, 0.12, 0, 0.1), route('Env 2', 'f1_cut', 0.3), fx('Convolve', 0.3, { Space: 'Gated' }), fx('Utility', 1, { Width: 0.65 }),
    macros(['f1_cut', 0.3], ['e1_d', 0.2, 'e2_d', 0.2], ['a_w1a', 0.5, 'b_w1a', 0.5], ['Convolve.mix', 0.5])]),
  build('Sugar Anvil', 'Pluck', [osc('a', 'Metal Plate', { pos: 0.4, rand: 0, w1: 'AM (B)', w1a: 0.3 }), osc('b', 'Basic Shapes', { crs: 19.02, rt: 'None' }), filt(1, 'Combs', 1100, 0.3, { mix: 0.35, var: 0.4 }), env(1, 0.001, 0.8, 0, 0.5), env(2, 0.001, 0.25, 0, 0.2), route('Env 2', 'a_w1a', 0.4), fx('EQ', 1, { High: 0.6 }), fx('Delay', 0.2, { Mode: 'Tap > Delay' }), fx('Reverb', 0.24),
    macros(['EQ.High', 0.25], ['m1_amt', 0.4], ['f1_mix', 0.5, 'a_pos', 0.4], ['Delay.mix', 0.25, 'Reverb.mix', 0.3])]),
  // ---- Arp / sequences ----
  build('Night Tram', 'Arp/Seq', [arp('Up', '1/16', { range: 2, gate: 0.5 }), osc('a', 'Saw Stack', { uni: 3, det: 0.12 }), osc('b', 'Pulse Width', { pos: 0.2, oct: -1, level: 0.5 }), filt(1, 'Ladder LP 18', 800, 0.3), env(1, 0.001, 0.3, 0.3, 0.12), env(2, 0.001, 0.16, 0, 0.1), route('Env 2', 'f1_cut', 0.25), lfo(1, 'Triangle', '4 bar', { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.25), fx('Delay', 0.28, { Time: '1/8.', Mode: 'Ping-Pong' }), fx('Reverb', 0.16),
    macros(['f1_cut', 0.35], ['r_gate', 0.35, 'e2_d', 0.2], ['f1_res', 0.4], ['Delay.mix', 0.35])]),
  build('Clockmaker', 'Arp/Seq', [pattern('0! . 12 7 0 . 10! 7 0 12 . 7 3! . 5 7', { div: '1/16' }), osc('a', 'Stepped Pulse', { pos: 0.4, rand: 0 }), osc('b', 'Bell Partials', { pos: 0.2, oct: 1, level: 0.2 }), filt(1, 'HP+Peak', 300, 0.35, { var: 0.65 }), env(1, 0.001, 0.22, 0.1, 0.1), route('Velocity', 'f1_var', 0.2), fx('Delay', 0.2, { Time: '1/8' }), fx('Reverb', 0.15, { Type: 'Room' }),
    macros(['f1_var', 0.3], ['r_gate', 0.3], ['a_pos', 0.5, 'b_level', 0.3], ['Delay.mix', 0.4])]),
  build('Acid Ferry', 'Arp/Seq', [mono(0.05), pattern('0! 0 12 . 0 3! 0 -2 0! . 12 10 0 0! 7 .', { div: '1/16', gate: 0.7 }), osc('a', 'Resonant Saw', { oct: -1, rand: 0 }), filt(1, 'Acid Ladder', 380, 0.72, { drv: 0.4 }), env(1, 0.001, 0.5, 0.4, 0.05), env(2, 0.001, 0.18, 0, 0.08), route('Env 2', 'f1_cut', 0.38, { aux: 'Velocity' }), lfo(1, 'Triangle', '8 bar', { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.2), fx('Distortion', 0.5, { Type: 'Diode', Drive: 0.4 }), fx('Delay', 0.18, { Time: '1/8.' }),
    macros(['f1_cut', 0.35], ['m1_amt', 0.4], ['f1_res', 0.22, 'Distortion.Drive', 0.35], ['Delay.mix', 0.4])]),
  build('Loose Change', 'Arp/Seq', [arp('Random', '1/16', { range: 3, prob: 0.8, swing: 0.25 }), osc('a', 'Glass Choir', { pos: 0.6, rand: 0 }), osc('b', 'Digital Grit', { pos: 0.2, level: 0.2 }), filt(1, 'LP+BP', 2400, 0.25, { var: 0.7 }), env(1, 0.001, 0.25, 0, 0.3), route('Random 2', 'a_pos', 0.4), route('Random 1', 'a_pan', 0.6, { pol: 'Bipolar' }), fx('Delay', 0.35, { Time: '1/16.', Feedback: 0.5 }), fx('Reverb', 0.25),
    macros(['f1_cut', 0.25], ['e1_d', 0.25, 'm1_amt', 0.4], ['b_level', 0.5], ['Delay.mix', 0.3, 'Reverb.mix', 0.25])]),
  build('Pulse Ledger', 'Arp/Seq', [arp('Chord', '1/8', { gate: 0.7, range: 1 }), osc('a', 'Saw Stack', { uni: 7, det: 0.24 }), osc('b', 'Saw Stack', { oct: -1, level: 0.4 }), filt(1, 'LP 24', 2200, 0.12), env(1, 0.002, 0.4, 0.6, 0.12), lfo(1, 'Steps 8', '1 bar'), route('LFO 1', 'f1_cut', 0.3), fx('Filter', 1, { Type: 'HP 12', Cutoff: 0.2 }), fx('Compressor', 0.6, { Makeup: 0.15 }), fx('Reverb', 0.22, { Type: 'Hall' }, { band: 'High' }),
    macros(['f1_cut', 0.3], ['m1_amt', 0.4], ['a_det', 0.4], ['Reverb.mix', 0.5])]),
  build('Two Stairwells', 'Arp/Seq', [arp('Converge', '1/8T', { range: 2, vdec: 0.3 }), osc('a', 'FM Depth', { pos: 0.2, rand: 0 }), osc('b', 'FM Depth', { pos: 0.3, fine: 6, pan: 0.5, level: 0.5 }), filt(1, 'Notch 12', 1500, 0.4), env(1, 0.001, 0.5, 0.2, 0.4), lfo(1, 'Sine', '2 bar', { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.4), route('Alternate 1', 'a_pan', -0.5), fx('Flanger', 0.2), fx('Delay', 0.25, { Time: '1/4T' }),
    macros(['a_pos', 0.4, 'b_pos', 0.4], ['m1_amt', 0.4], ['f1_res', 0.5, 'Flanger.mix', 0.4], ['Delay.mix', 0.4])]),
  // ---- FX ----
  build('Elevator Cable', 'FX', [osc('a', 'Chirp', { pos: 0.2, uni: 6, det: 0.5, umode: 'Exp' }), noise('White', 0.35), filt(1, 'BP 24', 300, 0.35), env(1, 0.5, 4, 1, 1.5), env(2, 4, 0.5, 1, 1), route('Env 2', 'f1_cut', 0.6), route('Env 2', 'a_crs', 0.1), route('Env 2', 'a_pos', 0.6), fx('Flanger', 0.35, { Feedback: 0.7 }), fx('Reverb', 0.35, { Type: 'Hall', Decay: 0.7 }),
    macros(['f1_cut', 0.3], ['e2_a', -0.3], ['n_level', 0.5, 'f1_res', 0.4], ['Reverb.mix', 0.5])]),
  build('Falling Shed', 'FX', [osc('a', 'Metal Plate', { pos: 0.8, w1: 'RM (Noise)', w1a: 0.4 }), noise('Brown', 0.5, { rt: 'Bus 1' }), filt(1, 'Reverb', 900, 0.4, { mix: 0.6 }), env(1, 0.001, 2.5, 0, 2), env(2, 0.001, 1.5, 0, 1), route('Env 2', 'a_crs', 0.2), fx('Distortion', 0.6, { Type: 'Downsample', Drive: 0.4 }, { bus: 'Bus 1' }), fx('Convolve', 0.4, { Space: 'Metal Tank', Length: 0.8 }), fx('Reverb', 0.3, { Decay: 0.7 }),
    macros(['f1_cut', 0.35], ['m1_amt', 0.4], ['a_w1a', 0.6, 'Distortion.Drive', 0.4], ['Convolve.mix', 0.5])]),
  build('Radio Moth', 'FX', [osc('a', 'Bit Steps', { pos: 0.7, w1: 'FM (Noise)', w1a: 0.1 }), noise('Digital', 0.2, { col: 0.7 }), filt(1, 'Ring Mod x2', 700, 0.2, { var: 0.4, mix: 0.7 }), set({ l1_type: 'S&H' }), lfo(1, 'Square', '1/16', { trig: 'Free' }), route('LFO 1', 'f1_cut', 0.5), route('LFO 1', 'a_pos', 0.6), fx('Bode Shifter', 0.5, { Shift: 0.62, Feedback: 0.4, Delay: 0.2 }), fx('Delay', 0.25),
    macros(['f1_cut', 0.4], ['m1_amt', 0.5, 'm2_amt', 0.4], ['a_w1a', 0.6, 'Bode Shifter.Shift', 0.3], ['Delay.mix', 0.5])]),
  build('Glacier Hinge', 'FX', [osc('a', 'Frozen Noise', { pos: 0.5, oct: -1, uni: 4, det: 0.4, w1: 'Stomp Box', w1a: 0.3 }), osc('b', 'Sync Sweep', { oct: -2, level: 0.5 }), filt(1, 'Dist Comb 1 LP', 200, 0.6, { var: 0.4 }), set({ l1_type: 'Chaos: Rossler' }), lfo(1, 'Sine', 0.15, { trig: 'Free' }), env(1, 1.5, 3, 0.8, 4), route('LFO 1', 'f1_cut', 0.35), route('LFO 1 Y', 'b_pos', 0.7), fx('Convolve', 0.35, { Space: 'Dark Hall', Length: 1 }), fx('Reverb', 0.3, { Type: 'Hall', Decay: 0.85 }),
    macros(['f1_cut', 0.35], ['l1_rate', 0.35], ['f1_var', 0.5, 'a_w1a', 0.5], ['Reverb.mix', 0.5])]),
  build('Pinball Oracle', 'FX', [arp('Diverge', '1/32', { range: 4, prob: 0.7 }), osc('a', 'Chirp', { pos: 0.5, rand: 0, w1: 'Sine Fold', w1a: 0.4 }), filt(1, 'Diffusor', 2000, 0.4, { mix: 0.5, var: 0.6 }), env(1, 0.001, 0.12, 0, 0.2), lfo(1, 'Saw Up', '1 bar', { trig: 'Free' }), route('LFO 1', 'a_crs', 0.12), fx('Delay', 0.4, { Time: '1/16', Feedback: 0.6, Mode: 'Ping-Pong' }), fx('Reverb', 0.3, { Type: 'Shimmer' }),
    macros(['f1_mix', 0.5], ['m1_amt', 0.4], ['a_w1a', 0.5, 'a_pos', 0.4], ['Delay.mix', 0.3, 'Reverb.mix', 0.4])]),
  build('Engine Room Prayer', 'FX', [osc('a', 'Growler', { oct: -2, uni: 3, det: 0.3, w1: 'Remap 4', w1a: 0.6 }), data('rm0', '0,0,0;0.25,0.7,0.2;0.6,0.2,0;1,1,0'), osc('b', 'Vowel Walk', { pos: 0.7, oct: -1, level: 0.5, w1: 'Flip', w1a: 0.4 }), filt(1, 'DJ Sweep', 700, 0.3), env(1, 0.8, 2, 1, 2), set({ l1_type: 'Path' }), lfo(1, 'Sine', '2 bar', { trig: 'Free' }), data('lfo1', '0.5,0,0;1,0.5,0;0.5,1,0;0,0.5,0;0.5,0,0'),
    route('LFO 1', 'b_pos', 0.5), route('LFO 1 Y', 'f1_cut', 0.25), fx('Multiband', 0.4), fx('Convolve', 0.35, { Space: 'Tube' }), macros(['f1_cut', 0.3], ['m1_amt', 0.4, 'm2_amt', 0.3], ['a_w1a', 0.4, 'b_w1a', 0.5], ['Convolve.mix', 0.5])]),
  // ---- Init ----
  build('Init', 'Init', [filt(1, 'Ladder LP 24', 20000, 0.1), fx('Reverb', 0), macros(['f1_cut', -0.7], ['a_pos', 1], ['a_uni', 0.4], ['Reverb.mix', 0.5])]),
  build('Init Two Osc', 'Init', [osc('a', 'Saw Stack', { uni: 5, det: 0.15 }), osc('b', 'Basic Shapes', { oct: -1, level: 0.5 }), filt(1, 'LP 24', 2000, 0.1), env(2, 0.001, 0.4, 0, 0.2), route('Env 2', 'f1_cut', 0.2), fx('Chorus', 0), fx('Reverb', 0.1), macros(['f1_cut', 0.33], ['m1_amt', 0.4], ['a_det', 0.4], ['Chorus.mix', 0.5, 'Reverb.mix', 0.4])]),
]

// ---------------- validation ----------------

const DATA_KEY = /^(name|lfo([1-9]|10)|rm[0-5]|velc|notec|arp(\d|10|11)|ms[0-2]|wtn[0-2])$/

/** Problems with a patch's keys, ranges and data. Empty = fine. */
export function validatePatch(p: VPatch): string[] {
  const e: string[] = []
  for (const [k, v] of Object.entries(p.params)) {
    if (!Object.prototype.hasOwnProperty.call(V_INDEX, k)) { e.push(`unknown param ${k}`); continue }
    const s = vspec(k)
    if (!Number.isFinite(v) || v < s.min || v > s.max) e.push(`${k} = ${v} is outside ${s.min}…${s.max}`)
    else if ((s.int || s.steps) && !Number.isInteger(v)) e.push(`${k} = ${v} must be whole`)
  }
  for (const [k, v] of Object.entries(p.data ?? {})) {
    if (!DATA_KEY.test(k)) e.push(`unknown data ${k}`)
    else if (k !== 'name' && !/^-?[\d.]+(,-?[\d.]+)*(;-?[\d.]+(,-?[\d.]+)*)*$/.test(v)) e.push(`bad data in ${k}`)
  }
  for (let i = 1; i <= V_MATRIX; i++) {
    const d = p.params[`m${i}_dst`]
    if (d !== undefined && d >= 0 && (!VELCRO_PARAMS[d] || VELCRO_PARAMS[d].fixed)) e.push(`matrix ${i} has no valid destination`)
  }
  return e
}

/** Factory check: valid patches, unique names, and macros 1–4 all reaching something audible. */
export function validateVelcroPresets(list: VPreset[] = VELCRO_PRESETS): string[] {
  const e = list === VELCRO_PRESETS ? [...buildErrors] : []
  const names = new Set<string>()
  for (const p of list) {
    if (names.has(p.name)) e.push(`${p.name}: duplicate name`)
    names.add(p.name)
    e.push(...validatePatch(p).map(m => `${p.name}: ${m}`))
    const q = p.params, on = (k: string) => q[k] ?? vspec(k).def
    for (let i = 1; i <= V_MATRIX; i++) {
      if (!on(`m${i}_src`)) continue
      const key = VELCRO_PARAMS[on(`m${i}_dst`)]?.key ?? '', head = key.split('_')[0]
      const live = /^[abcsn]$|^f[12]$/.test(head) ? on(`${head}_on`) : /^x\d+$/.test(head) ? on(`${head}_type`) : /^m\d+$/.test(head) ? on(`${head}_src`) : head === 'r' ? on('r_on') : 1
      if (!live) e.push(`${p.name}: matrix ${i} drives ${key}, which is off`)
    }
    for (let m = 1; m <= 4; m++) if (!Array.from({ length: V_MATRIX }, (_, i) => on(`m${i + 1}_src`)).includes(30 + m)) e.push(`${p.name}: macro ${m} unused`)
  }
  return e
}

/** Clean an imported patch: unknown keys dropped, values clamped. null = nothing usable. */
export function sanitizePatch(raw: unknown): VPatch | null {
  const r = raw as VPatch | null
  if (!r || typeof r !== 'object' || !r.params || typeof r.params !== 'object') return null
  const params: Record<string, number> = {}
  for (const [k, v] of Object.entries(r.params)) {
    if (!Object.prototype.hasOwnProperty.call(V_INDEX, k) || typeof v !== 'number' || !Number.isFinite(v)) continue
    const s = vspec(k), c = Math.max(s.min, Math.min(s.max, v))
    params[k] = s.int || s.steps ? Math.round(c) : c
  }
  const strs = (o: unknown, ok: RegExp) => Object.fromEntries(Object.entries(o && typeof o === 'object' ? o : {})
    .filter((x): x is [string, string] => ok.test(x[0]) && typeof x[1] === 'string' && x[1].length < 20000))
  const slot = /^\d{1,2}\.[0-3]$/
  return { params, data: strs(r.data, DATA_KEY), layers: strs(r.layers, slot), layerNames: strs(r.layerNames, slot) }
}

// ---------------- randomise ----------------

/** A playable random patch: same seed, same patch. */
export function randomPreset(seed: number): VPreset {
  const r = rng(seed)
  const one = <T,>(l: readonly T[]): T => l[Math.floor(r() * l.length)]
  const u = (a: number, b: number) => a + r() * (b - a)
  const yes = (p: number) => r() < p
  const lg = (a: number, b: number) => a * Math.pow(b / a, r())
  const style = one(['Bass', 'Lead', 'Pad', 'Keys', 'Pluck'] as const)
  const bass = style === 'Bass', pad = style === 'Pad', short = style === 'Pluck' || style === 'Keys'
  const WARP = ['Off', 'Off', 'Sync', 'Bend +', 'Bend -', 'Bend +/-', 'PWM', 'Asym +', 'Mirror', 'Quantize', 'Odd/Even', 'LPF', 'Tube', 'Soft Clip', 'Sine Fold', 'Soft Sat']
  const LP = ['Ladder LP 12', 'Ladder LP 24', 'LP 12', 'LP 24', 'Gallic LP', 'Zero-Delay LP', 'Clean Ladder', 'Diode Ladder', 'LP+Peak', 'LP+Notch']
  const ops: Op[] = [
    osc('a', one(WAVETABLES), { pos: u(0, 0.8), oct: bass ? -1 : 0, uni: one(bass ? [1, 1, 2, 3] : [1, 3, 5, 7]), det: u(0.08, 0.28), w1: one(WARP), w1a: u(0.05, 0.45), rand: short ? 0.2 : 1 }),
    filt(1, one(LP), bass ? lg(250, 1200) : short ? lg(500, 3000) : lg(900, 6000), u(0.05, 0.4), { key: u(0.2, 0.6), drv: yes(0.3) ? u(0, 0.4) : 0 }),
    env(1, pad ? lg(0.3, 1.5) : lg(0.001, 0.01), short ? lg(0.25, 2) : lg(0.6, 2), short ? 0 : u(0.6, 1), pad ? lg(0.8, 3) : lg(0.08, 0.5)),
    env(2, pad ? lg(0.4, 2) : 0.001, lg(0.1, 0.9), u(0, 0.3), lg(0.1, 0.6)),
    lfo(1, one(['Sine', 'Triangle', 'Saw Down', 'Steps 8']), one(pad ? ['4 bar', '2 bar', '1 bar'] : ['1 bar', '1/2', '1/4', '1/8']), { trig: pad ? 'Free' : 'Retrig' }),
    route('Env 2', 'f1_cut', u(0.1, 0.4)),
    route('LFO 1', one(['a_pos', 'a_w1a', 'f1_cut']), u(0.08, 0.35)),
    route('Velocity', 'f1_cut', u(0.03, 0.12)),
  ]
  const second = yes(0.7)
  // consonant intervals only
  if (second) ops.push(osc('b', one(WAVETABLES), { pos: u(0, 0.8), oct: bass ? -1 : one([-1, 0, 1]), semi: one([0, 0, 0, 0, 7]), fine: Math.round(u(-9, 9)), level: u(0.25, 0.6) }))
  if (bass) ops.push(sub('Sine', u(0.4, 0.65)), mono(u(0, 0.08)))
  if (yes(0.2)) ops.push(noise(one(['White', 'Pink']), u(0.03, 0.12)))
  const colour = one(['Distortion', 'Chorus', 'Phaser', 'Hyper', 'Flanger'])
  ops.push(fx(colour, u(0.1, 0.4), colour === 'Distortion' ? { Drive: u(0.15, 0.4) } : {}))
  if (!bass) ops.push(fx('Delay', u(0.08, 0.28), { Time: one(['1/8', '1/8.', '1/4']), Mode: one(['Stereo', 'Ping-Pong']) }))
  ops.push(fx('Reverb', bass ? u(0, 0.08) : u(0.12, 0.4), { Type: one(['Plate', 'Hall', 'Room']) }))
  ops.push(macros(['f1_cut', 0.3], ['m2_amt', 0.4], ['a_w1a', 0.4, 'a_pos', 0.3], ['Reverb.mix', 0.4]))
  return build(`Random ${seed}`, style, ops)
}

/** Which filters, effects and warps the factory set uses. */
export const coverage = () => {
  const used = (re: RegExp) => new Set(VELCRO_PRESETS.flatMap(p => Object.entries(p.params).filter(([k]) => re.test(k)).map(([, v]) => v)))
  return { filters: [...used(/^f\d_type$/)].map(i => FILTERS[i]), fx: [...used(/^x\d+_type$/)].map(i => VFX[i].name), warps: [...used(/^[abc]_w\d$/)].map(i => vspec('a_w1').steps![i]) }
}

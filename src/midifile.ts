// Standard MIDI File (.mid / .midi) reader — formats 0 and 1, PPQ timing.
//
// Produces one part per MIDI track × channel that has notes, with ticks
// rescaled to the app's PPQ (96) and velocities to 0..1. Note-on with
// velocity 0 is a note-off; overlapping notes of the same pitch pair off
// first-in-first-out; notes still held at the end of the track end there.
// SMPTE-timed files (rare: film/post) are converted at 120 BPM.

import { PPQ, type Note } from './types'

export type MidiPart = {
  /** track name (meta 0x03), or '' */
  name: string
  /** 0-based MIDI channel (9 = GM drums) */
  channel: number
  /** last program change before the first note (GM 0..127), -1 = none */
  program: number
  /** in app ticks (PPQ 96), sorted by start */
  notes: Note[]
}

export type MidiFile = {
  parts: MidiPart[]
  /** first tempo in the file (BPM), null = none (120 assumed) */
  bpm: number | null
  /** first time signature, null = none */
  timeSig: [number, number] | null
  /** end of the last note, in app ticks */
  endTicks: number
}

class Reader {
  pos = 0
  constructor(public d: DataView, public end = d.byteLength) {}
  u8() { if (this.pos >= this.end) throw new Error('Unexpected end of MIDI data'); return this.d.getUint8(this.pos++) }
  u16() { const v = this.d.getUint16(this.pos); this.pos += 2; return v }
  u32() { const v = this.d.getUint32(this.pos); this.pos += 4; return v }
  str(n: number) { let s = ''; for (let i = 0; i < n; i++) s += String.fromCharCode(this.d.getUint8(this.pos + i)); this.pos += n; return s }
  vlq() { let v = 0; for (let i = 0; i < 4; i++) { const b = this.u8(); v = (v << 7) | (b & 0x7f); if (!(b & 0x80)) return v } return v }
}

export function parseMidi(buf: ArrayBuffer): MidiFile {
  const d = new DataView(buf)
  const r = new Reader(d)
  if (buf.byteLength < 14 || r.str(4) !== 'MThd') throw new Error('Not a MIDI file')
  const hlen = r.u32()
  const format = r.u16()
  const ntracks = r.u16()
  const division = r.u16()
  r.pos = 8 + hlen
  if (format > 1) throw new Error('MIDI format 2 (pattern files) isn’t supported')
  // ticks per quarter note; SMPTE division → frames × subframes per second at 120 BPM
  const tpq = division & 0x8000
    ? ((256 - (division >> 8)) * (division & 0xff)) / 2
    : division || 96
  const scale = PPQ / tpq

  let bpm: number | null = null
  let timeSig: [number, number] | null = null
  const parts: MidiPart[] = []
  let endTicks = 0

  for (let t = 0; t < ntracks && r.pos + 8 <= buf.byteLength; t++) {
    const id = r.str(4)
    const len = r.u32()
    const start = r.pos
    const stop = Math.min(buf.byteLength, start + len)
    if (id !== 'MTrk') { r.pos = stop; continue }
    const tr = new Reader(d, stop); tr.pos = start
    let tick = 0
    let status = 0
    let name = ''
    const program = new Array(16).fill(-1)
    const firstProgram = new Array(16).fill(-1)
    const open = new Map<number, { s: number; v: number }[]>()   // (ch << 7 | pitch) → FIFO
    const byCh = new Map<number, Note[]>()
    const finish = (ch: number, p: number, at: number) => {
      const q = open.get((ch << 7) | p)
      const on = q?.shift()
      if (!on) return
      const s = Math.round(on.s * scale)
      const dd = Math.max(1, Math.round(at * scale) - s)
      let list = byCh.get(ch)
      if (!list) { list = []; byCh.set(ch, list); firstProgram[ch] = program[ch] }
      list.push({ p, s, d: dd, v: Math.max(0.02, Math.min(1, on.v / 127)), pr: 1 })
      endTicks = Math.max(endTicks, s + dd)
    }
    try {
      while (tr.pos < stop) {
        tick += tr.vlq()
        let b = tr.u8()
        if (b === 0xff) {                       // meta
          const type = tr.u8(); const l = tr.vlq(); const at = tr.pos
          if (type === 0x03 && !name) name = tr.str(l).replace(/\0/g, '').trim()
          else if (type === 0x51 && l === 3 && bpm === null) {
            const us = (d.getUint8(at) << 16) | (d.getUint8(at + 1) << 8) | d.getUint8(at + 2)
            if (us > 0) bpm = Math.round((60_000_000 / us) * 100) / 100
          } else if (type === 0x58 && l >= 2 && timeSig === null) timeSig = [d.getUint8(at), 2 ** d.getUint8(at + 1)]
          else if (type === 0x2f) break
          tr.pos = at + l
          continue
        }
        if (b === 0xf0 || b === 0xf7) { tr.pos += tr.vlq(); continue }   // sysex
        if (b < 0x80) { tr.pos--; b = status }                           // running status
        else status = b
        const cmd = b & 0xf0, ch = b & 0x0f
        if (cmd === 0xc0 || cmd === 0xd0) { const v = tr.u8(); if (cmd === 0xc0) program[ch] = v; continue }
        const a1 = tr.u8(), a2 = tr.u8()
        if (cmd === 0x90 && a2 > 0) {
          const k = (ch << 7) | a1
          const q = open.get(k) ?? []
          q.push({ s: tick, v: a2 }); open.set(k, q)
        } else if (cmd === 0x80 || cmd === 0x90) finish(ch, a1, tick)
      }
    } catch { /* truncated track: keep what was read */ }
    // still held at the end of the track: end them there
    for (const [k, q] of open) while (q.length) finish(k >> 7, k & 0x7f, Math.max(tick, q[0].s + tpq / 4))
    for (const [ch, notes] of byCh) {
      notes.sort((a, b) => a.s - b.s || a.p - b.p)
      parts.push({ name, channel: ch, program: firstProgram[ch], notes })
    }
    r.pos = stop
  }
  return { parts, bpm, timeSig, endTicks }
}

// ---------------- General MIDI helpers ----------------

/** GM percussion note → Drum Kit pad (0 kick, 1 snare, 2 clap, 3 closed
 *  hat, 4 open hat, 5 tom, 6 perc, 7 crash/ride). */
export function gmDrumPad(note: number): number {
  if (note === 35 || note === 36) return 0
  if (note === 38 || note === 40 || note === 37) return 1
  if (note === 39) return 2
  if (note === 42 || note === 44) return 3
  if (note === 46) return 4
  if ([41, 43, 45, 47, 48, 50].includes(note)) return 5
  if ([49, 51, 52, 53, 55, 57, 59].includes(note)) return 7
  return 6
}

/** Rough role of a melodic part, for the browser category and instrument. */
export function partRole(part: MidiPart): 'Bass' | 'Chords' | 'Melody' {
  const prog = part.program
  if (prog >= 32 && prog <= 39) return 'Bass'
  const n = part.notes
  if (!n.length) return 'Melody'
  const avg = n.reduce((s, x) => s + x.p, 0) / n.length
  if (avg < 48) return 'Bass'
  // chords: many notes start together
  let stacked = 0
  for (let i = 1; i < n.length; i++) if (n[i].s === n[i - 1].s) stacked++
  if (stacked / n.length > 0.3) return 'Chords'
  return 'Melody'
}

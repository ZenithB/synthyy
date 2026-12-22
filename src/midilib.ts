// Imported MIDI files: the user's own MIDI loops ("My MIDI" in the
// browser's MIDI Loops section) and the "new tracks, ready to play" import.
//
// Library entries live in this browser's IndexedDB (like the sample bank —
// a personal library, not part of the project, not shared); a loop placed in
// a project is ordinary clip data and syncs like any other clip. One entry
// per MIDI track × channel with notes; GM drum parts (channel 10) are mapped
// onto Drum Kit pads at import. Imported notes keep their real pitches (they
// are not transposed into the project key like the built-in loops).

import { BAR, type Note } from './types'
import type { ClipJSON } from './state/doc'
import type { MidiLoop } from './packs'
import { parseMidi, gmDrumPad, partRole, type MidiFile, type MidiPart } from './midifile'

export type UserMidi = MidiLoop & { id: string; added: number; file: string }

const DB = 'synthyy-midi'
const STORE = 'loops'
let dbp: Promise<IDBDatabase> | null = null
function db(): Promise<IDBDatabase> {
  if (!dbp) dbp = new Promise((res, rej) => {
    const req = indexedDB.open(DB, 1)
    req.onupgradeneeded = () => { req.result.createObjectStore(STORE, { keyPath: 'id' }) }
    req.onsuccess = () => res(req.result)
    req.onerror = () => rej(req.error)
  })
  return dbp
}
async function tx<T>(mode: IDBTransactionMode, fn: (s: IDBObjectStore) => IDBRequest<T> | void): Promise<T | undefined> {
  const d = await db()
  return new Promise((res, rej) => {
    const t = d.transaction(STORE, mode)
    const r = fn(t.objectStore(STORE))
    t.oncomplete = () => res(r ? r.result : undefined)
    t.onerror = () => rej(t.error)
  })
}

let lib: UserMidi[] = []
let version = 0
const listeners = new Set<() => void>()
const emit = () => { version++; listeners.forEach(l => l()) }
export const subscribeMidiLib = (fn: () => void) => { listeners.add(fn); return () => { listeners.delete(fn) } }
export const midiLibVersion = () => version
export const userMidiLoops = () => lib

if (typeof indexedDB !== 'undefined') {
  tx<UserMidi[]>('readonly', s => s.getAll() as IDBRequest<UserMidi[]>)
    .then(all => { lib = (all ?? []).sort((a, b) => a.added - b.added || a.name.localeCompare(b.name)); emit() })
    .catch(() => { /* private mode: library stays session-only */ })
}

async function addToLib(items: UserMidi[]) {
  lib = [...lib, ...items]
  emit()
  try { await tx('readwrite', s => { for (const it of items) s.put(it) }) } catch { /* session only */ }
}
export async function removeUserMidi(id: string) {
  lib = lib.filter(l => l.id !== id)
  emit()
  try { await tx('readwrite', s => s.delete(id)) } catch { /* ok */ }
}
export async function clearUserMidi() {
  lib = []
  emit()
  try { await tx('readwrite', s => s.clear()) } catch { /* ok */ }
}

/** A loop dragged from the browser: built-in name, or "user:<id>". */
export function userLoopByKey(key: string): UserMidi | undefined {
  return key.startsWith('user:') ? lib.find(l => l.id === key.slice(5)) : undefined
}

// ---------------- parsing → parts ----------------

export type ParsedMidiFile = { file: string; midi: MidiFile | null; error?: string }

export async function readMidiFiles(files: File[]): Promise<ParsedMidiFile[]> {
  const out: ParsedMidiFile[] = []
  for (const f of files) {
    try { out.push({ file: f.name, midi: parseMidi(await f.arrayBuffer()) }) }
    catch (e) { out.push({ file: f.name, midi: null, error: (e as Error).message }) }
  }
  return out
}

export const isMidiFile = (f: File) => /\.(mid|midi|smf|kar)$/i.test(f.name) || f.type === 'audio/midi' || f.type === 'audio/x-midi'

const baseName = (file: string) => file.replace(/\.(mid|midi|smf|kar)$/i, '')

/** Clip length: the part's end rounded up to whole bars (at least 1). */
const barsFor = (notes: Note[]) => Math.max(1, Math.ceil(notes.reduce((m, n) => Math.max(m, n.s + n.d), 0) / BAR))

function rec(notes: Note[]): Record<string, Note> {
  const r: Record<string, Note> = {}
  notes.forEach((n, i) => { r[`n${i + 1}`] = n })
  return r
}

/** One importable part of a file, ready as a clip. */
export type ImportPart = {
  label: string
  drums: boolean
  role: 'Drums' | 'Bass' | 'Chords' | 'Melody'
  program: number
  clip: ClipJSON
}

export function partsOf(p: ParsedMidiFile): ImportPart[] {
  if (!p.midi) return []
  const parts = p.midi.parts.filter(x => x.notes.length)
  const many = parts.length > 1
  const base = baseName(p.file)
  return parts.map((part: MidiPart, i) => {
    const drums = part.channel === 9
    const notes = drums ? part.notes.map(n => ({ ...n, p: gmDrumPad(n.p) })) : part.notes
    const label = many ? `${base} · ${part.name || (drums ? 'Drums' : `Part ${i + 1}`)}` : base
    return {
      label, drums, role: drums ? 'Drums' : partRole(part), program: part.program,
      clip: { name: label, color: drums ? 0 : 3, len: barsFor(notes) * BAR, notes: rec(notes) },
    }
  })
}

/** Option 1: every part into the library (My MIDI). */
export async function addPartsToLibrary(files: ParsedMidiFile[]): Promise<number> {
  const now = Date.now()
  const items: UserMidi[] = []
  files.forEach((f, fi) => partsOf(f).forEach((p, pi) => items.push({
    id: `${now.toString(36)}-${fi}-${pi}-${Math.random().toString(36).slice(2, 7)}`,
    added: now + fi * 100 + pi, file: f.file,
    name: p.label, cat: p.role === 'Drums' ? 'Drums' : p.role, forDrums: p.drums, user: true, clip: p.clip,
  })))
  await addToLib(items)
  return items.length
}

/** GM program (0..127) → the closest built-in preset name. */
export function presetForProgram(program: number, role: ImportPart['role']): string {
  const p = program
  if (p >= 0) {
    if (p <= 7) return 'Soft Piano'
    if (p <= 15) return p === 12 || p === 13 ? 'Marimba' : 'Music Box'
    if (p <= 23) return 'Organ Duo'
    if (p <= 31) return 'Nylon Ghost'
    if (p <= 39) return p >= 38 ? 'Moog-ish Punch' : 'Picked Bass'
    if (p >= 52 && p <= 54) return 'Hollow Choir'
    if (p <= 55) return 'Strings-ish'
    if (p <= 63) return 'Brass Stab'
    if (p <= 79) return 'Fat Tri Flute'
    if (p <= 87) return 'Neon Saw Lead'
    if (p <= 95) return 'Warm Pad'
    if (p <= 103) return 'Glass Pad'
    if (p <= 111) return 'Koto-ish'
    if (p <= 119) return 'Steel Pan'
  }
  return role === 'Bass' ? 'Sub Bass' : role === 'Chords' ? 'Warm Pad' : 'Dream Keys'
}

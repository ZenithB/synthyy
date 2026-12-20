// Banks + Grab.
//
// A Bank is 16 slots of sample ids. Banks are a per-user, per-browser library
// (localStorage for the slot layout; the audio itself lives in the sample
// store, in the library folder "Banks/<bank name>", so every grab also shows
// up in the browser's Samples section). Like the rest of the sample store,
// banks are local: collaborators don't receive them.
//
// Grab asks the engine for a tap's retroactive window (the last seconds of a
// track, bus or the master) and turns it into a sample according to the Grab
// mode: the last complete hit (smart trim), the last 1/2/4 whole bars, or the
// raw window with silence trimmed. The result lands in the next empty slot.

import { engine } from './engine'
import {
  addGeneratedSample, pcmToWavBytes, getSampleBuffer, listSamples, deleteSample,
  renameSampleFolder, libReady,
} from './samples'
import { findHit, barWindow, trimSilence, detectPitch, noteLabel, normalize, Pcm } from './grabdsp'
import { exportProject, barTicks, trackById } from '../state/doc'
import { setUI, toast } from '../state/store'

export const BANK_SLOTS = 16
export type Bank = { id: string; name: string; slots: (string | null)[] }
export type GrabMode = 'hit' | 'bar1' | 'bar2' | 'bar4' | 'raw'
export const GRAB_MODES: { id: GrabMode; label: string; info: string }[] = [
  { id: 'hit', label: 'Hit', info: 'The last complete hit, trimmed and normalised' },
  { id: 'bar1', label: '1 bar', info: 'The last whole bar, aligned to the transport' },
  { id: 'bar2', label: '2 bars', info: 'The last two whole bars, aligned to the transport' },
  { id: 'bar4', label: '4 bars', info: 'The last four whole bars, aligned to the transport' },
  { id: 'raw', label: 'Raw', info: 'The last 8 seconds, with silence trimmed' },
]

const KEY = 'sf-banks-v1'
const MODE_KEY = 'sf-grab-mode'
type Store = { banks: Bank[]; current: string }

let state: Store = load()
let version = 0
const listeners = new Set<() => void>()

function newId() { return Math.random().toString(36).slice(2, 10) }
function emptySlots() { return Array.from({ length: BANK_SLOTS }, () => null as string | null) }

function load(): Store {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || 'null') as Store | null
    if (s && Array.isArray(s.banks) && s.banks.length) {
      s.banks.forEach(b => { b.slots = Array.from({ length: BANK_SLOTS }, (_, i) => b.slots?.[i] ?? null) })
      if (!s.banks.some(b => b.id === s.current)) s.current = s.banks[0].id
      return s
    }
  } catch { /* fresh */ }
  const b = { id: newId(), name: 'Bank 1', slots: emptySlots() }
  return { banks: [b], current: b.id }
}
function save() {
  try { localStorage.setItem(KEY, JSON.stringify(state)) } catch { /* private mode: session-only */ }
  version++
  listeners.forEach(l => l())
}

export function subscribeBanks(fn: () => void) { listeners.add(fn); return () => { listeners.delete(fn) } }
export const banksVersion = () => version
export const listBanks = () => state.banks
export const bankById = (id: string) => state.banks.find(b => b.id === id)
export const currentBank = () => bankById(state.current) ?? state.banks[0]
export const bankFolder = (b: Bank) => `Banks/${b.name}`

export function setCurrentBank(id: string) { if (bankById(id)) { state.current = id; save() } }

function uniqueName(base: string) {
  const names = new Set(state.banks.map(b => b.name))
  if (!names.has(base)) return base
  for (let i = 2; ; i++) if (!names.has(`${base} ${i}`)) return `${base} ${i}`
}

export function newBank(name?: string): Bank {
  const b = { id: newId(), name: uniqueName(name?.trim() || `Bank ${state.banks.length + 1}`), slots: emptySlots() }
  state.banks.push(b)
  state.current = b.id
  save()
  return b
}

export async function renameBank(id: string, name: string) {
  const b = bankById(id)
  const n = name.trim().replace(/\//g, '-')
  if (!b || !n || n === b.name) return
  const old = bankFolder(b)
  b.name = uniqueName(n)
  save()
  await renameSampleFolder(old, bankFolder(b)).catch(() => {})
}

/** Remove a bank. With `deleteAudio`, its samples leave the library too —
 *  except any the open project still uses. */
export async function deleteBank(id: string, deleteAudio: boolean) {
  const b = bankById(id)
  if (!b) return
  state.banks = state.banks.filter(x => x.id !== id)
  if (!state.banks.length) state.banks.push({ id: newId(), name: 'Bank 1', slots: emptySlots() })
  if (state.current === id) state.current = state.banks[0].id
  save()
  if (deleteAudio) {
    const used = projectSampleIds()
    for (const sid of b.slots) if (sid && !used.has(sid)) await deleteSample(sid).catch(() => {})
  }
}

export function setSlot(bankId: string, slot: number, sampleId: string | null) {
  const b = bankById(bankId)
  if (!b || slot < 0 || slot >= BANK_SLOTS) return
  b.slots[slot] = sampleId
  save()
}

export function swapSlots(bankId: string, a: number, c: number) {
  const b = bankById(bankId)
  if (!b || a === c) return
  ;[b.slots[a], b.slots[c]] = [b.slots[c], b.slots[a]]
  save()
}

/** Slot contents that still exist in the library (a sample deleted from the
 *  browser leaves its slot empty). */
export function slotSample(b: Bank, slot: number): { id: string; name: string } | null {
  const id = b.slots[slot]
  if (!id) return null
  if (id.startsWith('dp:')) return { id, name: id }
  const m = listSamples().find(s => s.id === id)
  return m ? { id, name: m.name } : null
}

/** Every sample id the open project references (instruments, drum pads,
 *  session and arrangement audio clips). */
export function projectSampleIds(): Set<string> {
  const p = exportProject() as any
  const ids = new Set<string>()
  for (const t of p.tracks ?? []) {
    if (t.inst?.sampleId) ids.add(t.inst.sampleId)
    for (const m of [t.inst?.padSamples, t.inst?.layers]) if (m) for (const v of Object.values(m)) if (typeof v === 'string' && v) ids.add(v)
  }
  const scan = (c: any) => { if (c?.audio?.sampleId) ids.add(c.audio.sampleId) }
  for (const c of Object.values(p.clips ?? {})) scan(c)
  for (const a of Object.values(p.arr ?? {})) scan(a)
  return ids
}

/** Store PCM in a bank: `slot` when given, else the first empty slot (a full
 *  bank rolls over into a new one). Returns where it landed. */
export async function putInBank(pcm: Pcm, name: string, bankId = state.current, slot?: number): Promise<{ bank: Bank; slot: number; id: string } | null> {
  await libReady
  let b = bankById(bankId) ?? currentBank()
  let i = slot ?? b.slots.findIndex((s, k) => !s || !slotSample(b, k))
  if (i < 0) {
    b = newBank()
    toast(`Bank full — started “${b.name}”`)
    i = 0
  }
  const ref = await addGeneratedSample(name.slice(0, 40), bankFolder(b), pcmToWavBytes(pcm.channels, pcm.sampleRate))
  b.slots[i] = ref.id
  save()
  return { bank: b, slot: i, id: ref.id }
}

/** Replace a slot's audio with an edited version: a NEW sample id (so every
 *  engine and project that cached the old audio stays consistent), the old
 *  one removed from the library unless the open project still uses it. */
export async function replaceSlotAudio(bankId: string, slot: number, pcm: Pcm, name: string) {
  const b = bankById(bankId)
  if (!b) return null
  const old = b.slots[slot]
  const res = await putInBank(pcm, name, bankId, slot)
  if (old && old !== res?.id && !old.startsWith('dp:') && !projectSampleIds().has(old)) {
    const m = listSamples().find(s => s.id === old)
    if (m && m.folder === bankFolder(b)) await deleteSample(old).catch(() => {})
  }
  return res
}

/** Decoded PCM of a stored sample (waits briefly for a background decode). */
export async function samplePcm(id: string): Promise<Pcm | null> {
  let buf = getSampleBuffer(id)
  for (let i = 0; !buf && i < 40; i++) { await new Promise(r => setTimeout(r, 75)); buf = getSampleBuffer(id) }
  if (!buf) return null
  const channels: Float32Array[] = []
  for (let c = 0; c < Math.min(2, buf.numberOfChannels); c++) channels.push(buf.getChannelData(c).slice())
  return { channels, sampleRate: buf.sampleRate }
}

// ---------------- Grab ----------------

export function grabMode(): GrabMode {
  const m = localStorage.getItem(MODE_KEY) as GrabMode | null
  return m && GRAB_MODES.some(g => g.id === m) ? m : 'hit'
}
export function setGrabMode(m: GrabMode) { try { localStorage.setItem(MODE_KEY, m) } catch { /* ok */ } save() }

function targetName(target: string) {
  if (target === 'master') return 'Master'
  if (target === 'input') return 'Outside'
  return (trackById(target)?.get('name') as string | undefined) ?? 'Track'
}

/**
 * Grab Note: re-render one note of a track through the whole mix (devices,
 * buses, sends, master) with nothing else playing, trim it, and put it in
 * the current bank. Clean even when the track was buried in the song.
 */
export async function grabNote(trackId: string, pitch: number, vel = 1, holdSec = 0.25): Promise<boolean> {
  if (grabbing) return false
  grabbing = true
  try {
    toast('Rendering the note through the mix…')
    const { renderNoteThroughMix } = await import('./render')
    const raw = await renderNoteThroughMix(trackId, pitch, vel, holdSec)
    const t = raw && trimSilence(raw)
    if (!t) { toast('That note is silent — nothing to grab'); return false }
    normalize(t.channels)
    const tr = trackById(trackId)
    const src = (tr?.get('name') as string | undefined) ?? 'Track'
    const isDrum = tr?.get('kind') === 'drum'
    const note = noteLabel(440 * Math.pow(2, (pitch - 69) / 12))
    const label = isDrum ? `${src} pad ${pitch + 1}` : `${src} ${note?.name ?? pitch}`
    const res = await putInBank(t, label)
    if (!res) return false
    setUI({ bankOpen: true, bankSel: res.slot })
    toast(`Grabbed “${label}” (through the mix) → ${res.bank.name} · slot ${res.slot + 1}`)
    return true
  } catch (e) {
    console.error(e)
    toast('Could not render that note')
    return false
  } finally {
    grabbing = false
  }
}

let grabbing = false
/** Grab from a track/bus id or 'master' into the current bank. */
export async function grab(target: string, mode: GrabMode = grabMode()): Promise<boolean> {
  if (grabbing) return false
  grabbing = true
  try {
    if (!engine.started) { toast('Start the audio first (press Play once)'); return false }
    const win = await engine.grabTap(target)
    if (!win || !win.channels[0]?.length) { toast(`Nothing to grab on ${targetName(target)} yet`); return false }
    let pcm: Pcm | null
    let label: string
    const src = targetName(target)
    if (mode === 'hit') {
      pcm = findHit(win)
      const note = pcm ? noteLabel(detectPitch(pcm)) : null
      label = note ? `${src} ${note.name}` : `${src} hit`
    } else if (mode === 'raw') {
      pcm = trimSilence(win)
      label = `${src} grab`
    } else {
      const bars = mode === 'bar1' ? 1 : mode === 'bar2' ? 2 : 4
      if (win.endTicks === null) { toast('Bar grabs follow the transport — press Play first'); return false }
      pcm = barWindow(win, win.endTicks, win.bpm, bars, barTicks())
      if (!pcm) { toast(`Not enough audio yet for ${bars} bar${bars > 1 ? 's' : ''} (Grab remembers 8 seconds)`); return false }
      label = `${src} ${bars}bar ${Math.round(win.bpm)}bpm`
    }
    if (!pcm) { toast(`${src} is silent — nothing to grab`); return false }
    const res = await putInBank(pcm, label)
    if (!res) return false
    setUI({ bankOpen: true, bankSel: res.slot })
    toast(`Grabbed “${label}” → ${res.bank.name} · slot ${res.slot + 1}`)
    return true
  } finally {
    grabbing = false
  }
}

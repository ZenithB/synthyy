// The Bank: where Grab lands, plus a small sample editor.
//
// Right-hand dock (like Chat). Top: bank picker, Grab mode, Grab Master and
// a quick Record (mic → next empty slot). Middle: 16 slots — click to select
// and hear, drag a slot onto a pad / sampler / timeline, drag slots onto each
// other to reorder, drag the BANK chip onto a drum device to load the whole
// bank. Bottom: the editor for the selected slot (trim, fades, gain,
// normalise, reverse, pitch, detected note, chop) — non-destructive until
// Apply, with its own undo.

import React, { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { engine } from '../audio/engine'
import {
  BANK_SLOTS, GRAB_MODES, listBanks, currentBank, setCurrentBank, newBank, renameBank, deleteBank,
  setSlot, swapSlots, slotSample, subscribeBanks, banksVersion, grab, grabMode, setGrabMode,
  samplePcm, replaceSlotAudio, putInBank, bankFolder, Bank, GrabMode,
} from '../audio/bank'
import {
  applyEdit, chop, detectPitch, noteLabel, waveformPeaks, NEUTRAL_EDIT, SampleEdit, Pcm,
} from '../audio/grabdsp'
import {
  subscribeSampleLib, sampleLibVersion, renameSample, moveSample, importSampleFile, looksLikeAudio,
  startSampleRecording, stopSampleRecording, isRecordingSample, pcmToWavBytes, listSamples,
} from '../audio/samples'
import { ensureFeatures, cachedFeat, mapXY, similarTo } from '../audio/soundmap'
import { setUI, toast, ui, useUI } from '../state/store'
import { listenSources, startListening, stopListening, listeningTo, subscribeListen, listenVersion, ListenSource } from '../audio/outside'
import { Icon } from './icons'
import { Knob, openMenu } from './widgets'
import { learnMenuItems, LearnBadge } from './midiLearnMenu'
import { confirmDialog, promptDialog } from './dialogs'
import type { ParamSpec } from '../audio/schema'

function useBanks() {
  useSyncExternalStore(subscribeBanks, banksVersion)
  useSyncExternalStore(subscribeSampleLib, sampleLibVersion)
  return { banks: listBanks(), bank: currentBank() }
}

/** Decoded PCM per sample id, shared by the slot thumbnails and the editor. */
const pcmCache = new Map<string, Pcm>()
function usePcm(id: string | null): Pcm | null {
  const [pcm, setPcm] = useState<Pcm | null>(id ? pcmCache.get(id) ?? null : null)
  useEffect(() => {
    let live = true
    if (!id) { setPcm(null); return }
    const hit = pcmCache.get(id)
    if (hit) { setPcm(hit); return }
    setPcm(null)
    samplePcm(id).then(p => { if (p) pcmCache.set(id, p); if (live) setPcm(p) })
    return () => { live = false }
  }, [id])
  return pcm
}

function drawWave(cv: HTMLCanvasElement | null, pcm: Pcm | null, color: string, opts?: { start?: number; end?: number; fadeIn?: number; fadeOut?: number }) {
  if (!cv) return
  const dpr = window.devicePixelRatio || 1
  const w = Math.max(1, Math.round(cv.clientWidth * dpr)), h = Math.max(1, Math.round(cv.clientHeight * dpr))
  if (cv.width !== w) cv.width = w
  if (cv.height !== h) cv.height = h
  const g = cv.getContext('2d')
  if (!g) return
  g.clearRect(0, 0, w, h)
  if (!pcm) return
  const pk = waveformPeaks(pcm.channels, w)
  const mid = h / 2
  g.fillStyle = color
  for (let x = 0; x < w; x++) {
    const lo = pk[2 * x], hi = pk[2 * x + 1]
    const y0 = mid - hi * mid * 0.95, y1 = mid - lo * mid * 0.95
    g.fillRect(x, y0, 1, Math.max(1, y1 - y0))
  }
  if (opts && opts.start !== undefined && opts.end !== undefined) {
    const a = Math.min(opts.start, opts.end) * w, b = Math.max(opts.start, opts.end) * w
    g.fillStyle = 'rgba(0,0,0,0.55)'
    g.fillRect(0, 0, a, h)
    g.fillRect(b, 0, w - b, h)
    const dur = (pcm.channels[0]?.length ?? 1) / pcm.sampleRate
    const fi = ((opts.fadeIn ?? 0) / dur) * w, fo = ((opts.fadeOut ?? 0) / dur) * w
    g.strokeStyle = 'rgba(255,255,255,0.7)'
    g.lineWidth = Math.max(1, dpr)
    g.beginPath(); g.moveTo(a, h); g.lineTo(a + fi, 0); g.lineTo(b - fo, 0); g.lineTo(b, h); g.stroke()
    g.fillStyle = 'rgba(255,255,255,0.9)'
    g.fillRect(a - dpr, 0, 2 * dpr, h)
    g.fillRect(b - dpr, 0, 2 * dpr, h)
  }
}

function SlotThumb({ id }: { id: string }) {
  const pcm = usePcm(id)
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => { drawWave(ref.current, pcm, 'rgba(255,255,255,0.55)') }, [pcm])
  return <canvas ref={ref} className="bank-thumb" />
}

function Slot({ bank, i, sel }: { bank: Bank; i: number; sel: boolean }) {
  const s = slotSample(bank, i)
  const [over, setOver] = useState(false)
  const play = async () => {
    setUI({ bankSel: i })
    if (!s) return
    const p = pcmCache.get(s.id) ?? await samplePcm(s.id)
    if (p) { pcmCache.set(s.id, p); engine.previewPcm(p.channels, p.sampleRate) }
  }
  const learnT = { kind: 'bank' as const, bankId: bank.id, slot: i }
  const menu = s ? [
    { label: <><Icon name="play" size={11} /> Play</>, fn: play },
    ...learnMenuItems(learnT, `Bank slot ${i + 1}`),
    { label: <><Icon name="pencil" size={11} /> Rename…</>, fn: async () => { const n = await promptDialog('Rename sample', s.name); if (n) await renameSample(s.id, n) } },
    { label: <><Icon name="download" size={11} /> Download WAV</>, fn: async () => {
      const p = await samplePcm(s.id); if (!p) return
      const url = URL.createObjectURL(new Blob([pcmToWavBytes(p.channels, p.sampleRate)], { type: 'audio/wav' }))
      const a = document.createElement('a'); a.href = url; a.download = `${s.name}.wav`; a.click()
      setTimeout(() => URL.revokeObjectURL(url), 5000)
    } },
    { label: <><Icon name="close" size={11} /> Clear slot (keep in library)</>, fn: () => setSlot(bank.id, i, null) },
  ] : [
    { label: <><Icon name="sampler" size={11} /> Load audio file…</>, fn: () => pickInto(bank, i) },
    ...learnMenuItems(learnT, `Bank slot ${i + 1}`),
  ]
  return (
    <div
      className={`bank-slot ${sel ? 'sel' : ''} ${s ? 'full' : ''} ${over ? 'over' : ''}`}
      draggable={!!s}
      onClick={play}
      onContextMenu={e => openMenu(e, menu)}
      onDragStart={e => {
        if (!s) return
        e.dataTransfer.setData('stg/sample', `${s.id}::${s.name}`)   // pads, samplers, timeline
        e.dataTransfer.setData('stg/bankslot', `${bank.id}:${i}`)     // reorder inside the bank
        e.dataTransfer.effectAllowed = 'copyMove'
      }}
      onDragOver={e => {
        const ty = e.dataTransfer.types
        if (ty.includes('stg/bankslot') || ty.includes('stg/sample') || ty.includes('Files')) { e.preventDefault(); setOver(true) }
      }}
      onDragLeave={() => setOver(false)}
      onDrop={async e => {
        e.preventDefault(); setOver(false)
        const from = e.dataTransfer.getData('stg/bankslot')
        if (from) { const [bid, k] = from.split(':'); if (bid === bank.id) { swapSlots(bank.id, +k, i); return } }
        const smp = e.dataTransfer.getData('stg/sample')
        if (smp) { setSlot(bank.id, i, smp.split('::')[0]); setUI({ bankSel: i }); return }
        const f = [...e.dataTransfer.files].find(looksLikeAudio)
        if (f) await importInto(bank, i, f)
      }}
      data-info={s ? `Slot ${i + 1}: “${s.name}” · click to hear · drag onto a pad, sampler or the timeline · right-click for more` : `Slot ${i + 1} (empty) · Grab fills the next empty slot · drop a sample or audio file here`}
    >
      <span className="bank-num">{i + 1}</span>
      <LearnBadge t={learnT} />
      {s && <SlotThumb id={s.id} />}
      <span className="bank-name">{s ? s.name : ''}</span>
    </div>
  )
}

async function importInto(bank: Bank, i: number, f: File) {
  try {
    const ref = await importSampleFile(f, bankFolder(bank))
    setSlot(bank.id, i, ref.id)
    setUI({ bankSel: i })
  } catch { toast('Could not decode that audio file') }
}
function pickInto(bank: Bank, i: number) {
  const input = document.createElement('input')
  input.type = 'file'; input.accept = 'audio/*'
  input.onchange = () => { const f = input.files?.[0]; if (f) void importInto(bank, i, f) }
  input.click()
}

// ---------------- editor ----------------

const GAIN_SPEC: ParamSpec = { key: 'gain', label: 'Gain', min: -24, max: 24, def: 0, fmt: v => `${v > 0 ? '+' : ''}${v.toFixed(1)}dB` }
const PITCH_SPEC: ParamSpec = { key: 'pitch', label: 'Pitch', min: -24, max: 24, def: 0, int: true, fmt: v => `${v > 0 ? '+' : ''}${Math.round(v)}st` }
const FADE_IN_SPEC: ParamSpec = { key: 'fi', label: 'Fade in', min: 0, max: 0.5, def: 0, fmt: v => `${Math.round(v * 1000)}ms` }
const FADE_OUT_SPEC: ParamSpec = { key: 'fo', label: 'Fade out', min: 0, max: 2, def: 0, fmt: v => `${Math.round(v * 1000)}ms` }

function Editor({ bank, slot }: { bank: Bank; slot: number }) {
  const s = slotSample(bank, slot)
  const src = usePcm(s?.id ?? null)
  const [edit, setEdit] = useState<SampleEdit>(NEUTRAL_EDIT)
  const [hist, setHist] = useState<{ past: SampleEdit[]; future: SampleEdit[] }>({ past: [], future: [] })
  const [busy, setBusy] = useState(false)
  const ref = useRef<HTMLCanvasElement>(null)
  // a different slot (or new audio in it) starts a fresh edit
  useEffect(() => { setEdit(NEUTRAL_EDIT); setHist({ past: [], future: [] }) }, [s?.id])
  useEffect(() => {
    const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#7cf'
    drawWave(ref.current, src, accent, { start: edit.start, end: edit.end, fadeIn: edit.fadeIn, fadeOut: edit.fadeOut })
  }, [src, edit])
    // a note name only means something for a single pitched hit, not a loop
  const note = useMemo(() => {
    if (!src) return null
    const p = applyEdit(src, edit)
    return (p.channels[0]?.length ?? 0) / p.sampleRate <= 2 ? noteLabel(detectPitch(p)) : null
  }, [src, edit])
  const dirty = JSON.stringify(edit) !== JSON.stringify(NEUTRAL_EDIT)

  if (!s) return <div className="bank-editor empty">Select a filled slot to edit it. Press <b>N</b> to grab the selected track, or use Grab Master above.</div>
  if (!src) return <div className="bank-editor empty">Loading…</div>

  const change = (patch: Partial<SampleEdit>, record = true) => {
    if (record) setHist(h => ({ past: [...h.past.slice(-49), edit], future: [] }))
    setEdit(e => ({ ...e, ...patch }))
  }
  const undo = () => setHist(h => {
    if (!h.past.length) return h
    const prev = h.past[h.past.length - 1]
    setEdit(prev)
    return { past: h.past.slice(0, -1), future: [edit, ...h.future] }
  })
  const redo = () => setHist(h => {
    if (!h.future.length) return h
    const next = h.future[0]
    setEdit(next)
    return { past: [...h.past, edit], future: h.future.slice(1) }
  })
  const preview = () => { const p = applyEdit(src, edit); engine.previewPcm(p.channels, p.sampleRate) }

  // drag the start/end handles (whichever is nearer the pointer)
  const onPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const cv = e.currentTarget
    const rect = cv.getBoundingClientRect()
    const pos = (ev: { clientX: number }) => Math.min(1, Math.max(0, (ev.clientX - rect.left) / rect.width))
    const x = pos(e)
    const which: 'start' | 'end' = Math.abs(x - edit.start) <= Math.abs(x - edit.end) ? 'start' : 'end'
    change({ [which]: x })
    cv.setPointerCapture(e.pointerId)
    const move = (ev: PointerEvent) => change({ [which]: pos(ev) }, false)
    const up = () => { cv.removeEventListener('pointermove', move); cv.removeEventListener('pointerup', up); preview() }
    cv.addEventListener('pointermove', move)
    cv.addEventListener('pointerup', up)
  }

  const apply = async () => {
    setBusy(true)
    try {
      const out = applyEdit(src, edit)
      const res = await replaceSlotAudio(bank.id, slot, out, s.name)
      if (res) { pcmCache.set(res.id, out); toast(`Saved “${s.name}”`) }
    } finally { setBusy(false) }
  }
  const doChop = async () => {
    const parts = chop(applyEdit(src, edit))
    if (parts.length < 2) { toast('No separate hits found to chop'); return }
    const empty = bank.slots.map((_, k) => k).filter(k => k !== slot && !slotSample(bank, k))
    if (!empty.length) { toast('No empty slots in this bank for the slices'); return }
    setBusy(true)
    try {
      let n = 0
      for (const p of parts) {
        const k = empty[n]; if (k === undefined) break
        await putInBank(p, `${s.name} ${n + 1}`, bank.id, k)
        n++
      }
      toast(`Chopped into ${n} slice${n === 1 ? '' : 's'}${n < parts.length ? ` (${parts.length - n} more did not fit)` : ''}`)
    } finally { setBusy(false) }
  }
  const len = (src.channels[0]?.length ?? 0) / src.sampleRate
  const sel = Math.abs(edit.end - edit.start) * len / Math.pow(2, edit.pitch / 12)
  return (
    <div className="bank-editor">
      <div className="bank-ed-head">
        <span className="bank-ed-title" title={s.name}>{s.name}</span>
        <span className="bank-ed-meta">{sel < 1 ? `${Math.round(sel * 1000)} ms` : `${sel.toFixed(2)} s`}{note ? ` · ${note.name}${note.cents ? ` ${note.cents > 0 ? '+' : ''}${note.cents}c` : ''}` : ''}</span>
      </div>
      <canvas ref={ref} className="bank-wave" onPointerDown={onPointerDown}
        data-info="Drag to set the start and end (the nearer handle moves). Release to hear it." />
      <div className="bank-ed-knobs">
        <Knob spec={GAIN_SPEC} value={edit.gainDb} onChange={v => change({ gainDb: v }, false)} size={34} learn={{ id: 'live|bank-gain', label: 'Bank editor gain (while shown)' }} />
        <Knob spec={PITCH_SPEC} value={edit.pitch} onChange={v => change({ pitch: Math.round(v) }, false)} size={34} learn={{ id: 'live|bank-pitch', label: 'Bank editor pitch (while shown)' }} />
        <Knob spec={FADE_IN_SPEC} value={edit.fadeIn} onChange={v => change({ fadeIn: v }, false)} size={34} learn={{ id: 'live|bank-fadein', label: 'Bank editor fade in (while shown)' }} />
        <Knob spec={FADE_OUT_SPEC} value={edit.fadeOut} onChange={v => change({ fadeOut: v }, false)} size={34} learn={{ id: 'live|bank-fadeout', label: 'Bank editor fade out (while shown)' }} />
      </div>
      <div className="bank-ed-btns">
        <button className={`bbtn ${edit.normalize ? 'on' : ''}`} onClick={() => change({ normalize: !edit.normalize })} data-info="Raise the peak to −1 dBFS">Normalise</button>
        <button className={`bbtn ${edit.reverse ? 'on' : ''}`} onClick={() => change({ reverse: !edit.reverse })} data-info="Play backwards">Reverse</button>
        <button className="bbtn" onClick={doChop} disabled={busy} data-info="Split at the hits into the empty slots of this bank">Chop</button>
        <button className="bbtn" onClick={() => window.dispatchEvent(new CustomEvent('sf-find-similar', { detail: s.id }))} data-info="Show this sound on the Sound map with the closest sounds in your library">Similar</button>
      </div>
      <div className="bank-ed-btns">
        <button className="icon-btn" onClick={preview} data-info="Play the edited sample"><Icon name="play" size={12} /></button>
        <button className="icon-btn" onClick={undo} disabled={!hist.past.length} data-info="Undo the last edit"><Icon name="undo" size={12} /></button>
        <button className="icon-btn" onClick={redo} disabled={!hist.future.length} data-info="Redo"><Icon name="redo" size={12} /></button>
        <span style={{ flex: 1 }} />
        <button className="bbtn" disabled={!dirty || busy} onClick={() => { setHist(h => ({ past: [...h.past, edit], future: [] })); setEdit(NEUTRAL_EDIT) }} data-info="Discard the edits">Revert</button>
        <button className="bbtn primary" disabled={!dirty || busy} onClick={apply} data-info="Save the edited sample into this slot">Apply</button>
      </div>
    </div>
  )
}

// ---------------- sound map ----------------

const MAP_LIMIT = 500
function colorOf(folder: string) {
  let h = 0
  for (let i = 0; i < folder.length; i++) h = (h * 31 + folder.charCodeAt(i)) >>> 0
  return `hsl(${h % 360} 65% 62%)`
}

function SoundMap({ bank, focusId, onFocus }: { bank: Bank; focusId: string | null; onFocus: (id: string | null) => void }) {
  useSyncExternalStore(subscribeSampleLib, sampleLibVersion)
  const lib = listSamples().slice(0, MAP_LIMIT)
  const [progress, setProgress] = useState<[number, number] | null>(null)
  const [hover, setHover] = useState<{ id: string; name: string; x: number; y: number } | null>(null)
  const [, setTick] = useState(0)
  const ref = useRef<HTMLCanvasElement>(null)
  const sel = useUI(s => s.bankSel)
  const ids = lib.map(x => x.id).join(',')
  useEffect(() => {
    let live = true
    void ensureFeatures(lib.map(x => x.id), (d, t) => { if (live) setProgress(d < t ? [d, t] : null) })
      .then(() => { if (live) { setProgress(null); setTick(t => t + 1) } })
    return () => { live = false }
  }, [ids])   // eslint-disable-line react-hooks/exhaustive-deps
  const inBank = new Set(bank.slots.filter(Boolean) as string[])
  const near = focusId ? similarTo(focusId, 8) : []
  const nearSet = new Set(near.map(n => n.id))
  const pts = lib.map(x => { const f = cachedFeat(x.id); return f ? { ...x, ...mapXY(f) } : null }).filter(Boolean) as (typeof lib[number] & { x: number; y: number })[]
  useEffect(() => {
    const cv = ref.current
    if (!cv) return
    const dpr = window.devicePixelRatio || 1
    const w = Math.round(cv.clientWidth * dpr), h = Math.round(cv.clientHeight * dpr)
    cv.width = w; cv.height = h
    const g = cv.getContext('2d')!
    g.clearRect(0, 0, w, h)
    g.strokeStyle = 'rgba(255,255,255,0.08)'
    for (let i = 1; i < 4; i++) { g.beginPath(); g.moveTo((w * i) / 4, 0); g.lineTo((w * i) / 4, h); g.moveTo(0, (h * i) / 4); g.lineTo(w, (h * i) / 4); g.stroke() }
    for (const p of pts) {
      const x = 6 * dpr + p.x * (w - 12 * dpr), y = h - (6 * dpr + p.y * (h - 12 * dpr))
      const focus = p.id === focusId, close = nearSet.has(p.id)
      g.globalAlpha = focusId && !focus && !close ? 0.35 : 1
      g.fillStyle = colorOf(p.folder)
      g.beginPath(); g.arc(x, y, (focus ? 5 : close ? 4 : 3) * dpr, 0, Math.PI * 2); g.fill()
      if (inBank.has(p.id) || focus) { g.strokeStyle = focus ? '#fff' : 'rgba(255,255,255,0.7)'; g.lineWidth = dpr; g.stroke() }
    }
    g.globalAlpha = 1
  })
  const hit = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect()
    const mx = e.clientX - r.left, my = e.clientY - r.top
    let best: (typeof pts)[number] | null = null, bd = 64
    for (const p of pts) {
      const x = 6 + p.x * (r.width - 12), y = r.height - (6 + p.y * (r.height - 12))
      const d = (x - mx) ** 2 + (y - my) ** 2
      if (d < bd) { bd = d; best = p }
    }
    return best ? { id: best.id, name: best.name, x: mx, y: my } : null
  }
  const play = async (id: string) => { const p = await samplePcm(id); if (p) engine.previewPcm(p.channels, p.sampleRate) }
  return (
    <div className="bank-map">
      <div className="bank-map-box">
        <canvas ref={ref} className="bank-map-cv" draggable
          onMouseMove={e => setHover(hit(e))}
          onMouseLeave={() => setHover(null)}
          onClick={e => { const h = hit(e); if (h) { onFocus(h.id); void play(h.id) } }}
          onDoubleClick={e => { const h = hit(e); if (h) { setSlot(bank.id, sel, h.id); toast(`“${h.name}” → slot ${sel + 1}`) } }}
          onDragStart={e => { const h = hit(e); if (!h) { e.preventDefault(); return } e.dataTransfer.setData('stg/sample', `${h.id}::${h.name}`) }}
          data-info="Your sample library: left = short, right = long; bottom = dark, top = bright. Click to hear + find similar, double-click to put it in the selected slot, drag onto a pad." />
        <span className="bank-map-ax x">short → long</span>
        <span className="bank-map-ax y">dark → bright</span>
        {hover && <span className="bank-map-tip" style={{ left: hover.x + 8, top: hover.y - 6 }}>{hover.name}</span>}
        {progress && <span className="bank-map-busy">Analysing {progress[0]}/{progress[1]}…</span>}
      </div>
      {focusId && (
        <div className="bank-similar">
          <div className="bank-similar-head">Similar to “{lib.find(x => x.id === focusId)?.name ?? '…'}”</div>
          {near.length === 0 && <div className="bank-similar-empty">Nothing close yet — grab or import more sounds</div>}
          {near.map(n => (
            <div key={n.id} className="bank-similar-row" draggable
              onDragStart={e => e.dataTransfer.setData('stg/sample', `${n.id}::${n.name}`)}
              onClick={() => void play(n.id)}
              data-info="Click to hear · drag onto a pad or slot · + puts it in the selected slot">
              <span className="bank-similar-name">{n.name}</span>
              <button className="icon-btn" onClick={e => { e.stopPropagation(); setSlot(bank.id, sel, n.id); toast(`“${n.name}” → slot ${sel + 1}`) }}><Icon name="plus" size={10} /></button>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

// ---------------- outside capture ----------------

function OutsideRow() {
  useSyncExternalStore(subscribeListen, listenVersion)
  const live = listeningTo()
  const [sources, setSources] = useState<ListenSource[] | null>(null)
  const [pick, setPick] = useState<string>('')
  const load = async () => { const s = await listenSources(); setSources(s); if (!pick && s[0]) setPick(s[0].id) }
  useEffect(() => { void load() }, [])   // eslint-disable-line react-hooks/exhaustive-deps
  const toggle = async () => {
    if (live) { stopListening(); return }
    const id = pick || sources?.[0]?.id
    if (!id) { toast('No inputs found'); return }
    if (await startListening(id)) toast('Listening — play the sound, then press Grab outside')
    void load()   // labels appear once permission is granted
  }
  return (
    <div className="bank-outside" data-info="Grab from outside the song: a mic or interface input, a browser tab or the screen (browser), or on Windows any app via a Loopback device">
      <select className="device-select" value={live ?? pick} disabled={!!live}
        onFocus={() => { if (!sources) void load() }}
        onChange={e => setPick(e.target.value)}>
        {(sources ?? []).map(s => <option key={s.id} value={s.id}>{s.label}</option>)}
        {!sources?.length && <option value="">Inputs…</option>}
      </select>
      <button className={`bbtn ${live ? 'on' : ''}`} onClick={toggle} data-info="Start or stop listening (Grab remembers the last 8 seconds of it)">
        <Icon name="mic" size={11} /> {live ? 'Listening' : 'Listen'}
      </button>
      <button className="bbtn" disabled={!live} onClick={() => void grab('input')} data-info="Grab what the outside source just played">
        <Icon name="grab" size={11} /> Grab outside
      </button>
    </div>
  )
}

// ---------------- panel ----------------

export function BankPanel() {
  const open = useUI(s => s.bankOpen)
  const sel = useUI(s => s.bankSel)
  const { banks, bank } = useBanks()
  const [recording, setRecording] = useState(isRecordingSample())
  const [view, setView] = useState<'slots' | 'map'>('slots')
  const [focus, setFocus] = useState<string | null>(null)
  const mode = grabMode()
  useEffect(() => {
    const h = (e: Event) => { setFocus((e as CustomEvent<string>).detail); setView('map') }
    window.addEventListener('sf-find-similar', h)
    return () => window.removeEventListener('sf-find-similar', h)
  }, [])
  if (!open) return null

  const toggleRec = async () => {
    if (isRecordingSample()) {
      const ref = await stopSampleRecording(); setRecording(false)
      if (!ref) return
      const slot = bank.slots.findIndex((_, k) => !slotSample(bank, k))
      await moveSample(ref.id, bankFolder(bank)).catch(() => {})
      if (slot < 0) { toast('Bank full — the recording is in the library'); return }
      setSlot(bank.id, slot, ref.id)
      setUI({ bankSel: slot })
      toast(`Recorded into slot ${slot + 1}`)
    } else {
      try { await startSampleRecording(); setRecording(true); toast('Recording from the microphone… click again to stop') }
      catch { toast('Microphone permission denied') }
    }
  }
  const bankMenu = [
    { label: <><Icon name="plus" size={11} /> New bank</>, fn: () => { newBank(); setUI({ bankSel: 0 }) } },
    { label: <><Icon name="pencil" size={11} /> Rename bank…</>, fn: async () => { const n = await promptDialog('Rename bank', bank.name); if (n) await renameBank(bank.id, n) } },
    { label: <><Icon name="close" size={11} /> Delete bank…</>, danger: true, fn: async () => {
      const ok = await confirmDialog(`Delete “${bank.name}”? Its samples are removed from your library too (any the open project uses are kept).`)
      if (ok) await deleteBank(bank.id, true)
    } },
  ]
  return (
    <div className="bank">
      <div className="panel-head">
        <span>Bank</span>
        <select className="device-select bank-pick" value={bank.id} onChange={e => { setCurrentBank(e.target.value); setUI({ bankSel: 0 }) }}
          data-info="Choose the bank Grab fills">
          {banks.map(b => <option key={b.id} value={b.id}>{b.name}</option>)}
        </select>
        <button className="icon-btn" onClick={e => openMenu(e, bankMenu)} data-info="New / rename / delete bank"><Icon name="more" size={12} /></button>
        <button className="icon-btn" onClick={() => setUI({ bankOpen: false })}><Icon name="close" size={12} /></button>
      </div>
      <div className="bank-grab">
        <div className="seg" data-info="What Grab keeps">
          {GRAB_MODES.map(m => (
            <button key={m.id} className={`seg-btn ${mode === m.id ? 'on' : ''}`} data-info={m.info}
              onClick={() => setGrabMode(m.id as GrabMode)}>{m.label}</button>
          ))}
        </div>
        <div className="bank-grab-row">
          <button className="bbtn primary" onClick={() => void grab('master')}
            data-info="Grab what the master just played (N grabs the selected track, Shift+N the master)">
            <Icon name="grab" size={12} /> Grab master
          </button>
          <button className={`bbtn ${recording ? 'rec-on' : ''}`} onClick={toggleRec}
            data-info="Record from the microphone straight into the next empty slot">
            <Icon name="rec" size={10} /> {recording ? 'Stop' : 'Record'}
          </button>
          <span className="bank-chip" draggable
            onDragStart={e => { e.dataTransfer.setData('stg/bank', bank.id); e.dataTransfer.effectAllowed = 'copy' }}
            data-info="Drag the whole bank onto a drum device to load it onto the pads">
            <Icon name="drum" size={11} /> Drag bank
          </span>
        </div>
      </div>
      <OutsideRow />
      <div className="bank-view seg">
        <button className={view === 'slots' ? 'on' : ''} onClick={() => setView('slots')}>Slots</button>
        <button className={view === 'map' ? 'on' : ''} onClick={() => setView('map')} data-info="Browse your whole library by sound, and find similar sounds">Sound map</button>
      </div>
      {view === 'map' && <SoundMap bank={bank} focusId={focus} onFocus={setFocus} />}
      <div className="bank-grid">
        {Array.from({ length: BANK_SLOTS }, (_, i) => <Slot key={i} bank={bank} i={i} sel={i === sel} />)}
      </div>
      <Editor bank={bank} slot={sel} />
    </div>
  )
}

/** Hotkeys: N grabs the selected track (or the master), Shift+N the master.
 *  (G and the other letter keys already play notes and drum pads.) */
export function grabHotkey(e: KeyboardEvent): boolean {
  if (e.key.toLowerCase() !== 'n' || e.ctrlKey || e.metaKey || e.altKey) return false
  void grab(e.shiftKey || !ui.selTrackId ? 'master' : ui.selTrackId)
  return true
}

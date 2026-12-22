// MIDI file import: drop or pick one or many .mid files and choose what to
// do with them — keep them in the browser's MIDI Loops (My MIDI) for later,
// or add a new track per part with the clip loaded in scene 1, ready to play.

import React, { useSyncExternalStore } from 'react'
import { Modal } from './widgets'
import { Icon } from './icons'
import { toast, setUI } from '../state/store'
import { scenes, clips, clipKey, jsonToClipMap, mutate, trackById, meta } from '../state/doc'
import { INST_PRESETS } from '../packs'
import { addDrumTrack, addSynthTrack } from './actions'
import { readMidiFiles, partsOf, addPartsToLibrary, presetForProgram, isMidiFile, type ParsedMidiFile, type ImportPart } from '../midilib'

let pending: ParsedMidiFile[] | null = null
let version = 0
const listeners = new Set<() => void>()
const emit = () => { version++; listeners.forEach(l => l()) }
const subscribe = (fn: () => void) => { listeners.add(fn); return () => { listeners.delete(fn) } }

/** Parse the files and ask what to do with them. */
export async function openMidiImport(files: File[]) {
  const midi = files.filter(isMidiFile)
  if (!midi.length) return
  toast(`Reading ${midi.length} MIDI file${midi.length > 1 ? 's' : ''}…`)
  pending = await readMidiFiles(midi)
  emit()
}
const close = () => { pending = null; emit() }

/** Picker for .mid files (multi-select) or a whole folder of them. */
export function pickMidiFiles(folder = false) {
  const input = document.createElement('input')
  input.type = 'file'
  input.multiple = true
  if (folder) (input as any).webkitdirectory = true
  else input.accept = '.mid,.midi,audio/midi,audio/x-midi'
  input.onchange = () => { void openMidiImport([...(input.files ?? [])]) }
  input.click()
}

/** Option 2: a new track per part, its clip in scene 1. One undo step. */
function addAsTracks(files: ParsedMidiFile[], tempo: number | null) {
  const parts: ImportPart[] = files.flatMap(partsOf)
  const scene = scenes.get(0)?.get('id') as string | undefined
  if (!scene || !parts.length) return
  let first: string | null = null
  // one transaction (one undo step) for every track, clip and the tempo
  mutate(`Import ${parts.length} MIDI part${parts.length > 1 ? 's' : ''}`, () => {
    if (tempo) meta.set('bpm', Math.round(tempo * 10) / 10)
    for (const p of parts) {
      let tid: string
      if (p.drums) tid = addDrumTrack()
      else {
        const name = presetForProgram(p.program, p.role)
        tid = addSynthTrack(INST_PRESETS.find(x => x.name === name))
      }
      trackById(tid)?.set('name', p.label)
      clips.set(clipKey(tid, scene), jsonToClipMap(p.clip))
      first ??= tid
    }
  })
  if (first) setUI({ selTrackId: first })
  toast(`${parts.length} track${parts.length > 1 ? 's' : ''} added — launch scene 1 to play them`)
}

export function MidiImportDialog() {
  useSyncExternalStore(subscribe, () => version)
  const [tempoOn, setTempoOn] = React.useState(false)
  if (!pending) return null
  const files = pending
  const ok = files.filter(f => f.midi)
  const bad = files.filter(f => !f.midi)
  const parts = ok.flatMap(partsOf)
  const drums = parts.filter(p => p.drums).length
  const empty = ok.filter(f => !partsOf(f).length)
  const bpms = [...new Set(ok.map(f => f.midi!.bpm).filter((b): b is number => !!b))]
  const fileBpm = bpms.length === 1 ? bpms[0] : null
  const curBpm = meta.get('bpm') ?? 120
  const nothing = parts.length === 0

  return (
    <Modal title={`Import ${files.length} MIDI file${files.length > 1 ? 's' : ''}`} onClose={close} width={500}>
      <div className="midi-import">
        <div className="midi-import-sum">
          {nothing
            ? 'No notes found in these files.'
            : <>{parts.length} part{parts.length > 1 ? 's' : ''} with notes{drums ? ` (${drums} drum part${drums > 1 ? 's' : ''}, mapped onto Drum Kit pads)` : ''} from {ok.length} file{ok.length > 1 ? 's' : ''}.</>}
          {bad.length > 0 && <div className="midi-import-warn">Couldn’t read {bad.length}: {bad.slice(0, 4).map(b => b.file).join(', ')}{bad.length > 4 ? '…' : ''}</div>}
          {empty.length > 0 && <div className="midi-import-warn">{empty.length} file{empty.length > 1 ? 's have' : ' has'} no notes and will be skipped.</div>}
        </div>
        <button className="midi-import-opt" disabled={nothing} onClick={async () => {
          const n = await addPartsToLibrary(ok); close()
          toast(`${n} MIDI loop${n > 1 ? 's' : ''} added to MIDI Loops › My MIDI`)
        }}>
          <Icon name="folder" size={16} />
          <span><b>Add to the MIDI folder</b><br />Keep them in the browser under MIDI Loops › My MIDI. Drag one onto a clip slot or the timeline whenever you need it.</span>
        </button>
        <button className="midi-import-opt" disabled={nothing} onClick={() => {
          addAsTracks(ok, tempoOn && fileBpm ? fileBpm : null); close()
        }}>
          <Icon name="plus" size={16} />
          <span><b>Add as new tracks, ready to play</b><br />One track per part{parts.length ? ` (${parts.length} new track${parts.length > 1 ? 's' : ''})` : ''}, each clip in scene 1. Drum parts get a Drum Kit; other parts get an instrument picked from their MIDI program.</span>
        </button>
        {fileBpm && Math.abs(fileBpm - curBpm) > 0.05 && (
          <label className="midi-import-tempo">
            <input type="checkbox" checked={tempoOn} onChange={e => setTempoOn(e.target.checked)} />
            Also set the project tempo to the file’s {fileBpm} BPM (now {curBpm}) — new tracks only
          </label>
        )}
        {parts.length > 24 && <div className="midi-import-warn">That’s a lot of tracks: the MIDI folder may be the better choice.</div>}
      </div>
    </Modal>
  )
}

/** True while the import dialog is open (tests). */
export const midiImportOpen = () => !!pending

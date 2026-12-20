// Slice to pads: chop a loop at its hits, put every slice in a new Bank and
// on Kitbash pads 1…n (layer 1), and write a MIDI clip that replays the
// slices at their original positions — the loop comes back exactly, but now
// every hit is its own pad to re-tune, re-order, choke or mutate.

import { chop } from '../audio/grabdsp'
import { samplePcm, newBank, putInBank, setCurrentBank } from '../audio/bank'
import { assignKitbashLayers, createClip, scenes, clips, clipKey, addScene, meta, barTicks, trackById } from '../state/doc'
import { KB_PAD_COUNT, KB_LAYER_COUNT } from '../audio/schema'
import { setUI, toast } from '../state/store'
import type { Note } from '../types'

export async function sliceToPads(trackId: string, sampleId: string, name: string): Promise<boolean> {
  const pcm = await samplePcm(sampleId)
  if (!pcm) { toast('Could not load that sample'); return false }
  const slices = chop(pcm, 0.5, 0.05, KB_PAD_COUNT)
  if (slices.length < 2) { toast('No separate hits found in that sample — try a drum loop'); return false }
  const bank = newBank(`Slices · ${name}`.slice(0, 40))
  const ids: string[] = []
  for (let i = 0; i < slices.length; i++) {
    const r = await putInBank(slices[i], `${name} ${i + 1}`, bank.id, i)
    if (r) ids.push(r.id)
  }
  // pads 1…n get the slices on layer 1; their other layers are cleared so
  // the loop plays back as recorded
  const assigns: { pad: number; layer: number; sampleId: string | null; name?: string }[] = []
  ids.forEach((id, pad) => {
    assigns.push({ pad, layer: 0, sampleId: id, name: `${name} ${pad + 1}` })
    for (let j = 1; j < KB_LAYER_COUNT; j++) assigns.push({ pad, layer: j, sampleId: null })
  })
  assignKitbashLayers(trackId, assigns, `Slice “${name}” to pads`)

  // the replay clip: one note per slice at its original position
  const bpm = (meta.get('bpm') as number) || 120
  const ticksPerSample = (bpm / 60) * 96 / pcm.sampleRate
  const totalTicks = (pcm.channels[0]?.length ?? 0) * ticksPerSample
  const bar = barTicks()
  const len = Math.max(bar, Math.round(totalTicks / bar) * bar)
  const notes: Record<string, Note> = {}
  slices.forEach((sl, i) => {
    const s = Math.round(sl.start * ticksPerSample)
    const next = i + 1 < slices.length ? Math.round(slices[i + 1].start * ticksPerSample) : len
    if (s < len) notes[`s${i}`] = { p: i, s, d: Math.max(6, Math.min(next, len) - s), v: 1, pr: 1 }
  })
  let sceneId = scenes.toArray().map(sc => sc.get('id') as string).find(sid => !clips.get(clipKey(trackId, sid)))
  if (!sceneId) sceneId = addScene()
  const t = trackById(trackId)
  const ref = createClip(trackId, sceneId, { name: `${name} sliced`, color: t?.get('color') ?? 0, len, notes })
  setCurrentBank(bank.id)
  setUI({ selClip: ref })
  toast(`Sliced “${name}” into ${slices.length} pads + a clip that replays it (bank “${bank.name}”)`)
  return true
}

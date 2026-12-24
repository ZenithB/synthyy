// Play-in automation: hold Ctrl+Alt+Shift while the song plays and move any
// control (mouse or mapped MIDI knob); the movement is written as automation.
// Session playback writes into the playing clip, so it repeats every loop;
// arrangement playback writes into the track's automation lane.
//
// While a control is held, its old automation is lifted out and the plain
// parameter follows the hand, so both engines sound the move through their
// normal live path. Letting go puts everything back and writes the result as a
// single undo step. The in-between edits use an origin undo ignores.

import * as Y from 'yjs'
import {
  doc, meta, clips, clipKey, scenes, arr, mutate, setPlayInHook, envPoints, setEnvPoints,
  trackAutoPoints, setTrackAutoPoints, setAutoOpen, setAutoParam,
} from './doc'
import { undoMgr } from './undo'
import { setUI, toast, ui } from './store'
import { engine } from '../audio/engine'
import { autoLabel, paramSpecAndValue } from '../audio/params'
import { normFromSpec } from '../audio/schema'
import { Pt, punchIn } from '../audio/autorec'

type Take = {
  tid: string; key: string
  write: (v: number) => void
  base: number                 // the plain value to put back
  norm: number                 // where the hand is now, 0..1
  clip: Y.Map<any> | null      // null = the track's timeline lane
  clipKey: string
  len: number                  // loop length (clips)
  old: Pt[]
  passes: Pt[][]               // left-to-right runs; a new one starts at each wrap
}

const HAND = 'play-in'
const takes = new Map<string, Take>()
const told = new Set<string>()   // one message per hold, not one per mouse move
let held = false
let own = false                  // our own writes pass straight through the hook
let timer: ReturnType<typeof setInterval> | null = null

const quietly = (fn: () => void) => { own = true; try { doc.transact(fn, HAND) } finally { own = false } }
const tell = (msg: string) => { if (!told.has(msg)) { told.add(msg); toast(msg) } }

function playingClip(tid: string): { key: string; map: Y.Map<any> } | null {
  for (let i = 0; i < scenes.length; i++) {
    const sid = scenes.get(i).get('id') as string
    if (!engine.clipState(tid, sid).playing) continue
    const key = clipKey(tid, sid), map = clips.get(key) as Y.Map<any> | undefined
    return map ? { key, map } : null
  }
  return null
}
const points = (k: Take) => k.clip ? envPoints(k.clip, k.key) : trackAutoPoints(k.tid, k.key)
const store = (k: Take, pts: Pt[]) => k.clip ? setEnvPoints(k.clip, k.key, pts) : setTrackAutoPoints(k.tid, k.key, pts)

/** Where this take is being written right now; null = its clip/song stopped. */
function position(k: Take): number | null {
  if (!engine.playing) return null
  if (!k.clip) return engine.mode === 'arr' ? Math.max(0, Math.round(engine.positionTicks())) : null
  if (engine.mode !== 'session' || clips.get(k.clipKey) !== k.clip) return null
  if (!engine.clipState(k.tid, k.clipKey.split('|')[1]).playing) return null
  const p = engine.clipProgress(k.tid)
  return p === null ? null : Math.min(k.len - 1, Math.round(p * k.len))
}

function sample(k: Take): boolean {
  const pos = position(k)
  if (pos === null) return false
  let pass = k.passes[k.passes.length - 1]
  const last = pass?.[pass.length - 1]
  if (last && pos < last.t) {
    if (last.t - pos < Math.min(24, k.clip ? k.len / 4 : 24)) { last.v = k.norm; return true }   // clock jitter
    // wrapped: finish the lap at the loop's end and go on from its start
    const loop = !k.clip && !!meta.get('loopOn')
    const from = k.clip ? 0 : loop ? (meta.get('loopStart') as number) ?? 0 : pos
    const to = k.clip ? k.len - 1 : loop ? ((meta.get('loopEnd') as number) ?? 0) - 1 : last.t
    if (to > last.t && to - last.t < 192) pass.push({ t: to, v: last.v })
    pass = from < pos && pos - from < 192 ? [{ t: from, v: last.v }] : []
    k.passes.push(pass)
  }
  if (!pass) k.passes.push(pass = [])
  const end = pass[pass.length - 1]
  if (end?.t === pos) end.v = k.norm
  else pass.push({ t: pos, v: k.norm })
  return true
}

function finish(list: Take[]) {
  if (!list.length) return
  for (const k of list) takes.delete(`${k.tid}|${k.key}`)
  // back to how it was, unseen by undo…
  quietly(() => { for (const k of list) { k.write(k.base); if (k.old.length) store(k, k.old) } })
  // …then the result, as one step
  undoMgr.stopCapturing()
  const lanes = list.filter(k => !k.clip)
  mutate('Record automation', () => {
    for (const k of list) {
      if (k.clip && clips.get(k.clipKey) !== k.clip) continue   // deleted meanwhile
      const pts = k.passes.reduce((old, p) => punchIn(old, p, k.clip ? k.len : Infinity), k.old)
      if (pts.length) store(k, pts)
    }
  })
  undoMgr.stopCapturing()
  // show where it went
  if (lanes.length) quietly(() => { for (const k of lanes) { setAutoParam(k.tid, k.key); setAutoOpen(k.tid, true) } })
  if (!takes.size && timer) { clearInterval(timer); timer = null }
  show()
}
const show = () => { const s = takes.size ? 'rec' : held ? 'armed' : ''; if (ui.playIn !== s) setUI({ playIn: s }) }

setPlayInHook((tid, key, value, write) => {
  if (own || !held) return false
  if (!engine.playing) { tell('Start playback first, then hold Ctrl+Alt+Shift and move a control'); return false }
  const id = `${tid}|${key}`
  let k = takes.get(id)
  if (k && position(k) === null) { finish([k]); k = undefined }   // another clip took over
  const sv = paramSpecAndValue(tid, key)
  if (!sv || sv.spec.fixed || (sv.spec.steps && !key.startsWith('midi|'))) { tell(`${sv?.spec.label ?? 'This control'} can’t be automated`); return false }
  const norm = Math.min(1, Math.max(0, normFromSpec(sv.spec, value)))
  if (!k) {
    let clip: Y.Map<any> | null = null, ck = ''
    if (engine.mode === 'session') {
      const p = tid === 'master' ? null : playingClip(tid)
      if (!p) { tell(tid === 'master' ? 'The master has no clips: automate it from the arrangement' : 'No loop is playing on this track'); return false }
      clip = p.map; ck = p.key
    } else warnClipWins(tid, key)
    k = { tid, key, write, base: sv.value, norm, clip, clipKey: ck, len: (clip?.get('len') as number) ?? 384, old: [], passes: [] }
    k.old = points(k)
    if (!sample(k)) return false
    takes.set(id, k)
    if (k.old.length) { const lift = k; quietly(() => store(lift, [])) }
    timer ??= setInterval(() => finish([...takes.values()].filter(x => !sample(x))), 20)
    show()
  }
  k.norm = norm
  quietly(() => write(value))
  return true
})

/** A clip's own automation beats the lane while that clip plays: say so. */
function warnClipWins(tid: string, key: string) {
  const now = engine.positionTicks()
  arr.forEach(m => {
    const c = m as Y.Map<any>, s = c.get('start') as number
    if (c.get('trackId') === tid && now >= s && now < s + (c.get('len') as number) && (c.get('env') as Y.Map<any> | undefined)?.has(key))
      tell(`This clip has its own ${autoLabel(tid, key)} automation, which plays instead of the lane. Clear it in the clip’s Automation tab`)
  })
}

const release = () => finish([...takes.values()])
function setHeld(on: boolean) {
  if (on === held) return
  held = on
  if (on) told.clear(); else release()
  show()
}
if (typeof window !== 'undefined') {
  const keys = (e: KeyboardEvent | PointerEvent) => setHeld(e.ctrlKey && e.altKey && e.shiftKey)
  window.addEventListener('keydown', keys, true)
  window.addEventListener('keyup', keys, true)
  window.addEventListener('pointerdown', keys, true)
  // letting go of the control ends the take; after the drag's own final move
  window.addEventListener('pointerup', () => setTimeout(release, 0))
  window.addEventListener('blur', () => setHeld(false))
  // Ctrl+click is a right-click on a Mac: keep menus away while the keys are held
  window.addEventListener('contextmenu', e => { if (held) { e.preventDefault(); e.stopImmediatePropagation() } }, true)
}

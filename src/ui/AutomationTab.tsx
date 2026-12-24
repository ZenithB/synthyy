// Detail-panel "Automation" tab: every parameter the shown clip automates, one
// lane each, drawn over the clip's loop. Moves recorded with Ctrl+Alt+Shift
// (state/playin.ts) land here.

import React, { useLayoutEffect, useRef, useState } from 'react'
import { trackById, clips, clipKey, scenes, getClipMap, envKeys, setEnvPoints, clearClipAutomation } from '../state/doc'
import { useUI, setUI } from '../state/store'
import { autoLabel, autoTargets, paramSpecAndValue } from '../audio/params'
import { engine } from '../audio/engine'
import { ClipRef, BAR } from '../types'
import { AutomationLane } from './AutomationLane'
import { useY, useRaf } from './hooks'
import { openMenu } from './widgets'
import { Icon } from './icons'

const LANE = 64
const HOW = 'Play the loop, hold Ctrl+Alt+Shift and move any control: the movement is recorded here and repeats with the loop.'

function playingRef(tid: string | null): ClipRef | null {
  if (!tid || engine.mode !== 'session') return null
  for (let i = 0; i < scenes.length; i++) {
    const sceneId = scenes.get(i).get('id') as string
    if (engine.clipState(tid, sceneId).playing && clips.has(clipKey(tid, sceneId))) return { kind: 'session', trackId: tid, sceneId }
  }
  return null
}
const trackOf = (r: ClipRef | null) => !r ? null : r.kind === 'session' ? r.trackId : (getClipMap(r)?.get('trackId') as string) ?? null
const same = (a: ClipRef | null, b: ClipRef | null) => JSON.stringify(a) === JSON.stringify(b)

export function AutomationTab() {
  const selClip = useUI(s => s.selClip), selTrack = useUI(s => s.selTrackId)
  React.useSyncExternalStore(engine.subscribe, () => engine.version)
  const selOk = !!getClipMap(selClip) && (!selTrack || trackOf(selClip) === selTrack)
  const playing = playingRef(selTrack ?? trackOf(selClip))
  const ref = selOk ? selClip : playing
  const clip = getClipMap(ref), tid = trackOf(ref)
  useY(clip); useY(tid ? trackById(tid) : undefined)
  const [extra, setExtra] = useState<string[]>([])          // lanes added but still empty
  const box = useRef<HTMLDivElement>(null), head = useRef<HTMLDivElement>(null)
  const [w, setW] = useState(600)
  useLayoutEffect(() => {
    if (!box.current) return
    const ro = new ResizeObserver(([e]) => setW(Math.max(120, Math.floor(e.contentRect.width))))
    ro.observe(box.current)
    return () => ro.disconnect()
  }, [!!clip])
  useRaf(() => {
    if (!head.current) return
    const on = !!ref && ref.kind === 'session' && engine.clipState(ref.trackId, ref.sceneId).playing
    const p = on ? engine.clipProgress(ref.trackId) : null
    head.current.style.display = p === null ? 'none' : ''
    if (p !== null) head.current.style.transform = `translateX(${p * w}px)`
  })
  if (selTrack === 'master') return <div className="at-empty">The master has no clips. Its automation lives in the arrangement, in the lane under the master row.</div>
  if (!clip || !tid) return <div className="at-empty">No clip selected on this track. {HOW}</div>

  const len = (clip.get('len') as number) || BAR
  const has = envKeys(clip), keys = [...has, ...extra.filter(k => !has.includes(k))]
  const add = (e: React.MouseEvent) => openMenu(e, autoTargets(tid).filter(o => !keys.includes(o.key)).map(o => ({
    label: o.label, fn: () => setExtra(x => [...x, o.key]),
  })))
  return (
    <div className="at">
      <div className="roll-toolbar">
        <span className="device-title">{trackById(tid)?.get('name')} · {clip.get('name') || 'Clip'}</span>
        {playing && !same(playing, ref) && <button className="tbtn" onClick={() => setUI({ selClip: playing })} data-info="Show the clip that is playing on this track">Show playing clip</button>}
        <button className="tbtn" onClick={add} data-info="Add a parameter and draw its automation by hand"><Icon name="plus" size={11} /> Add parameter</button>
        {has.length > 0 && <button className="tbtn" onClick={() => clearClipAutomation(clip)} data-info="Remove all automation from this clip (undo brings it back)"><Icon name="close" size={11} /> Clear all</button>}
        <button className="icon-btn roll-close" onClick={() => setUI({ detailOpen: false })} data-info="Close editor (Esc)"><Icon name="close" size={12} /></button>
      </div>
      {!keys.length && <div className="at-empty">Nothing is automated in this clip. {HOW}</div>}
      <div className="at-rows">
        <div className="at-heads">
          {keys.map(k => {
            const sv = paramSpecAndValue(tid, k)
            return (
              <div key={k} className="at-head" style={{ height: LANE }}>
                <span className="at-name">{autoLabel(tid, k)}</span>
                <button className="tbtn" onClick={() => { setEnvPoints(clip, k, []); setExtra(x => x.filter(y => y !== k)) }}
                  data-info="Remove all of this parameter's automation from the clip">{sv && has.includes(k) ? 'Clear' : 'Remove'}</button>
              </div>
            )
          })}
        </div>
        <div className="at-lanes" ref={box}>
          {keys.map(k => <div key={k} className="at-lane" style={{ height: LANE }}>
            <AutomationLane trackId={tid} paramKey={k} clip={clip} width={w} pxPerTick={w / len} height={LANE} snapTicks={12} />
          </div>)}
          {keys.length > 0 && Array.from({ length: Math.ceil(len / BAR) - 1 }, (_, i) => <i key={i} className="at-bar" style={{ left: (i + 1) * BAR * w / len }} />)}
          {keys.length > 0 && <div ref={head} className="at-playhead" style={{ display: 'none' }} />}
        </div>
      </div>
    </div>
  )
}

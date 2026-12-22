// Per-pad output routing for Drum Kit and Kitbash: the right-click "Output"
// submenu shared by the device-panel pads and the clip editor's sound rows,
// plus a short label for badges. Engine side: engine-tone routePadsOf, the
// export's per-pad outputs (render.ts) and sf-engine PadDest.

import React from 'react'
import { trackById, busList, padOutOf, setPadOut } from '../state/doc'
import type { MenuItem } from './widgets'
import { Icon } from './icons'

/** Instruments whose pads can be routed. */
export const routableInst = (trackId: string | null | undefined) => {
  const type = trackId ? trackById(trackId)?.get('inst')?.get('type') : null
  return type === 'drum' || type === 'kitbash'
}

/** '' when the pad plays through its track, else a short target name. */
export function padRouteName(trackId: string, pad: number, short = false): string {
  const to = padOutOf(trackById(trackId), pad)
  if (!to) return ''
  if (to === 'master') return 'Master'
  if (to === 'post') return short ? 'Post' : 'Post-master'
  return trackById(to)?.get('name') ?? 'Track'   // a deleted bus falls back to the track
}

/** The "Output" submenu for one pad (empty for instruments without pads). */
export function padRouteItems(trackId: string, pad: number, padName: string): MenuItem[] {
  if (!routableInst(trackId)) return []
  const cur = padOutOf(trackById(trackId), pad)
  const mark = (v: string) => (cur === v || (!v && !cur) ? '✓ ' : '   ')
  const pick = (v: string) => () => setPadOut(trackId, pad, v)
  const trackName = trackById(trackId)?.get('name') ?? 'track'
  const buses = busList()
  const name = padRouteName(trackId, pad)
  return [{
    label: <><Icon name="send" size={11} /> Output: {name || 'Track'}</>,
    items: [
      { label: `${mark('')}Track (through ${trackName}: effects, volume, pan)`, fn: pick('') },
      'sep',
      { label: `${mark('master')}Master`, fn: pick('master') },
      { label: `${mark('post')}Post-master (skips master effects and volume)`, fn: pick('post') },
      ...(buses.length ? ['sep' as const] : []),
      ...buses.map(b => ({ label: `${mark(b.get('id'))}${b.get('name')}`, fn: pick(b.get('id')) })),
      'sep',
      { custom: <div className="ctx-note">{padName} leaves the track when routed: the track's effects, volume, pan, mute and solo no longer apply to it.</div> },
    ],
  }]
}

/** Small badge on a pad: where it's routed (nothing when on its track). */
export function PadRouteBadge({ trackId, pad }: { trackId: string; pad: number }) {
  const n = padRouteName(trackId, pad, true)
  return n ? <span className="pad-route-badge" title={`Output: ${padRouteName(trackId, pad)}`}>→ {n}</span> : null
}

// Pad layout of a drum track's instrument: the 8-pad Drum Kit or the 16-pad
// Kitbash. Everything that maps notes ↔ pads (piano roll lanes, the computer
// keyboard, MIDI input, sidechain pad triggers) asks here instead of assuming
// eight pads.

import type * as Y from 'yjs'
import { DRUM_PADS } from '../types'

export const KITBASH_PADS = 16

export function padCountOf(t: Y.Map<any> | undefined): number {
  return (t?.get('inst') as Y.Map<any> | undefined)?.get('type') === 'kitbash' ? KITBASH_PADS : DRUM_PADS.length
}

/** Lane names: the Drum Kit's fixed names, or for Kitbash the first layer's
 *  sample name (falling back to "Pad n"). */
export function padNamesOf(t: Y.Map<any> | undefined): string[] {
  const inst = t?.get('inst') as Y.Map<any> | undefined
  if (inst?.get('type') !== 'kitbash') return DRUM_PADS
  const names = inst.get('layerNames') as Y.Map<string> | undefined
  return Array.from({ length: KITBASH_PADS }, (_, i) => {
    for (let j = 0; j < 4; j++) { const n = names?.get(`${i}.${j}`); if (n) return `${i + 1} ${n}` }
    return `Pad ${i + 1}`
  })
}

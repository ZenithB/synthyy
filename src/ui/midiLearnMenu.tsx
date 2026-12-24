// Context-menu entries + badge for MIDI learn (see audio/midilearn.ts),
// shared by Bank slots, Kitbash pads and Drum Kit pads.

import React, { useSyncExternalStore } from 'react'
import { startLearn, clearMapping, mappingOf, isLearning, subscribeLearn, learnVersion, LearnTarget } from '../audio/midilearn'
import { enableMidi } from '../audio/input'
import { paramAutomationCount, clearParamAutomation } from '../state/doc'
import { ui, setUI } from '../state/store'
import { Icon } from './icons'

export function useLearn() { useSyncExternalStore(subscribeLearn, learnVersion) }

/** The automation address of a control id (audio/controls.ts), if it has one. */
function autoAddress(id: string): [string, string] | null {
  const [d, t, a, b] = id.split('|')
  switch (d) {
    case 'inst': return [t, `inst||${a}`]
    case 'fx': return [t, `fx|${a}|${b}`]
    case 'mfx': return [t, `midi|${a}|${b}`]
    case 'lfo': return b === 'hz' ? [t, `lfo|${a}|hz`] : null
    case 'vol': return [t, 'mix||gain']
    case 'pan': return [t, 'mix||pan']
    case 'send': return [t, a === t ? 'send||F' : `send|${a}|lvl`]
    case 'macro': return [t, `macro||${a}`]
    case 'meta': return t === 'masterGain' ? ['master', 'mix||gain'] : null
  }
  return null
}

/** "MIDI learn" (+ "Clear MIDI" when mapped) for a right-click menu. */
export function learnMenuItems(t: LearnTarget, label: string) {
  const m = mappingOf(t)
  const auto = t.kind === 'ctl' ? autoAddress(t.id) : null
  const places = auto ? paramAutomationCount(auto[0], auto[1]) : 0
  return [
    ...(auto && places ? [{
      label: <><Icon name="close" size={11} /> Clear all automation ({places} {places === 1 ? 'place' : 'places'})</>,
      fn: () => clearParamAutomation(auto[0], auto[1]),
    }] : []),
    {
      label: <><Icon name="keys" size={11} /> MIDI learn{m ? ` (now ${m})` : ''}</>,
      fn: () => {
        if (ui.midi !== 'on') void enableMidi()
        startLearn(t, label)
      },
    },
    ...(m ? [{ label: <><Icon name="close" size={11} /> Clear MIDI ({m})</>, fn: () => clearMapping(t) }] : []),
    { label: <><Icon name="tools" size={11} /> MIDI settings…</>, fn: () => setUI({ midiSettingsOpen: true }) },
  ]
}

/** Small corner badge: the mapped note/CC, or "learn…" while waiting. */
export function LearnBadge({ t }: { t: LearnTarget }) {
  useLearn()
  if (isLearning(t)) return <span className="midi-badge learning">learn…</span>
  const m = mappingOf(t)
  return m ? <span className="midi-badge" title={`MIDI: ${m}`}>{m.replace(/ \(ch 1\)$/, '')}</span> : null
}

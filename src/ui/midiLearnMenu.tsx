// Context-menu entries + badge for MIDI learn (see audio/midilearn.ts),
// shared by Bank slots, Kitbash pads and Drum Kit pads.

import React, { useSyncExternalStore } from 'react'
import { startLearn, clearMapping, mappingOf, isLearning, subscribeLearn, learnVersion, LearnTarget } from '../audio/midilearn'
import { enableMidi } from '../audio/input'
import { ui, setUI } from '../state/store'
import { Icon } from './icons'

export function useLearn() { useSyncExternalStore(subscribeLearn, learnVersion) }

/** "MIDI learn" (+ "Clear MIDI" when mapped) for a right-click menu. */
export function learnMenuItems(t: LearnTarget, label: string) {
  const m = mappingOf(t)
  return [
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

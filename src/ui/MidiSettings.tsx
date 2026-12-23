// MIDI settings: how controller-triggered samples play, and the MIDI-learn
// mappings. Opened from the status bar's MIDI pill, the command palette, or
// any "MIDI learn" right-click menu.

import React from 'react'
import { Modal } from './widgets'
import { useUI, setUI, ui } from '../state/store'
import { enableMidi } from '../audio/input'
import { bankById } from '../audio/bank'
import { trackById } from '../state/doc'
import {
  midiSettings, setMidiSettings, listMappings, removeMappingKey, clearAllMappings, LearnTarget,
} from '../audio/midilearn'
import { useLearn } from './midiLearnMenu'
import { Icon } from './icons'

function targetLabel(t: LearnTarget) {
  if (t.kind === 'ctl') return t.label
  if (t.kind === 'bank') {
    const b = bankById(t.bankId)
    return b ? `${b.name} · slot ${t.slot + 1}` : `Bank slot ${t.slot + 1} (bank deleted)`
  }
  const tr = trackById(t.trackId)
  return tr ? `${tr.get('name')} · pad ${t.pad + 1}` : `Pad ${t.pad + 1} (track not in this project)`
}

function Seg<T extends string>({ value, options, onChange, disabled }: { value: T; options: [T, string][]; onChange: (v: T) => void; disabled?: boolean }) {
  return (
    <div className={`seg ${disabled ? 'disabled' : ''}`}>
      {options.map(([v, label]) => (
        <button key={v} className={value === v ? 'on' : ''} disabled={disabled} onClick={() => onChange(v)}>{label}</button>
      ))}
    </div>
  )
}

export function MidiSettings() {
  const open = useUI(s => s.midiSettingsOpen)
  const midi = useUI(s => s.midi)
  useLearn()
  if (!open) return null
  const s = midiSettings()
  const maps = listMappings()
  return (
    <Modal title="MIDI settings" onClose={() => setUI({ midiSettingsOpen: false })} width={480}>
      <div className="midi-settings">
        {midi !== 'on' && (
          <div className="midi-row">
            <span className="midi-row-label">Controller</span>
            {midi === 'unsupported'
              ? <span className="midi-note">MIDI isn't available here — use Chrome or Edge (or the Windows app).</span>
              : <button className="bbtn" onClick={() => void enableMidi()}>Enable MIDI</button>}
          </div>
        )}
        <div className="midi-row">
          <span className="midi-row-label">Bank slots from MIDI</span>
          <Seg value={s.poly ? 'poly' : 'mono'} options={[['poly', 'Polyphonic'], ['mono', 'One at a time']]}
            onChange={v => setMidiSettings({ poly: v === 'poly' })} />
        </div>
        <div className="midi-note">Polyphonic: every hit rings out over the others (up to 16 at once). One at a time: a new hit stops the last one.</div>
        <div className="midi-row">
          <span className="midi-row-label">Same slot hit again</span>
          <Seg value={s.retrigger} disabled={!s.poly} options={[['overlap', 'Overlap'], ['restart', 'Restart']]}
            onChange={v => setMidiSettings({ retrigger: v })} />
        </div>
        <div className="midi-note">Overlap lets the earlier hit ring on (cymbals, pads). Restart cuts it and starts again (rolls on a kick or snare stay tight).</div>
        <div className="midi-row">
          <span className="midi-row-label">Velocity</span>
          <Seg value={s.velocity ? 'on' : 'off'} options={[['on', 'Sets the level'], ['off', 'Always full']]}
            onChange={v => setMidiSettings({ velocity: v === 'on' })} />
        </div>
        <div className="midi-note">Kitbash and Drum Kit pads play through their own device (Kitbash is always polyphonic, 32 voices).</div>
        <div className="midi-row">
          <span className="midi-row-label">Buttons that send CC</span>
          <Seg value={s.ccButtons} options={[['momentary', 'Press flips'], ['latch', 'Button holds state']]}
            onChange={v => setMidiSettings({ ccButtons: v })} />
        </div>
        <div className="midi-note">For on/off controls mapped to a controller button. Press flips: each press turns the control on or off (most pads and buttons). Button holds state: for buttons that light up and send on (127) / off (0) themselves. Notes always flip.</div>

        <div className="midi-row">
          <span className="midi-row-label">MPE controller</span>
          <Seg value={s.mpe ? 'on' : 'off'} options={[['off', 'Off'], ['on', 'On']]}
            onChange={v => setMidiSettings({ mpe: v === 'on' })} />
        </div>
        <div className="midi-note">For controllers that send each note on its own channel: bend, slide and pressure then act per note in Velcro. Pitch bend, mod wheel, aftertouch, expression and the sustain pedal reach Velcro either way.</div>

        <div className="midi-maps-head">
          <span>Mappings ({maps.length})</span>
          {maps.length > 0 && <button className="bbtn" onClick={clearAllMappings}>Clear all</button>}
        </div>
        {maps.length === 0
          ? <div className="midi-note">None yet — right-click any knob, on/off button, clip or scene launch, Bank slot or pad and choose “MIDI learn”.</div>
          : (
            <div className="midi-maps">
              {maps.map(m => (
                <div key={m.key} className="midi-map">
                  <span className="midi-map-src">{m.label}</span>
                  <span className="midi-map-arrow">→</span>
                  <span className="midi-map-dst">{targetLabel(m.target)}</span>
                  <button className="icon-btn" onClick={() => removeMappingKey(m.key)} data-info="Remove this mapping"><Icon name="close" size={11} /></button>
                </div>
              ))}
            </div>
          )}
      </div>
    </Modal>
  )
}

export const openMidiSettings = () => setUI({ midiSettingsOpen: !ui.midiSettingsOpen })

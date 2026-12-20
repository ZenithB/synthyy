// Dropping a whole Bank onto a drum device: the bank's filled slots go onto
// the pads in slot order (slot 1 → pad 1 …), as one undoable step. Pads
// beyond the bank's filled slots keep what they had.

import { bankById, slotSample } from '../audio/bank'
import { assignDrumKit } from '../state/doc'
import { toast } from '../state/store'

export function loadBankOntoDrums(trackId: string, bankId: string, pads: number) {
  const b = bankById(bankId)
  if (!b) return
  const filled = b.slots.map((_, i) => slotSample(b, i)).filter((s): s is { id: string; name: string } => !!s)
  if (!filled.length) { toast(`“${b.name}” is empty — Grab something first`); return }
  const assigns = filled.slice(0, pads).map((s, pad) => ({ pad, sampleId: s.id, name: s.name }))
  assignDrumKit(trackId, assigns, `Load bank “${b.name}”`)
  toast(`Loaded ${assigns.length} sample${assigns.length === 1 ? '' : 's'} from “${b.name}”${filled.length > pads ? ` (first ${pads} — this kit has ${pads} pads)` : ''}`)
}

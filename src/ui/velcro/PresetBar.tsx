// Velcro's preset strip: current name, previous/next, the browser popover, and
// your own presets (kept in this browser's localStorage).

import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import * as Y from 'yjs'
import { openMenu } from '../widgets'
import { Icon } from '../icons'
import { confirmDialog, promptDialog } from '../dialogs'
import { useY } from '../hooks'
import { toast } from '../../state/store'
import { instData, loadVelcroPatch, setInstData, trackById } from '../../state/doc'
import { download } from '../../audio/encode'
import { PRESET_CATS, PresetCat, VPatch, VPreset, VELCRO_PRESETS, randomPreset, sanitizePatch } from '../../audio/velcro/presets'
import './wt.css'

const UKEY = 'sf-velcro-presets', FKEY = 'sf-velcro-favorites'
const read = <T,>(k: string): T[] => { try { const v = JSON.parse(localStorage.getItem(k) || '[]'); return Array.isArray(v) ? v : [] } catch { return [] } }
const write = (k: string, v: unknown): boolean => {
  try { localStorage.setItem(k, JSON.stringify(v)); return true } catch { toast('Couldn’t save: this browser’s storage is full or blocked'); return false }
}
const loadUser = (): VPreset[] => read<any>(UKEY).flatMap(p => { const q = toPreset(p); return q ? [q] : [] })

function toPreset(raw: any): VPreset | null {
  const p = sanitizePatch(raw)
  if (!p || typeof raw.name !== 'string' || !raw.name.trim()) return null
  return { ...p, name: raw.name.trim().slice(0, 48), cat: PRESET_CATS.includes(raw.cat) ? raw.cat : 'Lead' }
}
/** The track's sound as it is now. */
function currentPatch(trackId: string): VPatch {
  const inst = trackById(trackId)?.get('inst') as Y.Map<any> | undefined
  const map = (k: string) => (inst?.get(k) as Y.Map<any> | undefined)?.toJSON() ?? {}
  return { params: map('params'), data: map('data'), layers: map('layers'), layerNames: map('layerNames') }
}

type Row = { p: VPreset; user: boolean; id: string }

export function PresetBar({ trackId }: { trackId: string }) {
  useY(trackById(trackId))
  const [user, setUser] = useState(loadUser)
  const [favs, setFavs] = useState(() => read<string>(FKEY))
  const [open, setOpen] = useState<DOMRect | null>(null)
  const nameRef = useRef<HTMLButtonElement>(null), fileRef = useRef<HTMLInputElement>(null)
  const name = instData(trackId, 'name') || 'Init'
  const rows = useMemo<Row[]>(() => [
    ...PRESET_CATS.flatMap(c => VELCRO_PRESETS.filter(p => p.cat === c)).map(p => ({ p, user: false, id: `f:${p.name}` })),
    ...user.map(p => ({ p, user: true, id: `u:${p.name}` })),
  ], [user])
  const [curId, setCurId] = useState('')   // tells apart a factory and a user preset sharing a name
  const at = Math.max(rows.findIndex(r => r.id === curId && r.p.name === name), rows.findIndex(r => r.p.name === name && !(rows.some(q => q.id === curId && q.p.name === name))))
  const cur = rows[at] as Row | undefined

  const load = (p: VPreset, id = '') => { loadVelcroPatch(trackId, { ...p, data: { ...p.data, name: p.name } }, `Load ${p.name}`); setCurId(id) }
  const go = (d: number) => { const r = rows[at < 0 ? (d > 0 ? 0 : rows.length - 1) : (at + d + rows.length) % rows.length]; load(r.p, r.id) }
  const store = (l: VPreset[]) => { if (!write(UKEY, l)) return false; setUser(l); return true }
  const fav = (id: string) => { const l = favs.includes(id) ? favs.filter(f => f !== id) : [...favs, id]; if (write(FKEY, l)) setFavs(l) }

  const save = async (cat: PresetCat) => {
    const v = (await promptDialog('Preset name', name))?.trim().slice(0, 48)
    if (!v) return
    const list = loadUser()   // another synth window may have saved since
    if (list.some(p => p.name === v) && !(await confirmDialog(`Replace your preset “${v}”?`))) return
    const patch = currentPatch(trackId)
    if (store([...list.filter(p => p.name !== v), { ...patch, data: { ...patch.data, name: v }, name: v, cat }].sort((a, b) => a.name.localeCompare(b.name)))) {
      setInstData(trackId, 'name', v, 'Name preset'); setCurId(`u:${v}`); toast(`Saved “${v}”`)
    }
  }
  const rename = async (r: Row) => {
    const v = (await promptDialog('Preset name', r.p.name))?.trim().slice(0, 48)
    if (!v || v === r.p.name) return
    const list = loadUser()
    if (list.some(p => p.name === v)) { toast(`You already have a preset called “${v}”`); return }
    if (!store(list.map(p => (p.name === r.p.name ? { ...p, name: v, data: { ...p.data, name: v } } : p)))) return
    if (favs.includes(r.id)) { const l = favs.map(f => (f === r.id ? `u:${v}` : f)); if (write(FKEY, l)) setFavs(l) }
    if (cur?.id === r.id) { setInstData(trackId, 'name', v, 'Name preset'); setCurId(`u:${v}`) }
  }
  const remove = async (r: Row) => {
    if (!(await confirmDialog(`Delete your preset “${r.p.name}”?`, { danger: true }))) return
    if (store(loadUser().filter(p => p.name !== r.p.name)) && favs.includes(r.id)) fav(r.id)
  }
  const exportFile = () => download(new Blob([JSON.stringify({ format: 'velcro-preset', version: 1, name, cat: cur?.p.cat ?? 'Lead', ...currentPatch(trackId) }, null, 1)], { type: 'application/json' }), `${name.replace(/[\\/:*?"<>|]/g, '_')}.velcro.json`)
  const importFile = async (f: File) => {
    let p: VPreset | null = null
    try { p = toPreset(JSON.parse(await f.text())) } catch { /* not JSON */ }
    if (!p) { toast(`“${f.name}” isn’t a Velcro preset`); return }
    load(p)
    toast(`Loaded “${p.name}”. Save it to keep it in your presets`)
  }
  const more = (e: React.MouseEvent<HTMLElement>) => {
    const r = e.currentTarget.getBoundingClientRect()
    openMenu({ clientX: r.left, clientY: r.bottom + 4 }, [
      { label: 'Save as', items: PRESET_CATS.filter(c => c !== 'Init').map(c => ({ label: c, fn: () => void save(c) })) },
      ...(cur?.user ? [{ label: 'Rename…', fn: () => void rename(cur) }, { label: 'Delete preset', danger: true, fn: () => void remove(cur) }] : []),
      'sep',
      { label: 'Import preset file…', fn: () => fileRef.current?.click() },
      { label: 'Export preset file', fn: exportFile },
      'sep',
      { label: 'Init', fn: () => { const r = rows.find(q => q.id === 'f:Init')!; load(r.p, r.id) } },
    ])
  }

  return (
    <div className="vpb">
      <button className="icon-btn" onClick={() => go(-1)} title="Previous preset" data-info="Previous preset"><Icon name="chevL" /></button>
      <button ref={nameRef} className="vpb-name" onClick={() => setOpen(o => (o ? null : nameRef.current!.getBoundingClientRect()))} data-info="Browse presets"><span>{name}</span><Icon name="chevDown" /></button>
      <button className="icon-btn" onClick={() => go(1)} title="Next preset" data-info="Next preset"><Icon name="chevR" /></button>
      <button className="icon-btn" onClick={() => void save(cur?.p.cat && cur.p.cat !== 'Init' ? cur.p.cat : 'Lead')} title="Save preset" data-info="Save as one of your presets"><Icon name="save" /></button>
      <button className="icon-btn" onClick={() => load(randomPreset(1 + Math.floor(Math.random() * 999999)))} title="Randomize" data-info="Make a random sound. The number in its name is its seed"><Icon name="dice" /></button>
      <button className="icon-btn" onClick={more} title="More" data-info="Save as, import, export, init"><Icon name="more" /></button>
      <input ref={fileRef} type="file" accept=".json,application/json" hidden onChange={e => { const f = e.target.files?.[0]; e.target.value = ''; if (f) void importFile(f) }} />
      {open && <Browser anchor={open} anchorEl={nameRef.current} rows={rows} cur={cur?.id} favs={favs} onFav={fav} onLoad={r => load(r.p, r.id)} onRename={rename} onDelete={remove} onClose={() => setOpen(null)} />}
    </div>
  )
}

function Browser({ anchor, anchorEl, rows, cur, favs, onFav, onLoad, onRename, onDelete, onClose }: {
  anchor: DOMRect; anchorEl: HTMLElement | null; rows: Row[]; cur?: string; favs: string[]
  onFav: (id: string) => void; onLoad: (r: Row) => void; onRename: (r: Row) => void; onDelete: (r: Row) => void; onClose: () => void
}) {
  const [cat, setCat] = useState<string>('All')
  const [q, setQ] = useState('')
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    // a dialog or menu opened from here counts as inside
    const down = (e: PointerEvent) => { const el = e.target as HTMLElement; if (!ref.current?.contains(el) && !anchorEl?.contains(el) && !el.closest('.modal-backdrop:not(:has(.vpb)), .ctx-menu')) onClose() }
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape' && !document.querySelector('.dialog-body')) { e.stopImmediatePropagation(); onClose() } }
    window.addEventListener('pointerdown', down, true); window.addEventListener('keydown', key, true)
    return () => { window.removeEventListener('pointerdown', down, true); window.removeEventListener('keydown', key, true) }
  }, [onClose, anchorEl])
  useLayoutEffect(() => {
    // rects are visual px, style is layout px: divide by the UI zoom
    const z = Number((document.documentElement.style as any).zoom) || 1, el = ref.current!, r = el.getBoundingClientRect()
    el.style.left = `${Math.max(8, Math.min(anchor.left, window.innerWidth - r.width - 8)) / z}px`
    el.style.top = `${Math.max(8, Math.min(anchor.bottom + 4, window.innerHeight - r.height - 8)) / z}px`
    el.querySelector('.vpb-row.on')?.scrollIntoView({ block: 'nearest' })
  }, [anchor])
  const s = q.trim().toLowerCase()
  const inCat = (r: Row, c: string) => c === 'All' || (c === 'Favourites' ? favs.includes(r.id) : c === 'Yours' ? r.user : r.p.cat === c)
  const list = rows.filter(r => inCat(r, cat) && (!s || r.p.name.toLowerCase().includes(s) || r.p.cat.toLowerCase().includes(s)))
  return createPortal(
    <div className="vpb-pop" ref={ref}>
      <div className="vpb-cats">
        {['All', 'Favourites', 'Yours', ...PRESET_CATS].map(c => <button key={c} className={cat === c ? 'on' : ''} onClick={() => setCat(c)}>{c}<i>{rows.filter(r => inCat(r, c)).length}</i></button>)}
      </div>
      <div className="vpb-list">
        <input className="dialog-input" autoFocus placeholder="Search presets" value={q} onChange={e => setQ(e.target.value)} />
        <div className="vpb-rows">
          {list.map(r => (
            <div key={r.id} className={`vpb-row ${r.id === cur ? 'on' : ''}`}>
              <button className={`icon-btn ${favs.includes(r.id) ? 'lit' : ''}`} onClick={() => onFav(r.id)} title="Favourite"><Icon name={favs.includes(r.id) ? 'starFill' : 'star'} size={13} /></button>
              <button className="vpb-pick" onClick={() => onLoad(r)} onDoubleClick={onClose}><span>{r.p.name}</span><small>{r.p.cat}</small></button>
              {r.user && <><button className="icon-btn" onClick={() => onRename(r)} title="Rename"><Icon name="pencil" size={13} /></button>
                <button className="icon-btn" onClick={() => onDelete(r)} title="Delete"><Icon name="close" size={13} /></button></>}
            </div>
          ))}
          {!list.length && <div className="midi-note">{cat === 'Yours' && !s ? 'Nothing saved yet. Use the save button to keep a sound here.' : cat === 'Favourites' && !s ? 'Star a preset to find it here.' : 'No presets match.'}</div>}
        </div>
      </div>
    </div>,
    document.body,
  )
}

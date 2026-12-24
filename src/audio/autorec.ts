// Pure helpers for play-in automation: turning a hand movement into breakpoints.

export type Pt = { t: number; v: number }

/** Envelope value at a position; mirrors the engines' envValueAt. */
export function valueAt(pts: Pt[], pos: number): number {
  if (pos <= pts[0].t) return pts[0].v
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i], b = pts[i + 1]
    if (pos >= a.t && pos <= b.t) return a.v + (b.v - a.v) * ((pos - a.t) / Math.max(1, b.t - a.t))
  }
  return pts[pts.length - 1].v
}

/** Drop points a straight line already covers to within `eps` (Douglas-Peucker). */
export function simplify(pts: Pt[], eps = 0.004): Pt[] {
  if (pts.length < 3) return pts
  const keep = new Uint8Array(pts.length)
  keep[0] = keep[pts.length - 1] = 1
  const todo: [number, number][] = [[0, pts.length - 1]]
  while (todo.length) {
    const [a, b] = todo.pop()!
    let worst = eps, at = -1
    for (let i = a + 1; i < b; i++) {
      const line = pts[a].v + (pts[b].v - pts[a].v) * ((pts[i].t - pts[a].t) / Math.max(1, pts[b].t - pts[a].t))
      const d = Math.abs(pts[i].v - line)
      if (d > worst) { worst = d; at = i }
    }
    if (at > 0) { keep[at] = 1; todo.push([a, at], [at, b]) }
  }
  return pts.filter((_, i) => keep[i])
}

/** Write one left-to-right pass over an envelope. Only the stretch the hand
 *  covered changes: the old curve is pinned one tick either side of it. With no
 *  old curve the first and last positions simply hold. */
export function punchIn(old: Pt[], pass: Pt[], end = Infinity): Pt[] {
  if (!pass.length) return old
  const mid = simplify(pass)
  if (!old.length) return mid
  const a = pass[0].t, b = pass[pass.length - 1].t
  const out = old.filter(p => p.t < a - 1)
  if (a > 0) out.push({ t: a - 1, v: valueAt(old, a - 1) })
  out.push(...mid)
  if (b + 1 < end) out.push({ t: b + 1, v: valueAt(old, b + 1) })
  out.push(...old.filter(p => p.t > b + 1))
  return out
}

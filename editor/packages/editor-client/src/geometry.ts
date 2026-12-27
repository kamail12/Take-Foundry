// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { clipEnd } from './model.ts'
import { STILL, WHOLE, cropAt, transformAt } from './motion.ts'
import type { Asset, Clip, Crop, Sequence, Transform } from './schema.ts'

/** Where a picture lands, in canvas pixels: a flat card in space, seen by a camera straight in front.
 *  The compositor uses the same formula. */
export type Placed = {
  cx: number
  cy: number
  w: number
  h: number
  sin: number
  cos: number
  /** Degrees the top and the right side lean away. */
  tilt: [number, number]
  /** Distance of the camera. */
  depth: number
}

const RAD = Math.PI / 180
const turn = (t: Transform) => ({ sin: Math.sin(t.rotation * RAD), cos: Math.cos(t.rotation * RAD), tilt: [t.tiltX ?? 0, t.tiltY ?? 0] as [number, number] })
const far = (cw: number, ch: number) => 1.6 * Math.max(cw, ch)

export function place(cw: number, ch: number, sw: number, sh: number, crop: Crop = WHOLE, t: Transform = STILL): Placed {
  const vw = sw * (1 - crop.left - crop.right)
  const vh = sh * (1 - crop.top - crop.bottom)
  const [kx, ky] = [cw / vw, ch / vh]
  const k = t.scale * (t.fit === 'cover' ? Math.max(kx, ky) : Math.min(kx, ky))
  return { cx: cw * (0.5 + t.x), cy: ch * (0.5 + t.y), w: vw * k, h: vh * k, ...turn(t), depth: far(cw, ch) }
}

/** Canvas pixels of a corner given from the centre of the card, one unit per side. */
export function corner(p: Placed, u: number, v: number): [number, number] {
  const [a, b] = [u * p.w, v * p.h]
  const [sx, cx, sy, cy] = [Math.sin(p.tilt[0] * RAD), Math.cos(p.tilt[0] * RAD), Math.sin(p.tilt[1] * RAD), Math.cos(p.tilt[1] * RAD)]
  const [x, y, z] = [a * cy + b * sx * sy, b * cx, a * sy - b * sx * cy]
  const k = 1 / Math.max(1e-6, 1 + z / p.depth)
  return [p.cx + (x * p.cos - y * p.sin) * k, p.cy + (x * p.sin + y * p.cos) * k]
}

export function covers(p: Placed, x: number, y: number): boolean {
  if (p.tilt[0] || p.tilt[1]) {
    // Inside means on the same side of all four edges.
    const c = [corner(p, -0.5, -0.5), corner(p, 0.5, -0.5), corner(p, 0.5, 0.5), corner(p, -0.5, 0.5)]
    const sides = c.map(([ax, ay], i) => {
      const [bx, by] = c[(i + 1) % 4]!
      return (bx - ax) * (y - ay) - (by - ay) * (x - ax)
    })
    return sides.every((s) => s >= 0) || sides.every((s) => s <= 0)
  }
  const [dx, dy] = [x - p.cx, y - p.cy]
  return Math.abs(dx * p.cos + dy * p.sin) <= p.w / 2 && Math.abs(dy * p.cos - dx * p.sin) <= p.h / 2
}

/** Box of a clip on the canvas at a moment. Titles are estimated, their exact size is known to the renderer.
 *  `moved` stands in for a transform that is being dragged. */
export function boxOf(seq: Sequence, clip: Clip, at: number, asset?: Asset, moved?: Partial<Transform> | null): Placed | null {
  const t = { ...transformAt(clip, at), ...moved }
  const c = clip.content
  if (c.type === 'text') {
    const { style, text } = c
    const lines = text.split('\n')
    const size = style.size * seq.height * t.scale
    const longest = Math.max(...lines.map((l) => l.length)) * size * 0.56
    const max = style.maxWidth * seq.width
    const rows = lines.length + Math.floor(longest / max)
    return { cx: (style.x + t.x) * seq.width, cy: (style.y + t.y) * seq.height, w: Math.min(longest, max) + size * 0.4, h: rows * size * 1.3, ...turn(t), depth: far(seq.width, seq.height) }
  }
  const [w, h] = c.type === 'solid' ? [c.aspect ? seq.height * c.aspect : seq.width, seq.height] : [asset?.video?.width, asset?.video?.height]
  return w && h ? place(seq.width, seq.height, w, h, cropAt(clip, at), t) : null
}

/** Topmost picture under a point given as fractions of the canvas. */
export function pick(p: { assets: Asset[] }, seq: Sequence, t: number, x: number, y: number): Clip | null {
  for (const track of seq.tracks.filter((k) => k.kind === 'video' && !k.hidden).reverse()) {
    const clip = track.clips.find((c) => c.start <= t && t < clipEnd(c))
    if (!clip) continue
    const id = clip.content.type === 'media' ? clip.content.assetId : ''
    const box = boxOf(seq, clip, t, p.assets.find((a) => a.id === id))
    if (box && covers(box, x * seq.width, y * seq.height)) return clip
  }
  return null
}

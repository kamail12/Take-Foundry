// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { clipEnd } from './model.ts'
import type { Clip, Crop, Ease, Key, Look, Mask, Op, Property, Transform } from './schema.ts'

/** The engine's movement in TypeScript, for the values and handles shown while editing.
 *  `crates/tf-core/src/motion.rs` renders the picture, the tests of both compare the same numbers. */

export const STILL: Transform = { fit: 'contain', x: 0, y: 0, scale: 1, rotation: 0 }
export const WHOLE: Crop = { left: 0, top: 0, right: 0, bottom: 0 }
export const NO_MASK: Mask = { shape: 'none', x: 0.5, y: 0.5, w: 0.5, h: 0.5, feather: 0, invert: false }

function bezier([x1, y1, x2, y2]: [number, number, number, number], p: number) {
  const at = (a: number, b: number, t: number) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3
  let [lo, hi] = [0, 1]
  for (let i = 0; i < 40; i++) {
    const t = (lo + hi) / 2
    if (at(x1, x2, t) < p) lo = t
    else hi = t
  }
  return at(y1, y2, (lo + hi) / 2)
}

/** Progress of the value for progress of time, both from 0 to 1. */
export function eased(e: Ease = 'inOut', at: number): number {
  const p = Math.min(1, Math.max(0, at))
  const q = 1 - p
  if (typeof e !== 'string') return bezier(e, p)
  switch (e) {
    case 'linear':
      return p
    case 'hold':
      return p >= 1 ? 1 : 0
    case 'in':
      return p ** 3
    case 'out':
      return 1 - q ** 3
    case 'inOut':
      return p < 0.5 ? 4 * p ** 3 : 1 - 4 * q ** 3
    case 'back':
      return 1 - q * q * (2.70158 * q - 1.70158)
    case 'elastic':
      return p === 0 || p === 1 ? p : 1 + 2 ** (-9 * p) * Math.sin(((p * 9 - 0.75) * 2 * Math.PI) / 3)
    case 'bounce': {
      const [n, d] = [7.5625, 2.75]
      if (p < 1 / d) return n * p * p
      if (p < 2 / d) return n * (p - 1.5 / d) ** 2 + 0.75
      if (p < 2.5 / d) return n * (p - 2.25 / d) ** 2 + 0.9375
      return n * (p - 2.625 / d) ** 2 + 0.984375
    }
  }
}

/** Value of a curve at a time counted from the start of the clip. */
export function valueOf(keys: Key[], at: number): number {
  const i = keys.findIndex((k) => k.at > at)
  if (i === 0) return keys[0]!.value
  if (i < 0) return keys.at(-1)!.value
  const [a, b] = [keys[i - 1]!, keys[i]!]
  return a.value + (b.value - a.value) * eased(a.ease, (at - a.at) / (b.at - a.at))
}

const RANGE: Partial<Record<Property, [number, number]>> = {
  x: [-10, 10], y: [-10, 10], scale: [0.01, 50], rotation: [-3600, 3600], tiltX: [-85, 85], tiltY: [-85, 85],
  cropLeft: [0, 0.98], cropTop: [0, 0.98], cropRight: [0, 0.98], cropBottom: [0, 0.98],
  maskX: [-1, 2], maskY: [-1, 2], maskW: [0, 4], maskH: [0, 4],
  exposure: [-5, 5], contrast: [-1, 1], highlights: [-1, 1], shadows: [-1, 1], temperature: [-1, 1], tint: [-1, 1], saturation: [-1, 1], pan: [-1, 1],
  hue: [-180, 180], gainDb: [-96, 24],
}
const PLACED = ['x', 'y', 'scale', 'rotation', 'tiltX', 'tiltY'] as const
const CROPS = { cropLeft: 'left', cropTop: 'top', cropRight: 'right', cropBottom: 'bottom' } as const
const MASKS = { maskX: 'x', maskY: 'y', maskW: 'w', maskH: 'h' } as const
const has = <K extends string>(o: Record<K, unknown>, k: string): k is K => k in o

export const motionOf = (c: Clip, p: Property) => c.motion?.find((m) => m.property === p && m.keys.length)

/** Value without keyframes. */
export function fixed(c: Clip, p: Property): number {
  if ((PLACED as readonly string[]).includes(p)) return { ...STILL, ...c.transform }[p as 'x'] ?? 0
  if (has(CROPS, p)) return c.crop?.[CROPS[p]] ?? 0
  if (has(MASKS, p)) return { ...NO_MASK, ...c.mask }[MASKS[p]]
  if (p === 'opacity') return c.opacity ?? 1
  if (p === 'gainDb') return c.gainDb ?? 0
  if (p === 'pan') return c.pan ?? 0
  if (p === 'reveal') return 1
  return c.look?.[p as keyof Look] ?? 0
}

/** Value at a moment of the timeline. */
export function valueAt(c: Clip, p: Property, t: number): number {
  const m = motionOf(c, p)
  if (!m) return fixed(c, p)
  const [lo, hi] = RANGE[p] ?? [0, 1]
  return Math.min(hi, Math.max(lo, valueOf(m.keys, t - c.start)))
}

export function transformAt(c: Clip, t: number): Transform {
  const v = (p: Property) => valueAt(c, p, t)
  return { fit: c.transform?.fit ?? 'contain', x: v('x'), y: v('y'), scale: v('scale'), rotation: v('rotation'), tiltX: v('tiltX'), tiltY: v('tiltY') }
}
export function cropAt(c: Clip, t: number): Crop {
  const v = (p: Property) => valueAt(c, p, t)
  return { left: v('cropLeft'), top: v('cropTop'), right: v('cropRight'), bottom: v('cropBottom') }
}

/** Every moment of a clip that has a key, from its start, once each. */
export const keyTimes = (c: Clip) => [...new Set((c.motion ?? []).flatMap((m) => m.keys.map((k) => k.at)))].filter((t) => t >= 0 && t <= c.duration).sort((a, b) => a - b)

/** Edits that give properties new values at a moment: a key where the property moves, its fixed value otherwise. */
export function setAt(c: Clip, values: Partial<Record<Property, number>>, t: number): Op[] {
  const at = Math.round(Math.min(clipEnd(c), Math.max(c.start, t)) - c.start)
  const ops: Op[] = []
  const set: Extract<Op, { type: 'clip.set' }> = { type: 'clip.set', clipIds: [c.id] }
  let plain = false
  for (const [p, value] of Object.entries(values) as [Property, number][]) {
    const m = motionOf(c, p)
    if (m) {
      const near = m.keys.findLast((k) => k.at <= at) ?? m.keys[0]!
      ops.push({ type: 'clip.keys', clipId: c.id, property: p, keys: [{ at, value, ...(near.ease && { ease: near.ease }) }] })
      continue
    }
    plain = true
    if ((PLACED as readonly string[]).includes(p)) set.transform = { ...set.transform, [p]: value }
    else if (has(CROPS, p)) set.crop = { ...WHOLE, ...c.crop, ...set.crop, [CROPS[p]]: value }
    else if (has(MASKS, p)) set.mask = { ...set.mask, [MASKS[p]]: value }
    else if (p === 'opacity' || p === 'gainDb' || p === 'pan') set[p] = value
    else if (p !== 'reveal') set.look = { ...set.look, [p]: value }
  }
  return plain ? [set, ...ops] : ops
}

/** Puts a key at a moment, or takes away the one that is there. The last one leaves its value behind. */
export function toggleKey(c: Clip, p: Property, t: number): Op[] {
  const at = Math.round(t - c.start)
  const keys = motionOf(c, p)?.keys ?? []
  if (!keys.some((k) => k.at === at)) return [{ type: 'clip.keys', clipId: c.id, property: p, keys: [{ at, value: valueAt(c, p, t) }] }]
  const rest = keys.filter((k) => k.at !== at)
  if (rest.length) return [{ type: 'clip.keys', clipId: c.id, property: p, keys: rest, replace: true }]
  const still = { ...c, motion: (c.motion ?? []).filter((m) => m.property !== p) }
  return [{ type: 'clip.keys', clipId: c.id, property: p }, ...setAt(still, { [p]: keys[0]!.value }, t)]
}

/** Moves the keys of one moment to another one. */
export function moveKeys(c: Clip, from: number, to: number): Op[] {
  return (c.motion ?? [])
    .filter((m) => m.keys.some((k) => k.at === from))
    .map((m) => ({ type: 'clip.keys', clipId: c.id, property: m.property, replace: true, keys: m.keys.filter((k) => k.at === from || k.at !== to).map((k) => (k.at === from ? { ...k, at: to } : k)) }))
}

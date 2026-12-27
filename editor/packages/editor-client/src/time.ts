// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Rate } from './schema.ts'

/** Integer time units per second. Whole for every common frame rate and for 48 kHz samples. */
export const TICKS = 705_600_000

export const frameTicks = (r: Rate) => (TICKS * r.den) / r.num
export const frameAt = (r: Rate, t: number) => Math.floor(t / frameTicks(r))
export const frameStart = (r: Rate, frame: number) => frame * frameTicks(r)
export const roundToFrame = (r: Rate, t: number) => Math.round(t / frameTicks(r)) * frameTicks(r)
export const floorToFrame = (r: Rate, t: number) => frameStart(r, frameAt(r, t))
export const seconds = (t: number) => t / TICKS
export const ticks = (s: number) => Math.round(s * TICKS)
export const fps = (r: Rate) => r.num / r.den

const two = (n: number) => String(n).padStart(2, '0')

/** hh:mm:ss:ff, without dropped frames. */
export function timecode(r: Rate, t: number): string {
  const per = Math.ceil(r.num / r.den)
  const frame = Math.max(0, frameAt(r, t))
  const s = Math.floor(frame / per)
  return `${two(Math.floor(s / 3600))}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}:${two(frame % per)}`
}

/** Short form for lists: 1:02.4 */
export function clock(t: number): string {
  const tenths = Math.round(seconds(t) * 10)
  const s = Math.floor(tenths / 10)
  const head = s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}` : `${Math.floor(s / 60)}`
  return `${head}:${two(s % 60)}.${tenths % 10}`
}

/** Reads "1:02.5", "62.5", "120f" or "00:01:02:12". */
export function parseTime(text: string, r: Rate): number | null {
  const raw = text.trim().replace(',', '.')
  if (/^\d+f$/.test(raw)) return frameStart(r, parseInt(raw))
  const parts = raw.split(':')
  if (parts.length > 4 || !parts.every((p, i) => (i === parts.length - 1 ? /^\d*\.?\d+$/ : /^\d+$/).test(p))) return null
  const n = parts.map(Number)
  if (n.length === 4) return frameStart(r, (n[0]! * 3600 + n[1]! * 60 + n[2]!) * Math.ceil(fps(r)) + n[3]!)
  return roundToFrame(r, ticks(n.reduce((a, b) => a * 60 + b, 0)))
}

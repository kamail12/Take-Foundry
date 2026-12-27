// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { expect, test, vi } from 'vitest'
import { Client, EngineError, TICKS, clock, corner, covers, eased, floorToFrame, frameAt, frameStart, parseTime, place, setAt, timecode, toggleKey, valueAt, valueOf, type Clip, type Curve, type Transport } from '../src/index.ts'

const film = { num: 24, den: 1 }
const ntsc = { num: 30000, den: 1001 }

test('frames and ticks agree for whole and fractional rates', () => {
  for (const r of [film, ntsc, { num: 60000, den: 1001 }, { num: 25, den: 1 }]) {
    for (const f of [0, 1, 1799, 107_892, 5_000_000]) {
      const t = frameStart(r, f)
      expect(Number.isInteger(t)).toBe(true)
      expect([frameAt(r, t), frameAt(r, t - 1), frameAt(r, t + 1)]).toEqual([f, f - 1, f])
      expect(floorToFrame(r, t + 5)).toBe(t)
    }
  }
})

test('timecode and typed times', () => {
  expect(timecode(film, 62.5 * TICKS)).toBe('00:01:02:12')
  expect(clock(62.45 * TICKS)).toBe('1:02.5')
  expect(clock(3599.96 * TICKS)).toBe('1:00:00.0')
  expect(parseTime('00:01:02:12', film)).toBe(62.5 * TICKS)
  expect(parseTime('1:02,5', film)).toBe(62.5 * TICKS)
  expect(parseTime('120f', film)).toBe(5 * TICKS)
  expect(parseTime('soon', film)).toBeNull()
  expect(parseTime('', film)).toBeNull()
})

test('placement matches the compositor', () => {
  // crates/tf-core/src/geometry.rs asserts the same numbers for the picture that is rendered.
  expect(place(1080, 1920, 1920, 1080)).toMatchObject({ cx: 540, cy: 960, w: 1080, h: 607.5 })
  const p = place(1080, 1920, 1920, 1080, { left: 0.25, top: 0, right: 0.25, bottom: 0 }, { fit: 'cover', x: 0.1, y: 0, scale: 0.5, rotation: 90 })
  expect([p.cx, p.cy, p.w, p.h].map((v) => Math.round(v * 100) / 100)).toEqual([648, 960, 853.33, 960])
  expect([covers(p, 648, 600), covers(p, 1100, 960), covers(p, 648, 500), covers(p, 100, 960)]).toEqual([true, true, false, false])
})

test('a leaning picture shrinks on the far side', () => {
  const p = place(1920, 1080, 1920, 1080, undefined, { fit: 'contain', x: 0, y: 0, scale: 1, rotation: 0, tiltY: 40 })
  const side = (u: number) => corner(p, u, 0.5)[1] - corner(p, u, -0.5)[1]
  expect(side(0.5)).toBeLessThan(side(0))
  expect(side(0)).toBeCloseTo(1080)
  // The same corner as `Placed::to_canvas(1.0, 1.0)` in geometry.rs.
  expect(corner(p, 0.5, 0.5).map((v) => Math.round(v * 100) / 100)).toEqual([1572.39, 989.67])
  expect([covers(p, 960, 540), covers(p, 1700, 540), covers(p, 1560, 20)]).toEqual([true, false, false])
})

const moving: Clip = { id: 'c1', content: { type: 'media', assetId: 'a1' }, start: 100, duration: 1000, sourceIn: 0, lineage: 'c1', opacity: 1, motion: [{ property: 'scale', keys: [{ at: 10, value: 1, ease: 'linear' }, { at: 20, value: 2, ease: 'linear' }, { at: 30, value: 5 }] }] }

test('keyframes give the values the renderer uses', () => {
  // crates/tf-core/src/motion.rs asserts the same numbers.
  const keys = moving.motion![0]!.keys
  expect([0, 10, 15, 20, 25, 30, 99].map((t) => valueOf(keys, t))).toEqual([1, 1, 1.5, 2, 3.5, 5, 5])
  for (const c of ['linear', 'hold', 'in', 'out', 'inOut', 'back', 'elastic', 'bounce'] as Curve[]) expect([eased(c, 0), eased(c, 1)].map((v) => Math.abs(Math.round(v * 1e6) / 1e6)), c).toEqual([0, 1])
  expect(eased([0, 0, 1, 1], 0.3)).toBeCloseTo(0.3)
  expect(eased('back', 0.6)).toBeGreaterThan(1)
  expect([valueAt(moving, 'scale', 115), valueAt(moving, 'x', 115)]).toEqual([1.5, 0])
})

test('a new value becomes a key only where the property moves', () => {
  expect(setAt(moving, { scale: 3, x: 0.2, blur: 0.5 }, 115)).toEqual([
    { type: 'clip.set', clipIds: ['c1'], transform: { x: 0.2 }, look: { blur: 0.5 } },
    { type: 'clip.keys', clipId: 'c1', property: 'scale', keys: [{ at: 15, value: 3, ease: 'linear' }] },
  ])
  expect(toggleKey(moving, 'scale', 120)).toMatchObject([{ replace: true, keys: [{ at: 10 }, { at: 30 }] }])
  const single: Clip = { ...moving, motion: [{ property: 'hue', keys: [{ at: 5, value: 30 }] }] }
  expect(toggleKey(single, 'hue', 105)).toEqual([{ type: 'clip.keys', clipId: 'c1', property: 'hue' }, { type: 'clip.set', clipIds: ['c1'], look: { hue: 30 } }])
})

test('edits wait for each other and build on the newest revision', async () => {
  const sent: number[] = []
  let revision = 1
  let wake = () => {}
  const project = () => ({ revision, sequences: [], assets: [] })
  const transport: Transport = {
    blob: vi.fn(),
    async call(name, args: any) {
      if (name === 'watch') {
        if (args.epoch) await new Promise<void>((r) => (wake = r))
        return { open: true, epoch: 1, tick: revision, revision, shown: 0, dir: '/p', project: args.revision === revision ? undefined : project() }
      }
      sent.push(args.expectedRevision)
      if (args.label === 'bad') throw new EngineError({ code: 'conflict' })
      revision++
      setTimeout(() => wake(), 5)
      return { revision, diff: { changes: [] } }
    },
  }
  const c = new Client(transport)
  c.start()
  await vi.waitFor(() => expect(c.shared.value.revision).toBe(1))
  const results = await Promise.allSettled([c.edit([], 'a'), c.edit([], 'bad'), c.edit([], 'b')])
  c.stop()
  wake()
  expect(sent).toEqual([1, 2, 2])
  expect(results.map((r) => r.status)).toEqual(['fulfilled', 'rejected', 'fulfilled'])
  expect(c.shared.value.project?.revision).toBe(3)
})

test('pointing at something works right after opening, and once', async () => {
  let wake = () => {}
  let tick = 1
  const selection = { playhead: 7, range: null, clipIds: [], annotationId: null }
  const transport: Transport = {
    blob: vi.fn(),
    async call(_, args: any) {
      if (args.tick === tick) await new Promise<void>((r) => (wake = r))
      return { open: true, epoch: 1, tick, revision: 1, shown: 1, selection, playing: false, dir: '/p', project: { revision: 1 } }
    },
  }
  const c = new Client(transport)
  const seen: unknown[] = []
  // By then the window knows the project, so the place exists.
  c.onShow = (s) => seen.push([s.playhead, c.shared.value.dir])
  c.start()
  await vi.waitFor(() => expect(seen).toEqual([[7, '/p']]))
  tick = 2
  wake()
  await new Promise((r) => setTimeout(r, 20))
  c.stop()
  wake()
  expect(seen).toHaveLength(1)
})

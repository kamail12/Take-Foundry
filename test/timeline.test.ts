import { test } from 'node:test'
import assert from 'node:assert/strict'
import { newProject, revise } from '../server/project.ts'
import { timeline, locate, timecode } from '../client/timeline.ts'
test('frame 72 opens the selected wave take at local zero, end stays inside exit', () => {
  const p = newProject()
  revise(p, 'wave', { roll: 27 })
  const seq = timeline(p, { wave: 1 })
  assert.equal(locate(seq, 71).shot.id, 'approach')
  assert.equal(locate(seq, 72).version.number, 1)
  assert.equal(locate(seq, 72).start, 72)
  assert.equal(locate(seq, 239).shot.id, 'exit')
  assert.equal(timecode(126, 24), '00:05:06')
})

test('timeline ruler uses whole frames and grows more detailed with the available space', async () => {
  const { ruler, frameAt } = await import('../client/timeline.ts')
  const labels = (width: number) =>
    ruler(240, 24, width)
      .filter((t) => t.label)
      .map((t) => t.frame)
  assert.deepEqual(labels(1200), [0, 24, 48, 72, 96, 120, 144, 168, 192, 216, 240])
  assert.ok(labels(300).length <= 6)
  assert.ok(labels(4800).includes(126))
  assert.equal(frameAt(359, 1200, 240), 71)
  assert.equal(frameAt(360, 1200, 240), 72)
  assert.equal(frameAt(1200, 1200, 240), 239)
  assert.equal(frameAt(-24, 1200, 240), 0)
})

test('waveform preserves brief peaks from either stereo channel without normalizing quiet passages', async () => {
  const { envelope } = await import('../client/timeline.ts')
  const left = new Float32Array([0, 0.125, 0, -0.25, 0, 0, 0, 0])
  const right = new Float32Array([0, 0, 0, 0, 0, 0.75, 0, 0])
  assert.deepEqual(envelope([left, right], 4), [0.125, 0.25, 0.75, 0])
  assert.deepEqual(envelope([left, right], 2), [0.25, 0.75])
})

test('a ten second wave revision leaves older timelines and annotations intact', async () => {
  const { annotate } = await import('../server/project.ts')
  const p = newProject()
  revise(p, 'wave', { roll: 25 })
  const old = annotate(p, 'wave', 2, 4, 'Drugi statek')
  revise(p, 'wave', { duration: 10, escort: true })
  const latest = timeline(p, {})
  const prior = timeline(p, { wave: 2 })
  assert.equal(latest[1].shot.duration, 10)
  assert.equal(latest[2].start, 312)
  assert.equal(latest[2].end, 384)
  assert.equal(prior[2].start, 168)
  assert.equal(prior[2].end, 240)
  assert.equal(old.frame, 76)
  assert.equal(annotate(p, 'exit', 1, 12, 'Zmiana').seconds, 13.5)
  assert.equal(annotate(p, 'exit', 1, 12, 'Poprzedni montaż', { wave: 2 }).seconds, 7.5)
  assert.throws(() => annotate(p, 'wave', 2, 96, 'Poza zakresem'))
  assert.equal(annotate(p, 'wave', 3, 239, 'Koniec').frame, 311)
  const v = revise(p, 'wave', { zoom: 1.04 })
  assert.equal(v.duration, 10)
  assert.equal(v.escort, true)
})

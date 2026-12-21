import { test } from 'node:test'
import assert from 'node:assert/strict'
import { newProject, revise, annotate, cut } from '../server/project.ts'

test('a note at 5.25s stays with wave v1 after a targeted revision', () => {
  const film = newProject()
  const original = structuredClone(film.shots)
  const note = annotate(film, 'wave', 1, 54, 'Zmniejsz przechył, bo znika pokład')
  assert.deepEqual(
    [note.sceneId, note.shotId, note.version, note.frame, note.seconds, note.localSeconds],
    ['crossing', 'wave', 1, 126, 5.25, 2.25]
  )
  assert.throws(() => annotate(film, 'wave', 1, 96, 'Za daleko'))
  revise(film, 'wave', { roll: 18, reason: 'Widać pokład' })
  assert.deepEqual(film.shots[0], original[0])
  assert.deepEqual(film.shots[2], original[2])
  assert.deepEqual(film.shots[1].versions[0], original[1].versions[0])
  assert.equal(film.shots[1].versions[1].roll, 18)
  assert.equal(film.notes[0].version, 1)
  assert.throws(() => cut(film, 'export'), /akceptac/i)
})

function originalFraming() {
  return { ...newProject().shots[1].versions[0], camera: 'cut' as const }
}

test('wave lifts the ship before peak roll, then damps out before the cut', async () => {
  const { pose } = await import('../film/motion.ts')
  const v = { ...originalFraming(), roll: 26 }
  const at = (frame: number) => pose('wave', frame, 24, v)
  assert.ok(at(43).height > at(0).height + 0.45)
  assert.ok(Math.abs(at(48).roll) > 0.38)
  assert.ok(Math.abs(at(95).roll) < 0.06)
  assert.deepEqual(at(48), pose('wave', 96, 48, v))
  assert.ok(at(0).z > at(95).z)
})

test('the escort catches the tug from astern without touching it, above the same moving wave', async () => {
  const { pose, escortPose } = await import('../film/motion.ts')
  const v = { ...originalFraming(), roll: 25, escort: true, duration: 10 }
  const at = (frame: number) => pose('wave', frame, 24, v)
  assert.equal(at(0).z, pose('wave', 0, 24, newProject().shots[1].versions[0]).z)
  assert.equal(at(240).z, pose('exit', 0, 24, v).z)
  const gap = (f: number) => escortPose(at(f), v).z - at(f).z
  assert.ok(gap(4) > 12 && gap(80) < gap(4) && gap(175) < 3)
  for (let f = 0; f < 240; f++) {
    const other = escortPose(at(f), v)
    assert.ok(other.x < -2.6)
    assert.ok(other.z > 4)
    assert.ok(Number.isFinite(other.height))
  }
})

test('escort peels away from the red buoy before the stern camera cut', async () => {
  const { pose, escortPose } = await import('../film/motion.ts')
  const v = { ...originalFraming(), escort: true, duration: 10 }
  const escort = (f: number) => escortPose(pose('wave', f, 24, v), v)
  assert.ok(escort(180).x > -4)
  assert.ok(escort(220).yaw > 0.5)
  assert.ok(escort(239).x < -6)
})

test('both boats clear the buoys together, keep formation across cuts and slow at the pier', async () => {
  const { pose, escortPose } = await import('../film/motion.ts')
  const v = { ...originalFraming(), convoy: true, duration: 10, escort: true }
  const at = (shot: string, f: number) => {
    const lead = pose(shot, f, 24, v)
    const escort = escortPose(lead, v)
    return { x: lead.x, z: lead.z, t: lead.t, escort }
  }
  assert.deepEqual(at('wave', 240), at('exit', 0))
  assert.deepEqual(at('exit', 72), at('pier', 0))
  for (const [id, length] of [
    ['wave', 240],
    ['exit', 72],
    ['pier', 120],
  ] as const) {
    for (let i = 0; i < length; i++) {
      const { x, z, escort } = at(id, i)
      assert.ok(x - escort.x > 2.35)
      if (id !== 'wave' || i >= 200) {
        assert.ok(Math.abs(escort.z - z) < 1)
        assert.ok(escort.x > -1.7 && x < 1.55)
        assert.ok(Math.abs(escort.yaw) < 0.15)
      }
    }
  }
  assert.ok(at('pier', 0).z - at('pier', 119).z > 5)
  assert.ok(at('pier', 118).z - at('pier', 119).z < 0.002)
})

test('two sailors walk from different bows, arrive on the boards and take turns speaking', async () => {
  const { sailorPose } = await import('../film/farewell.ts')
  for (const side of [-1, 1]) {
    const start = sailorPose(side, 0)
    const end = sailorPose(side, 7.9)
    assert.ok(start.z > -10.6 && start.x * side > 1)
    assert.ok(end.z < -12.3 && end.z > -14)
    assert.ok(end.x * side > 0.4 && end.x * side < 1)
    assert.ok(Math.abs(end.y - 1.075) < 0.02)
    assert.ok(sailorPose(side, 3.8).speaking === (side === 1))
    assert.ok(sailorPose(side, 6.2).speaking === (side === -1))
  }
})

test('gangway landing is clear of mooring posts', async () => {
  const { pier } = await import('../film/models.ts')
  const { sailorPose } = await import('../film/farewell.ts')
  const dock = pier(true)
  for (const side of [-1, 1]) {
    const { x, z } = sailorPose(side, side === 1 ? 1.94 : 2.15)
    assert.ok(
      !dock.children.some((m) => m.position.y > 1.2 && Math.hypot(m.position.x - x, m.position.z - z) < 0.46)
    )
  }
})

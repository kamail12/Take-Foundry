import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { newProject, revise, appendPier, appendFarewell } from '../server/project.ts'
import { three } from '../server/renderer.ts'

function voyage() {
  const film = newProject()
  appendPier(film)
  appendFarewell(film)
  return film.shots.map(({ id, duration }) => {
    const settings = {
      ...revise(film, id, { convoy: true, camera: 'continuous' }),
      roll: id === 'wave' ? 25 : 12,
      duration: id === 'wave' ? 10 : duration,
    }
    return { id, settings, frames: settings.duration * 24 }
  })
}

test('the camera follows the stern, rounds the bow, follows both wakes and lands on the crew', async () => {
  const { voyageCamera } = await import('../film/camera.ts')
  const { pose } = await import('../film/motion.ts')
  const shots = voyage()
  const path = shots.flatMap(({ id, settings, frames }) =>
    Array.from({ length: frames }, (_, f) => {
      const lead = pose(id, f, 24, settings)
      const cam = voyageCamera(lead)
      return { ...cam, dz: cam.z - lead.z, dx: cam.x - lead.x }
    })
  )
  assert.ok(path[0].dz > 7 && Math.abs(path[72].dx) > 7)
  assert.ok(path[120].dz < -6 && path[205].dz < -7)
  assert.ok(Math.abs(path[300].dx) > 8 && path[360].dz > 8)
  assert.ok(path[504].dz < -8 && path[600].z < -15)
  for (let i = 1; i < path.length; i++) {
    const a = path[i - 1],
      b = path[i]
    const distance = Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z)
    assert.ok(distance < 0.51, 'position jump at ' + i + ' ' + distance)
    assert.ok(Math.hypot(a.tx - b.tx, a.ty - b.ty, a.tz - b.tz) < 0.16, 'aim jump at ' + i)
    assert.ok(Math.abs(a.angle - b.angle) < 2.1, 'rotation jump at ' + i)
    assert.ok(Math.hypot(b.x + 5.2, b.z + 13.15) > 1.2 || b.y > 7, 'beacon collision at ' + i)
    if (i > 1) {
      const prev = path[i - 2]
      assert.ok(
        Math.hypot(b.x - 2 * a.x + prev.x, b.y - 2 * a.y + prev.y, b.z - 2 * a.z + prev.z) < 0.045,
        'acceleration at ' + i
      )
    }
  }
})

for (const [label, lengths] of [
  ['original', [3, 10, 3, 5, 8]],
  ['retimed', [7, 4, 2, 9, 12]],
] as const) {
  test(label + ' Three shots match pixel for pixel at every join', async (t) => {
    const dir = mkdtempSync(join(tmpdir(), 'camera-'))
    t.after(() => rmSync(dir, { recursive: true, force: true }))
    let last: Buffer | undefined
    for (const [i, { id, settings }] of voyage().entries()) {
      const duration = lengths[i]
      const out: Buffer[] = []
      await three.render(
        { dir, shotId: id, settings: { ...settings, duration }, indices: [0, duration * 24], fps: 24 },
        new AbortController().signal,
        (file) => out.push(readFileSync(file))
      )
      if (last) assert.ok(last.equals(out[0]), 'mismatch entering ' + id)
      last = out[1]
    }
  })
}

test('the harbor beacon has headroom as the camera reveals the pier beyond the two buoys', async () => {
  const { PerspectiveCamera, Vector3 } = await import('three')
  const { voyageCamera } = await import('../film/camera.ts')
  const { pose } = await import('../film/motion.ts')
  const shots = voyage()
  const camera = new PerspectiveCamera(36, 16 / 9, 0.08, 220)
  for (let frame = 14 * 24 + 12; frame <= 17 * 24; frame++) {
    const { id, settings } = shots[frame < 16 * 24 ? 2 : 3]
    const path = voyageCamera(pose(id, frame - (id === 'exit' ? 13 : 16) * 24, 24, settings))
    camera.position.set(path.x, path.y, path.z)
    camera.lookAt(path.tx, path.ty, path.tz)
    camera.updateMatrixWorld()
    const tip = new Vector3(-5.2, 6.275, -13.15).project(camera)
    assert.ok(tip.y < 0.96, 'beacon clipped at ' + frame + ': ' + tip.y)
  }
})

test('the nearer stern stays above the bottom of frame when clearing the dock', async () => {
  const { PerspectiveCamera, Vector3 } = await import('three')
  const { voyageCamera } = await import('../film/camera.ts')
  const { pose } = await import('../film/motion.ts')
  const camera = new PerspectiveCamera(36, 16 / 9, 0.08, 220)
  for (let f = 0; f <= 72; f++) {
    const lead = pose('pier', f, 24, voyage()[3].settings)
    const path = voyageCamera(lead)
    camera.position.set(path.x, path.y, path.z)
    camera.lookAt(path.tx, path.ty, path.tz)
    camera.updateMatrixWorld()
    const bottom = new Vector3(1.32, 0, lead.z + 1.93).project(camera).y
    assert.ok(bottom > -0.97, 'stern clipped at ' + f + ': ' + bottom)
  }
})

test('the five revised camera descriptions follow the studio language', async () => {
  const { localize } = await import('../client/language.ts')
  const film = newProject()
  appendPier(film)
  appendFarewell(film)
  const reasons = [
    'Start za rufą',
    'Łuk od burty do dziobu',
    'Powrót nad kilwater',
    'Łuk nad przystanią',
    'Zbliżenie na załogę',
  ]
  film.shots.forEach((s, i) => revise(film, s.id, { camera: 'continuous', reason: reasons[i] }))
  const view = localize({ project: film, jobs: [] }, 'en')
  assert.deepEqual(
    view.project.shots.map((s) => s.versions.at(-1)?.reason),
    [
      'Opening behind the stern',
      'Arc from the side to the bow',
      'Back over the wake',
      'Arc above the pier',
      'Push in on the crew',
    ]
  )
})

test('fresh and appended shots default to continuous travel, explicit cuts survive edits', () => {
  const film = newProject()
  appendPier(film)
  appendFarewell(film)
  assert.equal(film.transitionFrames, 0)
  for (const s of film.shots) assert.equal(s.versions[0].camera, 'continuous', s.id)
  revise(film, 'exit', { camera: 'cut' })
  assert.equal(revise(film, 'exit', { duration: 7 }).camera, 'cut')
})

test('retiming keeps the entire journey and the camera velocity across independent edits', async () => {
  const { voyageCamera } = await import('../film/camera.ts')
  const { pose } = await import('../film/motion.ts')
  const shots = voyage()
  for (const lengths of [
    [3, 4, 3, 5, 8],
    [6, 7, 2, 9, 12],
    [1, 20, 1, 20, 1],
    [20, 1, 20, 1, 20],
  ]) {
    let end, before
    for (const [i, { id, settings }] of shots.entries()) {
      const duration = lengths[i]
      const at = (second: number) => pose(id, second * 24, 24, { ...settings, duration })
      const start = voyageCamera(at(0))
      const step = 0.00001
      if (end && before) {
        assert.deepEqual(start, end, 'camera entering ' + id)
        const after = voyageCamera(at(step))
        for (const key of Object.keys(start) as (keyof typeof start)[]) {
          const jump = Math.abs(after[key] - 2 * start[key] + before[key]) / step
          assert.ok(jump < 0.002, id + ' speed jump ' + key + ' ' + jump)
        }
      }
      const reference = (u: number) => pose(id, u * settings.duration * 24, 24, settings)
      assert.deepEqual(at(duration / 2), reference(0.5), id + ' midpoint')
      assert.deepEqual(at(duration), reference(1), id + ' endpoint')
      for (let f = 1; f <= duration * 24; f++) assert.ok(at(f / 24).t > at((f - 1) / 24).t, id + ' stalled')
      before = voyageCamera(at(duration - step))
      end = voyageCamera(at(duration))
    }
  }
})

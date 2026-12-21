import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { newProject } from '../server/project.ts'

test('queue cancels, persists and locks an approved cut to the reviewed version', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'queue-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const { Studio } = await import('../server/studio.ts')
  const film = newProject()
  film.shots = [film.shots[1]]
  film.shots[0].duration = 0.5
  const studio = new Studio(dir, film)
  const job = studio.preview('wave')
  assert.throws(() => studio.approve('wave', 1))
  assert.equal(studio.preview('wave').id, job.id)
  studio.cancel(job.id)
  assert.equal(job.status, 'cancelled')
  const retry = studio.preview('wave')
  while (['queued', 'running'].includes(retry.status)) await wait(100)
  assert.equal(retry.status, 'done', retry.error)
  studio.approve('wave', 1)
  studio.update('wave', { roll: 22, reason: 'wyraźniejszy ruch' })
  const out = studio.assemble('export')
  assert.deepEqual(out.selection, [{ shotId: 'wave', version: 1 }])
  while (['queued', 'running'].includes(out.status)) await wait(100)
  assert.equal(out.status, 'done', out.error)
  const saved = new Studio(dir)
  assert.equal(saved.project.shots[0].approved, 1)
  assert.equal(saved.project.shots[0].versions[1].clip, undefined)
  assert.deepEqual(saved.job(out.id).files, [
    'export-j3.mp4',
    'export-j3-music.wav',
    'export-j3-effects.wav',
    'export-j3.wav',
  ])
})

test('two legacy notes on the same frame can be revised independently and survive restart', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'edit-notes-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const { Studio } = await import('../server/studio.ts')
  const { writeFileSync } = await import('node:fs')
  const project = newProject()
  const anchor = {
    sceneId: 'crossing',
    shotId: 'wave',
    version: 1,
    localFrame: 4,
    frame: 76,
    seconds: 76 / 24,
    localSeconds: 4 / 24,
  }
  const notes = [
    { ...anchor, text: 'Statek' },
    { ...anchor, text: 'Czas' },
  ]
  writeFileSync(join(dir, 'project.json'), JSON.stringify({ project: { ...project, notes }, jobs: [] }))
  const studio = new Studio(dir)
  const [a, b] = studio.project.notes
  assert.ok(a.id && b.id && a.id !== b.id)
  studio.editNote(b.id, 'Czas', 'Dziesięć sekund')
  assert.throws(() => studio.editNote(b.id, 'Czas', 'Stara karta'))
  const saved = new Studio(dir)
  assert.deepEqual(saved.project.notes, [
    { ...notes[0], id: a.id },
    { ...notes[1], id: b.id, text: 'Dziesięć sekund' },
  ])
  assert.notEqual(saved.note('wave', 1, 4, 'Inna').id, b.id)
})

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { chromium } from 'playwright'
import { listen } from '../server/http.ts'
import { cut, durationOf } from '../server/project.ts'
import { Studio } from '../server/studio.ts'

test('first launch opens the finished voyage with editable historical notes and keeps later changes', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'template-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const studio = Studio.open(dir)
  const { project, jobs } = studio
  assert.deepEqual(
    project.shots.map((s) => durationOf(s)),
    [3, 10, 3, 5, 8]
  )
  assert.equal(project.notes.length, 4)
  assert.equal(project.mix.music.volume, 0.3)
  assert.equal(project.mix.red.voice, 'M4')
  assert.throws(() => cut(project, 'export'), /akceptacji/)
  const draft = jobs.at(-1)!
  assert.equal(draft.kind, 'draft')
  assert.equal(draft.files[0], 'draft-' + draft.id + '.mp4')
  assert.ok(draft.files.every((f) => f.startsWith('draft-' + draft.id)))
  assert.deepEqual(draft.selection, cut(project, 'draft'))
  assert.deepEqual(Object.keys(draft.tracks!).sort(), ['blue', 'effects', 'music', 'red'])
  const files = new Set(jobs.flatMap((j) => j.files))
  for (const f of files) assert.ok(existsSync(join(studio.dir, f)), f)
  for (const s of project.shots) {
    for (const v of s.versions) {
      const c = v.clip!
      for (const f of [
        c.video,
        c.audio,
        ...c.frames.map((frame) => frame.file),
        ...Object.values(c.tracks ?? {}),
      ])
        assert.ok(files.has(f), f)
    }
  }
  const { server, url } = await listen(studio, 0)
  t.after(() => {
    server.close()
  })
  const browser = await chromium.launch()
  t.after(() => browser.close())
  const page = await browser.newPage()
  page.setDefaultTimeout(5000)
  await page.goto(url)
  await page.waitForFunction(() => document.querySelector('video')?.duration === 29)
  assert.equal(await page.locator('.note').count(), 3)
  assert.equal(await page.locator('.marker').count(), 3)
  await page.getByRole('button', { name: 'Adnotacje: 2' }).click()
  const original = project.notes[0].text
  await page.locator('footer').getByText(original).click()
  const textbox = page.getByRole('textbox')
  assert.equal(await textbox.inputValue(), original)
  assert.equal(await page.locator('.version[aria-pressed=true] .badge').innerText(), 'v2')
  await textbox.fill('Przykład edycji')
  await page.getByRole('button', { name: 'Zapisz zmiany' }).click()
  await page.locator('.note').filter({ hasText: 'Przykład edycji' }).waitFor()
  studio.update('wave', { duration: 9 })
  const reopened = Studio.open(dir)
  assert.equal(reopened.project.notes[0].text, 'Przykład edycji')
  assert.equal(durationOf(reopened.project.shots[1]), 9)
  assert.ok(!reopened.project.showAllNotesOnOpen)
  assert.equal(Studio.open(join(dir, 'other')).project.notes[0].text, original)
})

test('the short starter plan stays available and is never replaced by the template on restart', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'starter-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const studio = Studio.open(dir, 'plan')
  assert.equal(studio.project.shots.length, 3)
  assert.equal(studio.project.notes.length, 0)
  assert.deepEqual(Studio.open(dir).project, studio.project)
})

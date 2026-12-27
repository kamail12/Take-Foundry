// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { MEDIA, expect, test } from './studio.ts'

test('seeking shows the exact frame, stepping moves by one', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await studio.goto(299)
  const red = await studio.color(0.2, 0.9)
  await page.keyboard.press('ArrowRight')
  await expect(page.getByTestId('preview')).toHaveAttribute('data-frame', '300')
  const blue = await studio.color(0.2, 0.9)
  expect(red[0]! - red[2]!).toBeGreaterThan(100)
  expect(blue[2]! - blue[0]!).toBeGreaterThan(100)
  await expect(page.getByTestId('timecode')).toHaveText('00:00:10:00')
  await page.keyboard.press('Shift+ArrowLeft')
  expect(await studio.frame()).toBe(290)
  await page.keyboard.press('ArrowDown')
  expect(await studio.frame()).toBe(300)
  await page.keyboard.press('Home')
  expect(await studio.frame()).toBe(0)
  const ruler = (await page.getByTestId('ruler').boundingBox())!
  await studio.drag({ x: ruler.x + 10, y: ruler.y + 10 }, (await studio.zoom()) * 5)
  expect(await studio.frame()).toBeGreaterThan(140)
})

test('playback runs in time with the sound and stops', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await page.keyboard.press(' ')
  await expect.poll(studio.frame).toBeGreaterThan(5)
  const [a, t] = [await studio.frame(), Date.now()]
  await page.waitForTimeout(2000)
  const [b, u] = [await studio.frame(), Date.now()]
  expect((b - a) / 30 / ((u - t) / 1000)).toBeCloseTo(1, 0)
  const stats = await studio.state((e) => e.playback.stats)
  expect(stats.drawn).toBeGreaterThan(20)
  // Not the space bar: on a busy computer the film may be over by now, and space would start it again.
  await page.keyboard.press('k')
  const still = await studio.frame()
  await page.waitForTimeout(200)
  expect(await studio.frame()).toBe(still)
  await expect(page.getByTestId('preview')).toHaveAttribute('data-frame', String(still))
})

test('split, trim with the mouse, move with snapping, delete with ripple, undo all, redo all', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  const before = await studio.clips()
  await studio.goto(150)
  await page.keyboard.press('s')
  await expect.poll(async () => (await studio.clips()).length).toBe(6)
  const zoom = await studio.zoom()
  // The second piece loses one second at its start.
  let box = await studio.clipBox(1)
  await studio.drag({ x: box.x + 3, y: box.y + 30 }, zoom)
  await expect.poll(async () => (await studio.clips()).filter((c) => c[0] === 'V1')[1]).toEqual(['V1', 150, 120, 180])
  // Blue goes to V2 and snaps to the start of the film.
  box = await studio.clipBox(2)
  const v2 = (await page.locator('.track-body').first().boundingBox())!
  await studio.drag({ x: box.x + 60, y: box.y + 30 }, v2.x - box.x + 4, v2.y + 20 - box.y - 30)
  await expect.poll(studio.clips).toContainEqual(['V2', 0, 240, 0])
  expect((await studio.clips()).filter((c) => c[2] === 240).map((c) => c[1])).toEqual([0, 0])
  await page.keyboard.press('Delete')
  await expect.poll(async () => (await studio.clips()).length).toBe(4)
  const after = await studio.clips()
  for (let i = 0; i < 4; i++) await page.keyboard.press('ControlOrMeta+z')
  await expect.poll(studio.clips).toEqual(before)
  for (let i = 0; i < 4; i++) await page.keyboard.press('ControlOrMeta+Shift+z')
  await expect.poll(studio.clips).toEqual(after)
})

test('dropping onto another clip is refused, the modifier overwrites', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  const box = await studio.clipBox(1)
  const zoom = await studio.zoom()
  await studio.drag({ x: box.x + 60, y: box.y + 30 }, -zoom * 3)
  await expect(page.locator('.toast.bad')).toContainText('Another clip is in the way')
  expect(await studio.clips()).toContainEqual(['V1', 300, 240, 0])
  await studio.drag({ x: box.x + 60, y: box.y + 30 }, -zoom * 3, 0, { modifiers: ['Control'] })
  await expect.poll(async () => (await studio.clips()).filter((c) => c[0] === 'V1').map((c) => c.slice(1))).toEqual([[0, 210, 0], [210, 240, 0]])
})

test('a file goes from the list to the timeline, moves and scales in the preview', async ({ studio }) => {
  const ids = studio.prepare(['red.mp4', 'logo.png'], ['red.mp4'])
  await studio.open()
  const { page } = studio
  const item = (await page.locator(`[data-asset="${ids[1]}"]`).boundingBox())!
  const v2 = (await page.locator('.track-body').first().boundingBox())!
  await studio.drag({ x: item.x + 100, y: item.y + 15 }, v2.x + 2 - item.x - 100, v2.y + 20 - item.y - 15)
  await expect.poll(studio.clips).toContainEqual(['V2', 0, 150, 0])
  await studio.goto(10)
  const green = (c: number[]) => c[1]! - c[0]! > 80
  await expect.poll(async () => green(await studio.color(0.5, 0.5))).toBe(true)
  const stage = (await page.locator('.overlay').boundingBox())!
  await page.mouse.click(stage.x + stage.width / 2, stage.y + stage.height / 2)
  const handle = (await page.locator('.handles .se').boundingBox())!
  await studio.drag({ x: handle.x + 5, y: handle.y + 5 }, -stage.width * 0.35, -stage.height * 0.35)
  await expect.poll(() => studio.state((e) => e.project!.sequences[0]!.tracks[1]!.clips[0]!.transform?.scale ?? 1)).toBeLessThan(0.45)
  await studio.drag({ x: stage.x + stage.width / 2, y: stage.y + stage.height / 2 }, stage.width * 0.3, stage.height * 0.3)
  await expect.poll(() => studio.state((e) => e.project!.sequences[0]!.tracks[1]!.clips[0]!.transform?.x ?? 0)).toBeCloseTo(0.3, 1)
  // The left half of the footage is red and shows again where the badge was.
  await expect.poll(async () => green(await studio.color(0.45, 0.45))).toBe(false)
  expect(green(await studio.color(0.8, 0.8))).toBe(true)
})

test('captions: speech to captions, edit, export as SRT', async ({ studio }) => {
  const [red] = studio.prepare(['red.mp4'])
  await studio.open()
  const { page } = studio
  await page.evaluate(([id, path]) => window.takefoundry!.client.call('transcript_import', { assetId: id, path }), [red, join(MEDIA, 'words.json')])
  await page.getByRole('tab', { name: 'Transcript' }).click()
  await page.getByRole('button', { name: 'far', exact: true }).click()
  expect(await studio.frame()).toBe(120)
  await page.getByRole('button', { name: 'it', exact: true }).click({ modifiers: ['Shift'] })
  await expect(page.locator('.transcript .marked')).toHaveCount(6)
  // Cutting by text: the marked words leave the film.
  await page.keyboard.press('Escape')
  await page.keyboard.press('Delete')
  await expect(page.locator('.transcript button')).toHaveCount(11)
  await page.getByRole('button', { name: 'Captions from speech' }).click()
  await expect(page.locator('.lane.captions .caption')).not.toHaveCount(0)
  await page.locator('.lane.captions .caption').first().click()
  await page.getByRole('textbox', { name: 'Text' }).fill('Edited by hand')
  await page.getByRole('textbox', { name: 'Text' }).blur()
  await expect(page.locator('.lane.captions .caption').first()).toHaveText('Edited by hand')
  await page.getByRole('button', { name: 'SRT' }).click()
  await expect(page.locator('.toast')).toContainText('Film.srt')
  expect(readFileSync(join(studio.dir, 'exports/Film.srt'), 'utf8')).toContain('Edited by hand')
})

test('a vertical version of the cut', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await page.getByRole('combobox', { name: 'Sequence' }).selectOption('+')
  await page.getByRole('button', { name: 'Create' }).click()
  await expect(page.locator('dialog')).toHaveCount(0)
  await expect.poll(async () => { const b = (await page.getByTestId('preview').boundingBox())!; return b.width / b.height }).toBeCloseTo(9 / 16, 1)
  expect(await studio.state((e) => e.project!.sequences.map((s) => [s.width, s.height, s.tracks.flatMap((t) => t.clips).length]))).toEqual([[1280, 720, 4], [1080, 1920, 4]])
  // Filled frame: no black above the picture.
  await studio.goto(5)
  expect((await studio.color(0.1, 0.02)).reduce((a, b) => a + b)).toBeGreaterThan(80)
})

test('export of the marked range shows progress and leaves one finished file', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await studio.goto(290)
  await page.keyboard.press('i')
  await studio.goto(309)
  await page.keyboard.press('o')
  await page.keyboard.press('ControlOrMeta+e')
  await expect(page.getByRole('checkbox')).toBeChecked()
  await page.getByRole('dialog').getByRole('button', { name: 'Export' }).click()
  await expect(page.locator('.export.done')).toContainText('1280×720 · 30 fps · H.264 · 0.7 s', { timeout: 45_000 })
  expect(existsSync(join(studio.dir, 'exports/Film.mp4'))).toBe(true)
})

test('an agent proposal is looked at, then applied', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await page.getByRole('button', { name: 'Agents' }).click()
  await page.getByRole('checkbox').check()
  await page.getByRole('button', { name: 'Done' }).click()
  const agent = await studio.agent()
  const { revision } = await agent.tool('project_summary')
  await agent.tool('edit_batch', { expectedRevision: revision, label: 'Shorter opening', ops: [{ type: 'range.delete', start: '0f', end: '100f' }] })
  const card = page.getByRole('region', { name: 'Proposed change' })
  await expect(card).toContainText('Shorter opening')
  await expect(card).toContainText('Length 0:18.0 → 0:14.7')
  await expect(card).not.toContainText(/\bc\d+\b|\d+f\b/)
  expect((await studio.clips())[0]).toEqual(['V1', 0, 300, 0])
  await card.getByRole('button', { name: 'Look' }).click()
  await expect(page.getByTestId('timeline').locator('.clip.video').first()).toHaveAttribute('aria-label', /0:00\.0–0:06\.7/)
  await card.getByRole('button', { name: 'Apply' }).click()
  await expect.poll(async () => (await studio.clips())[0]).toEqual(['V1', 0, 200, 100])
  await expect(card).toHaveCount(0)
})

test('an agent points at a place and the window follows', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const agent = await studio.agent()
  await agent.tool('show', { start: '400f', end: '430f' })
  await expect.poll(studio.frame).toBe(400)
  await expect(studio.page.locator('.range-bar')).toBeVisible()
})

test('everything is back after closing and opening again', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await studio.goto(100)
  await page.keyboard.press('s')
  await expect.poll(async () => (await studio.clips()).length).toBe(6)
  await page.keyboard.press('t')
  await expect.poll(async () => (await studio.clips()).length).toBe(7)
  const clips = await studio.clips()
  await page.keyboard.press('ControlOrMeta+s')
  await expect(page.locator('.toast')).toContainText('Saved')
  await page.getByRole('button', { name: 'Close the project' }).click()
  await page.getByRole('navigation', { name: 'Recent projects' }).getByRole('button').first().click()
  await expect.poll(studio.clips).toEqual(clips)
})

test('a new project from the welcome screen', async ({ studio }) => {
  await studio.open(null)
  const { page } = studio
  await page.getByRole('button', { name: 'New project' }).click()
  await page.getByRole('textbox', { name: 'Title' }).fill('Nowy film')
  await page.getByRole('button', { name: 'Create' }).click()
  await expect(page.getByText('Drop files here or import them')).toBeVisible()
  await page.getByRole('button', { name: 'Import media' }).click()
  await page.getByRole('textbox').last().fill(join(MEDIA, 'red.mp4'))
  await page.getByRole('button', { name: 'Choose' }).click()
  await page.locator('.media-item').dblclick()
  await expect.poll(studio.clips).toContainEqual(['V1', 0, 300, 0].map((v, i) => (i === 2 ? expect.any(Number) : v)) as never)
})

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { expect, test, type Studio } from './studio.ts'

// Red plays in frames 0 to 299, blue in 300 to 539.
const write = async (s: Studio, text: string, area = false) => {
  await s.page.keyboard.press('m')
  await s.page.getByRole('textbox', { name: 'Note' }).fill(text)
  if (area) {
    await s.page.getByRole('button', { name: 'Mark an area' }).click()
    const b = (await s.page.locator('.overlay').boundingBox())!
    await s.drag({ x: b.x + b.width * 0.25, y: b.y + b.height * 0.2 }, b.width * 0.25, b.height * 0.4)
  }
  await s.page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(s.page.locator('.notes .note.chosen')).toContainText(text)
}
const note = (s: Studio, text: string) => s.page.locator('.notes .note', { hasText: text })

test('a note on one frame stores frame, clip, source and version, and an agent reads the same', async ({ studio }) => {
  const [, blue] = studio.prepare()
  await studio.open()
  await studio.goto(345)
  await write(studio, 'Logo is too bright', true)
  const agent = await studio.agent()
  const { annotations } = await agent.tool('annotation_list', { status: 'open' })
  expect(annotations).toHaveLength(1)
  const full = (await agent.tool('annotation_get', { id: annotations[0].id })).annotation
  const stored = await studio.state((e) => e.project!.annotations![0]!)
  const tick = 705_600_000
  expect(stored.anchor).toMatchObject({ revision: 3, timelineStart: (345 * tick) / 30, timelineEnd: (346 * tick) / 30, range: false })
  expect(stored.anchor.pieces[0]).toMatchObject({ assetId: blue, sourceStart: (45 * tick) / 30 })
  expect(stored.anchor.region).toMatchObject({ x: expect.closeTo(0.25, 2), y: expect.closeTo(0.2, 2), w: expect.closeTo(0.25, 2), h: expect.closeTo(0.4, 2) })
  expect(JSON.stringify(full)).toContain('Logo is too bright')
  expect(full).toMatchObject({ link: 'attached', by: 'user', kind: 'frame', marked: { revision: 3, at: '345f', clipId: stored.anchor.pieces[0]!.clipId } })
  expect(JSON.stringify(full.marked)).toContain(blue)
  await expect(note(studio, 'Logo')).toContainText('source 1.500 s')
  await expect(studio.page.locator('.overlay .note-region')).toBeVisible()
})

test('a note keeps its material when the clip is trimmed and moved', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  await studio.goto(100)
  await write(studio, 'Look here')
  await studio.page.keyboard.press('Escape')
  // Cut 40 frames off the front with ripple: the marked picture is now 40 frames earlier.
  await studio.goto(40)
  await studio.page.keyboard.press('q')
  await expect.poll(studio.clips).toContainEqual(['V1', 0, 260, 40])
  await studio.page.getByRole('tab', { name: 'Notes' }).click()
  await note(studio, 'Look here').getByRole('button').first().click()
  expect(await studio.frame()).toBe(60)
  // Move the clip 20 frames... to free space behind the other clip.
  const box = await studio.clipBox(0)
  const zoom = await studio.zoom()
  await studio.page.keyboard.press('Escape')
  await studio.drag({ x: box.x + box.width / 2, y: box.y + 30 }, zoom * (600 / 30))
  await expect.poll(async () => (await studio.clips()).filter((c) => c[0] === 'V1' && c[3] === 40)[0]?.[1]).toBeGreaterThan(400)
  const start = (await studio.clips()).find((c) => c[0] === 'V1' && c[3] === 40)![1]
  await studio.page.getByRole('tab', { name: 'Notes' }).click()
  await note(studio, 'Look here').getByRole('button').first().click()
  expect(await studio.frame()).toBe(start + 60)
  await expect(note(studio, 'Look here')).toHaveAttribute('data-link', 'attached')
})

test('a range note, a split through it, and removing part of it', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await studio.goto(60)
  await page.keyboard.press('i')
  await studio.goto(119)
  await page.keyboard.press('o')
  await write(studio, 'Tighten this')
  await expect(note(studio, 'Tighten')).toContainText('00:00:02:00 – 00:00:04:00')
  await page.keyboard.press('Escape')
  await page.keyboard.press('x')
  await studio.goto(90)
  await page.keyboard.press('s')
  await expect.poll(async () => (await studio.clips()).filter((c) => c[0] === 'V1').length).toBe(3)
  await page.getByRole('tab', { name: 'Notes' }).click()
  await expect(note(studio, 'Tighten')).toHaveAttribute('data-link', 'attached')
  // Remove the first piece.
  await page.locator('.clip.video').first().click()
  await page.keyboard.press('Delete')
  await page.getByRole('tab', { name: 'Notes' }).click()
  await expect(note(studio, 'Tighten')).toHaveAttribute('data-link', 'partial')
  await expect(note(studio, 'Tighten')).toContainText('00:00:00:00 – 00:00:01:00')
  await expect(note(studio, 'Tighten')).toContainText('Part of the marked material is gone')
})

test('removing the material detaches the note visibly, undo and pinning bring it back', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await studio.goto(100)
  await write(studio, 'Lost soon')
  await page.keyboard.press('Escape')
  await page.locator('.clip.video').first().click()
  await page.keyboard.press('Delete')
  await expect(page.locator('.marker.detached')).toHaveCount(1)
  await page.getByRole('tab', { name: 'Notes' }).click()
  await page.getByRole('button', { name: /^Detached/ }).click()
  await expect(note(studio, 'Lost soon')).toContainText('Detached: the clip was deleted')
  const agent = await studio.agent()
  const { annotations } = await agent.tool('annotation_list', { status: 'detached' })
  expect(annotations[0]).toMatchObject({ link: 'detached' })

  await page.keyboard.press('ControlOrMeta+z')
  await expect(page.locator('.marker.detached')).toHaveCount(0)
  await expect(page.locator('.marker.open')).toHaveCount(1)
  await page.keyboard.press('ControlOrMeta+Shift+z')
  await expect(page.locator('.marker.detached')).toHaveCount(1)

  await note(studio, 'Lost soon').getByRole('button').first().click()
  await studio.goto(30)
  await page.getByRole('button', { name: 'Pin here' }).click()
  await expect(page.locator('.marker.open')).toHaveCount(1)
  expect(await studio.state((e) => e.project!.annotations![0]!.placement.link)).toBe('attached')
})

test('trimming away only the marked frame detaches the note, extending the clip attaches it again', async ({ studio }) => {
  studio.prepare(['red.mp4'])
  await studio.open()
  const { page } = studio
  await studio.goto(280)
  await write(studio, 'Near the end')
  await page.keyboard.press('Escape')
  await studio.goto(200)
  await page.keyboard.press('w')
  await expect(page.locator('.marker.detached')).toHaveCount(1)
  const box = await studio.clipBox(0)
  await studio.drag({ x: box.x + box.width - 3, y: box.y + 30 }, (await studio.zoom()) * 4)
  await expect.poll(studio.clips).toContainEqual(['V1', 0, 300, 0])
  await expect(page.locator('.marker.open')).toHaveCount(1)
})

test('the agent finds the exact frame, changes the cut and marks the note as done', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  await studio.goto(330)
  await write(studio, 'Start the blue part here')
  const agent = await studio.agent()
  await expect.poll(async () => JSON.stringify(await agent.tool('selection_get'))).toContain('Start the blue part here')
  const id = (await agent.tool('annotation_list', {})).annotations[0].id
  const about = (await agent.tool('annotation_get', { id })).annotation
  const { clipId } = about.now
  const { revision } = await agent.tool('project_summary')
  await agent.tool('edit_batch', { expectedRevision: revision, label: 'Start blue on the marked frame', ops: [{ type: 'clip.trim', clipId, start: '330f', ripple: 'all' }, { type: 'annotation.resolve', id, note: 'Blue now starts on this frame' }] })
  await expect.poll(studio.clips).toContainEqual(['V1', 300, 210, 30])
  await expect(page.locator('.marker.resolved')).toHaveCount(1)
  await expect(note(studio, 'Start the blue')).toContainText('Resolved by the agent: Blue now starts on this frame')
  await expect(page.getByRole('button', { name: /^Undo: Start blue/ })).toBeEnabled()
  await page.keyboard.press('ControlOrMeta+z')
  await expect(page.locator('.marker.open')).toHaveCount(1)
  expect(await studio.clips()).toContainEqual(['V1', 300, 240, 0])
})

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { expect, test } from './studio.ts'

const film = (colour: string) => `export default ({ canvas, width, height }) => {
  const g = canvas.getContext('2d')
  return () => { g.fillStyle = '${colour}'; g.fillRect(0, 0, width, height) }
}`

test('a scene written by the assistant is followed, seen and swapped into the cut', async ({ studio }) => {
  const [red] = studio.prepare(['red.mp4'])
  await studio.open()
  const { page } = studio
  const agent = await studio.agent()
  await page.getByRole('tab', { name: 'Exports' }).click()

  // One that never ends shows its progress and can be stopped by the person.
  await agent.tool('scene_write', { scene: 'endless', files: { 'scene.js': "export default ({ canvas }) => { canvas.getContext('2d'); return (t, n) => { while (n > 5); } }" } })
  await agent.tool('scene_render', { scene: 'endless', seconds: 1, wait: 0 })
  const row = page.getByRole('listitem').filter({ hasText: 'Scene “endless”' })
  await expect(row.getByRole('progressbar')).toBeVisible()
  await row.getByRole('button', { name: 'Cancel' }).click()
  await expect(row).toContainText('no file was left')

  await agent.tool('scene_write', { scene: 'broken', files: { 'scene.js': 'export default () => {\n  nothing()\n}' } })
  await expect(agent.tool('scene_render', { scene: 'broken', seconds: 1 })).rejects.toThrow('scene.js:2:')
  await expect(page.getByRole('listitem').filter({ hasText: 'Scene “broken”' })).toContainText('scene.js:2:')

  await agent.tool('scene_write', { scene: 'green', files: { 'scene.js': film('#00ff00') } })
  const made = await agent.tool('scene_render', { scene: 'green', seconds: 5 })
  const item = page.locator(`[data-asset="${made.assetId}"]`)
  await expect(item).toContainText('0:05')

  // The person puts it where the selected clip was, picture only: the sound plays on.
  const box = await studio.clipBox(0)
  await page.mouse.click(box.x + 60, box.y + 30)
  await item.click()
  await item.getByRole('button', { name: 'Put in place of the selected clip' }).click()
  await expect.poll(studio.clips).toEqual([['V1', 0, 150, 0], ['A1', 0, 300, 0]])
  await studio.goto(60)
  const [r, g, b] = await studio.color(0.5, 0.5)
  expect(g! - Math.max(r!, b!)).toBeGreaterThan(200)
  await page.keyboard.press('ControlOrMeta+z')
  await expect.poll(() => studio.state((e) => e.seq!.tracks[0]!.clips[0]!.content)).toMatchObject({ assetId: red })
})

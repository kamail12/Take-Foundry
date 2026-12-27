// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { expect, test, type Studio } from './studio.ts'

const T = 705_600_000
const first = (s: Studio) => s.state((e) => e.seq!.tracks[0]!.clips[0]!)
const keysOf = async (s: Studio, p: string) => (await first(s)).motion?.find((m) => m.property === p)?.keys.map((k) => [Math.round((k.at * 30) / T), Number(k.value.toFixed(2))]) ?? []

test('a zoom from the inspector moves the picture, dragging writes keys, undo takes all back', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  const box = await studio.clipBox(0)
  await page.mouse.click(box.x + 60, box.y + 30)
  await page.getByRole('button', { name: 'Zoom in', exact: true }).click()
  await expect.poll(() => keysOf(studio, 'scale')).toEqual([[0, 1], [300, 1.25]])
  await studio.goto(150)
  await expect(page.getByRole('textbox', { name: 'Scale' })).toHaveValue('112.5')
  // The picture follows its keys: a point on the red half that moved to the blocks on the right.
  await page.getByRole('button', { name: 'Keyframe: X' }).click()
  await expect.poll(() => keysOf(studio, 'x')).toEqual([[150, 0]])
  await studio.goto(200)
  const stage = (await page.locator('.overlay').boundingBox())!
  await studio.drag({ x: stage.x + stage.width / 2, y: stage.y + stage.height / 2 }, stage.width * 0.25)
  await expect.poll(() => keysOf(studio, 'x')).toEqual([[150, 0], [200, 0.25]])
  expect((await first(studio)).transform?.x ?? 0).toBe(0)
  await expect(page.locator('.key-mark')).toHaveCount(4)
  const mark = (await page.locator('.key-mark').nth(2).boundingBox())!
  await studio.drag({ x: mark.x + 4, y: mark.y + 4 }, (await studio.zoom()) * 2)
  await expect.poll(() => keysOf(studio, 'x')).toEqual([[150, 0], [260, 0.25]])
  await page.keyboard.press(',')
  expect(await studio.frame()).toBe(150)
  for (let i = 0; i < 4; i++) await page.keyboard.press('ControlOrMeta+z')
  await expect.poll(async () => (await first(studio)).motion ?? []).toEqual([])
})

test('the camera goes to an area drawn on the preview', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  const box = await studio.clipBox(0)
  await page.mouse.click(box.x + 60, box.y + 30)
  await page.getByRole('button', { name: 'Zoom to an area' }).click()
  const stage = (await page.locator('.overlay').boundingBox())!
  await studio.drag({ x: stage.x + stage.width * 0.05, y: stage.y + stage.height * 0.05 }, stage.width * 0.3, stage.height * 0.3)
  await expect.poll(async () => (await keysOf(studio, 'scale')).at(-1)?.[1]).toBeCloseTo(3.33, 0)
  await studio.goto(60)
  // Only the red half is left in the frame.
  const [r, , b] = await studio.color(0.95, 0.9)
  expect(r! - b!).toBeGreaterThan(100)
})

test('a transition is chosen, seen on the timeline and rendered', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  const box = await studio.clipBox(1)
  await page.mouse.click(box.x + 60, box.y + 30)
  await page.getByRole('combobox', { name: 'Kind' }).selectOption('dip')
  await expect(page.getByRole('button', { name: 'Transition: Dip to colour' })).toBeVisible()
  await studio.goto(300)
  expect((await studio.color(0.2, 0.9)).reduce((a, b) => a + b)).toBeLessThan(40)
  await page.getByRole('combobox', { name: 'Kind' }).selectOption('')
  await expect(page.locator('.change')).toHaveCount(0)
})

test('speed, colour and a camera over everything', async ({ studio }) => {
  studio.prepare()
  await studio.open()
  const { page } = studio
  const box = await studio.clipBox(0)
  await page.mouse.click(box.x + 60, box.y + 30)
  await page.getByRole('button', { name: 'Speed', exact: true }).click()
  await page.getByRole('button', { name: '2×' }).click()
  await expect.poll(studio.clips).toContainEqual(['V1', 0, 150, 0])
  expect(await studio.clips()).toContainEqual(['V1', 150, 240, 0])
  await studio.goto(10)
  await page.keyboard.press('v')
  await expect(page.locator('.clip.camera')).toHaveCount(1)
  await page.getByRole('button', { name: 'Colour', exact: true }).click()
  const slider = page.getByRole('slider', { name: 'Saturation' })
  await slider.focus()
  await slider.press('Home')
  await expect.poll(async () => { const [r, g, b] = await studio.color(0.2, 0.9); return Math.max(r!, g!, b!) - Math.min(r!, g!, b!) }).toBeLessThan(12)
})

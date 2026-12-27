// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { MEDIA, expect, test } from './studio.ts'

test('the first start asks for one folder, everything lands in it, and it can move', async ({ studio }) => {
  const base = studio.unsettled()
  await studio.open(null)
  const { page } = studio
  await expect(page.getByText('Where should everything be kept?')).toBeVisible()
  await expect(page.getByRole('button', { name: 'New project' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Change' }).click()
  await page.getByRole('textbox').fill(join(base, 'One'))
  await page.getByRole('button', { name: 'Choose' }).click()
  await page.getByRole('button', { name: 'Use this folder' }).click()
  await page.getByRole('button', { name: 'New project' }).click()
  await page.getByRole('textbox', { name: 'Title' }).fill('Wakacje')
  await page.getByRole('button', { name: 'Create' }).click()
  await page.getByRole('button', { name: 'Import media' }).click()
  await page.getByRole('textbox').last().fill(join(MEDIA, 'red.mp4'))
  await page.getByRole('button', { name: 'Choose' }).click()
  await page.locator('.media-item').dblclick()
  await expect.poll(studio.clips).toContainEqual(['V1', 0, 300, 0])
  expect(existsSync(join(base, 'One/Projects/Wakacje/project.json'))).toBe(true)
  expect(readdirSync(base).sort()).toEqual(['One', 'location.txt'])

  await page.keyboard.press('ControlOrMeta+,')
  const dialog = page.getByRole('dialog', { name: 'Settings' })
  await dialog.getByRole('combobox', { name: 'Language' }).selectOption('pl')
  await page.getByRole('dialog').getByRole('button', { name: 'Zmień' }).click()
  await page.getByRole('textbox').last().fill(join(base, 'Two'))
  await page.getByRole('button', { name: 'Wybierz' }).click()
  await page.getByRole('button', { name: 'Użyj tego folderu' }).click()
  await expect(page.locator('.toast')).toContainText('Wszystko jest już w nowym folderze')
  await page.getByRole('button', { name: 'Gotowe' }).click()
  // The open project came along and goes on working. Nothing is left behind.
  await expect.poll(studio.clips).toContainEqual(['V1', 0, 300, 0])
  expect(await studio.state((e) => e.client.shared.value.dir)).toBe(join(base, 'Two/Projects/Wakacje'))
  expect(readdirSync(base).sort()).toEqual(['Two', 'location.txt'])
  expect(readFileSync(join(base, 'location.txt'), 'utf8').trim()).toBe(join(base, 'Two'))
  expect(JSON.parse(readFileSync(join(base, 'Two/Settings/settings.json'), 'utf8')).ui.lang).toBe('pl')
  await page.reload()
  await expect(page.getByRole('tab', { name: 'Materiały' })).toBeVisible()
})

test('an export in another shape, size, rate and format', async ({ studio }) => {
  studio.prepare(['red.mp4'])
  await studio.open()
  const { page } = studio
  await studio.goto(0)
  await page.keyboard.press('i')
  await studio.goto(14)
  await page.keyboard.press('o')
  await page.keyboard.press('ControlOrMeta+e')
  await page.getByRole('combobox', { name: 'Shape' }).selectOption('9:16')
  await page.getByRole('combobox', { name: 'Resolution' }).selectOption('1080')
  await page.getByRole('combobox', { name: 'Frames per second' }).selectOption('60')
  await page.getByRole('combobox', { name: 'Format of the file' }).selectOption('hevc')
  await expect(page.getByRole('status').filter({ hasText: 'free on the disk' })).toContainText('1080×1920 · 60 fps')
  await page.getByRole('dialog').getByRole('button', { name: 'Export' }).click()
  await expect(page.locator('.export.done')).toContainText('1080×1920 · 60 fps · HEVC · 0.5 s', { timeout: 45_000 })
})

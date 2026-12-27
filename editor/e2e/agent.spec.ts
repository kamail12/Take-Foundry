// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { expect, test } from './studio.ts'

test('an assistant takes an empty window to a playing film', async ({ studio }) => {
  await studio.open(null)
  const { page } = studio
  await expect(page.getByRole('button', { name: 'New project' }).first()).toBeVisible()
  const agent = await studio.agent()
  // The window speaks the language an assistant sets, with and without a project.
  await agent.tool('settings_set', { ui: { lang: 'pl' } })
  await expect(page.getByRole('button', { name: 'Nowy projekt' }).first()).toBeVisible()
  expect((await agent.tool('project_list')).projects).toEqual([])
  const made = await agent.tool('project_create', { title: 'From nothing', width: 1280, height: 720 })
  await expect.poll(() => studio.state((e) => e.project?.title)).toBe('From nothing')
  await agent.tool('edit_batch', {
    expectedRevision: made.revision,
    ops: [{ type: 'solid.add', solid: { color: '#c21414' }, start: '0f', duration: '90f', as: 'red' }, { type: 'text.add', text: 'Hello', start: '0f', duration: '90f' }, { type: 'clip.animate', clipIds: ['$red'], preset: 'zoomIn' }],
  })
  await expect.poll(async () => (await studio.clips()).length).toBe(2)
  await agent.tool('settings_set', { ui: { lang: 'en' } })
  await expect(page.getByRole('button', { name: 'Export', exact: true })).toBeVisible()
  await agent.tool('show', { at: '30f', play: true })
  await expect(page.getByRole('button', { name: 'Pause' })).toBeVisible()
  await expect.poll(studio.frame).toBeGreaterThan(40)
  await page.keyboard.press('Space')

  // Another project opens in the same window, and the first one was kept.
  await agent.tool('project_create', { title: 'Second' })
  await expect.poll(() => studio.state((e) => e.project?.title)).toBe('Second')
  await agent.tool('project_open', { project: 'From nothing' })
  // Pointing works at once, also while the window is still loading the project.
  await agent.tool('show', { at: '45f' })
  await expect.poll(async () => (await studio.clips()).length).toBe(2)
  await expect.poll(studio.frame).toBe(45)
})

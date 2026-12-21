import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { chromium } from 'playwright'
import { Studio, type Job } from '../server/studio.ts'
import { listen } from '../server/http.ts'
import { newProject } from '../server/project.ts'
import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js'
import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js'

test('timeline note is pinned on pause, reloads and reaches MCP. Only reviewed versions enter export', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'ui-'))
  const film = newProject()
  film.shots.forEach((s) => (s.duration = 1))
  const studio = new Studio(dir, film)
  const { server, url, port } = await listen(studio, 0)
  const browser = await chromium.launch()
  const page = await browser.newPage()
  const client = new Client({ name: 'ui', version: '1' })
  t.after(async () => {
    await client.close()
    await browser.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: ['server/mcp.ts'],
      env: { STUDIO_PORT: String(port) },
    })
  )
  const call = async (name: string, args = {}) =>
    CallToolResultSchema.parse(await client.callTool({ name, arguments: args }))
  page.setDefaultTimeout(5000)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await page.goto(url)
  await button('Renderuj podgląd').waitFor()
  for (const s of film.shots) studio.preview(s.id)
  while (studio.jobs.some((j) => ['running', 'queued'].includes(j.status))) await wait(100)
  assert.ok(studio.jobs.every((j) => j.status === 'done'))
  await page.reload()
  await page.locator('video').waitFor()
  await button('Powiększ oś czasu').click()
  const wave = page.locator('.waveform').nth(1)
  await page.waitForFunction(() => document.querySelectorAll('.waveform path').length === 3)
  assert.ok((await wave.locator('path').getAttribute('d'))!.length > 1000)
  const strip = page.locator('.filmstrip canvas').nth(1)
  await strip.waitFor()
  const colors = await strip.evaluate((el: HTMLCanvasElement) => {
    const pixels = el.getContext('2d')!.getImageData(0, 0, el.width, el.height)
    return new Set(new Uint32Array(pixels.data.buffer)).size
  })
  assert.ok(colors > 100)
  await button('Dopasuj cały film').click()
  await page.getByRole('slider', { name: 'Pozycja filmu' }).press('Home')
  await page.getByRole('slider', { name: 'Pozycja filmu' }).press('ArrowRight')
  await button('Dodaj adnotację').click()
  await page.getByRole('textbox').fill('Wcześniejszy rozbryzg, bo fala jest już blisko')
  await button('Następna klatka').click()
  await button('Zapisz adnotację').click()
  await page.getByText('Wcześniejszy rozbryzg', { exact: false }).first().waitFor()
  await page.reload()
  const data = (await call('list_shots')).structuredContent!
  assert.equal((data.notes as { frame: number }[])[0].frame, 1)
  await button('Adnotacja 1').click()
  await button('Wybierz v1 do eksportu').click()
  for (const title of ['Boczna fala', 'Przejście']) {
    await button('Wybierz ' + title).click()
    await button('Wybierz v1 do eksportu').click()
  }
  await page.getByText('3 z 3').first().waitFor()
  assert.ok((await call('queue_preview', { shotId: 'wave', transitionFrames: 8 })).isError)
  assert.ok((await call('queue_preview', { transitionFrames: 400 })).isError)
  const request = await call('queue_preview', { transitionFrames: 10 })
  assert.equal(request.isError, undefined, JSON.stringify(request.content))
  const rough = studio.job(String(request.structuredContent?.id))
  assert.equal(rough.transitionFrames, 10)
  while (['running', 'queued'].includes(rough.status)) await wait(100)
  await page.getByText('Montaż 1', { exact: true }).waitFor()
  await button('Wycisz muzykę').click()
  await button('Włącz muzykę').waitFor()
  assert.equal(((await call('get_audio')).structuredContent as any).mix.music.muted, true)
  await call('update_audio', { effects: { volume: 0.35 } })
  await page.waitForFunction(() =>
    Array.from(document.querySelectorAll('audio')).some((a) => a.volume === 0.35)
  )
  await button('Odtwórz').click()
  await page.waitForFunction(() =>
    Array.from(document.querySelectorAll('audio')).some((a) => !a.paused && a.currentTime > 0.1)
  )
  await button('Pauza').click()
  assert.ok(await page.locator('video').evaluate((el: HTMLVideoElement) => el.muted))
  await call('update_shot', { shotId: 'wave', roll: 24 })
  await page.getByText('Wybór własny', { exact: true }).waitFor()
  assert.ok((await call('show_in_studio', { shotId: 'wave', localFrame: 24 })).isError)
  assert.ok((await call('show_in_studio', { shotId: 'wave', approve: true })).isError)
  const cue = await call('show_in_studio', { shotId: 'wave', version: 1, localFrame: 7, panel: 'queue' })
  assert.equal(cue.structuredContent?.frame, 31)
  await page.getByRole('dialog').waitFor()
  await button('Zamknij').click()
  assert.equal(await page.getByRole('slider', { name: 'Pozycja filmu' }).inputValue(), '31')
  const job = (await call('queue_export')).structuredContent as Job
  assert.deepEqual(
    job.selection.map((s) => s.version),
    [1, 1, 1]
  )
  while (['running', 'queued'].includes(studio.job(job.id).status)) await wait(100)
  assert.equal(studio.job(job.id).status, 'done')
})

test('M pins the current frame even when a transport button has focus', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'shortcut-'))
  const { server, url } = await listen(new Studio(dir), 0)
  const browser = await chromium.launch()
  t.after(async () => {
    await browser.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  const page = await browser.newPage()
  await page.goto(url)
  await page.getByRole('button', { name: 'Następna klatka' }).click()
  await page.keyboard.press('m')
  assert.equal(await page.getByRole('textbox').evaluate((e) => e === document.activeElement), true)
  await page.getByRole('textbox').fill('Później')
  await page.getByRole('button', { name: 'Wybierz Przejście' }).click()
  assert.match(await page.locator('.composer').innerText(), /Boczna fala/)
})

test('studio uses local fonts and artwork, flat panels and an unobstructed aligned preview', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'appearance-'))
  const { server, url } = await listen(new Studio(dir), 0)
  const browser = await chromium.launch()
  t.after(async () => {
    await browser.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  const page = await browser.newPage()
  const external: string[] = []
  page.on('request', (request) => {
    if (new URL(request.url()).origin !== url) external.push(request.url())
  })
  await page.goto(url)
  await page.getByText('Sceny i ujęcia').waitFor()
  const style = await page.evaluate(async () => {
    await document.fonts.ready
    const logo = document.querySelector<HTMLImageElement>('header img')
    return {
      gradients: Array.from(document.querySelectorAll('*'))
        .filter((e) => getComputedStyle(e).backgroundImage.includes('gradient'))
        .map((e) => e.tagName),
      brand: logo?.naturalWidth ?? 0,
      fonts: Array.from(document.fonts)
        .filter((f) => f.status === 'loaded')
        .map((f) => f.family.replace(/["']/g, '')),
      overlays: document.querySelectorAll('.screen button,.screen .overlay').length,
    }
  })
  assert.deepEqual(style.gradients, [])
  assert.ok(style.brand > 0)
  assert.ok(style.fonts.includes('IBM Plex Sans') && style.fonts.includes('Barlow Condensed'))
  assert.equal(style.overlays, 0)
  assert.deepEqual(external, [])
  for (const [width, height] of [
    [1440, 900],
    [1280, 800],
    [1100, 768],
    [1366, 720],
    [1600, 760],
    [1051, 720],
    [820, 1060],
    [390, 844],
    [320, 640],
  ]) {
    await page.setViewportSize({ width, height })
    const [left, right] = await page
      .locator('aside')
      .evaluateAll((nodes) => nodes.map((e) => e.getBoundingClientRect().toJSON()))
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width)
    const preview = await page.locator('.screen').boundingBox()
    assert.ok(
      preview && Math.abs(preview.x + preview.width / 2 - width / 2) < 1,
      'player centered under project title'
    )
    if (width <= 1050) {
      const timeline = await page.locator('footer').boundingBox()
      assert.ok(
        timeline && timeline.y + timeline.height <= right.top,
        'timeline follows the player before the inspector'
      )
    }
    if (width > 1050) {
      assert.equal(left.top, right.top)
      assert.equal(left.bottom, right.bottom)
      assert.equal(await page.locator('.shots').evaluate((e) => e.scrollHeight - e.clientHeight), 0)
      assert.ok(Math.abs(left.left - (width - right.right)) < 1)
    }
  }
})

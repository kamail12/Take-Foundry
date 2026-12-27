// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Plays a project in a headless WebKit window and counts drawn and skipped frames, start delay and memory.
// Usage: node bench/playback.mjs BIN PROJECT UI [FROM_FRAME] [SECONDS] [--load[=processor|graphics]]
import { spawn, execFileSync } from 'node:child_process'
import { createInterface } from 'node:readline'
import { dirname } from 'node:path'
import { webkit } from '@playwright/test'
import { kindOf, load } from './load.mjs'

const [, , bin, project, ui, from = '0', seconds = '15'] = process.argv.filter((a) => !a.startsWith('--'))
const busyWith = kindOf(process.argv)
const calm = busyWith ? await load(bin, dirname(project), busyWith) : null
const server = spawn(bin, ['serve', project, '--ui', ui], { stdio: ['ignore', 'pipe', 'inherit'] })
const url = await new Promise((done) => createInterface({ input: server.stdout }).once('line', done))
const rss = () => {
  const rows = execFileSync('ps', ['-axo', 'pid=,ppid=,rss=']).toString().trim().split('\n').map((l) => l.trim().split(/ +/).map(Number))
  const own = rows.find(([p]) => p === server.pid)?.[2] ?? 0
  const kids = rows.filter(([, p]) => p === server.pid)
  return [own, kids.reduce((n, k) => n + k[2], 0), kids.length]
}
const browser = await webkit.launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
const opened = performance.now()
await page.goto(url)
await page.waitForFunction(() => {
  const c = document.querySelector('.picture canvas')
  return c?.width > 0 && c.getContext('2d').getImageData(c.width >> 1, c.height >> 1, 1, 1).data[3] > 0
})
const firstPicture = Math.round(performance.now() - opened)
await page.evaluate((f) => { const t = window.takefoundry; t.seek(f * (705600000 / 60)) }, Number(from))
await page.waitForTimeout(800)
const played = performance.now()
await page.keyboard.press('Space')
await page.waitForFunction(() => window.takefoundry.playback.stats.drawn > 0)
const start = Math.round(performance.now() - played)
let peak = [0, 0, 0]
for (let i = 0; i < Number(seconds) * 2; i++) {
  await page.waitForTimeout(500)
  peak = rss().map((v, k) => Math.max(v, peak[k]))
}
const stats = await page.evaluate(() => ({ ...window.takefoundry.playback.stats, now: performance.now() }))
await page.keyboard.press('Space')
const wall = (stats.now - stats.started) / 1000
console.log(JSON.stringify({ firstPictureMs: firstPicture, playStartMs: start, seconds: +wall.toFixed(1), drawn: stats.drawn, skipped: stats.skipped, drawnPerSecond: +(stats.drawn / wall).toFixed(1), engineMB: peak[0] >> 10 }))
await browser.close()
server.kill()
await calm?.()
process.exit(0)

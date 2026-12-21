import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { newProject } from '../server/project.ts'

test('the local Three renderer writes repeatable, distinct wave frames by index', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'wave-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const { three } = await import('../server/renderer.ts')
  const film = newProject(),
    shot = film.shots[1]
  const seen: Buffer[] = []
  await three.render(
    { shotId: shot.id, settings: shot.versions[0], fps: film.fps, indices: [48, 0, 48], dir },
    new AbortController().signal,
    (file) => seen.push(readFileSync(file))
  )
  assert.equal(seen.length, 3)
  assert.ok(seen[0].length > 15000)
  assert.notDeepEqual(seen[0], seen[1])
  assert.deepEqual(seen[0], seen[2])
})

test('the approaching ship adds a blue hull to the wave preview only when requested', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'escort-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const { three } = await import('../server/renderer.ts')
  const { execFileSync } = await import('node:child_process')
  const counts: number[] = []
  for (const [shotId, frame, escort] of [
    ['wave', 180, false],
    ['wave', 180, true],
    ['exit', 59, true],
    ['pier', 119, true],
  ] as const) {
    const settings = {
      ...newProject().shots[1].versions[0],
      camera: 'cut' as const,
      escort,
      duration: 10,
      convoy: shotId !== 'wave',
    }
    await three.render(
      { dir, shotId, indices: [frame], settings, fps: 24 },
      new AbortController().signal,
      (file) => {
        const rgb = execFileSync(
          'ffmpeg',
          ['-v', 'error', '-i', file, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'],
          { maxBuffer: 2e6 }
        )
        let blue = 0
        for (let i = 0; i < rgb.length; i += 3)
          if (rgb[i + 2] > 150 && rgb[i] < 70 && rgb[i + 2] - rgb[i + 1] > 55) blue++
        counts.push(blue)
      }
    )
  }
  assert.ok(counts[2] > 300 && counts[3] > 300, JSON.stringify(counts))
  assert.ok(counts[1] > counts[0] + 1200, JSON.stringify(counts))
})

test('farewell camera sees moving crew and both uniforms throughout the dialogue', async (t) => {
  const { three } = await import('../server/renderer.ts')
  const { execFileSync } = await import('node:child_process')
  const dir = mkdtempSync(join(tmpdir(), 'crew-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const settings = { ...newProject().shots[1].versions[0], convoy: true }
  const pixels: number[][] = []
  await three.render(
    { dir, shotId: 'farewell', indices: [0, 95, 150], fps: 24, settings },
    new AbortController().signal,
    (file) => {
      const rgb = execFileSync('ffmpeg', [
        '-v',
        'error',
        '-i',
        file,
        '-vf',
        'crop=600:320:180:110',
        '-pix_fmt',
        'rgb24',
        '-f',
        'rawvideo',
        '-',
      ])
      let red = 0,
        blue = 0
      for (let i = 0; i < rgb.length; i += 3) {
        if ((i / 3) % 600 < 270 && rgb[i] > 160 && rgb[i + 1] < 105 && rgb[i + 2] < 85) red++
        if ((i / 3) % 600 > 330 && rgb[i] < 80 && rgb[i + 2] > 150 && rgb[i + 2] - rgb[i + 1] > 60) blue++
      }
      pixels.push([red, blue])
    }
  )
  assert.ok(
    pixels.slice(1).every(([r, b]) => r > 1800 && b > 1800),
    JSON.stringify(pixels)
  )
  assert.notDeepEqual(pixels[1], pixels[2])
})

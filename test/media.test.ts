import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { execFileSync } from 'node:child_process'
import { newProject } from '../server/project.ts'

test('preview and assembly retain exact frame count, review images and synced stereo', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'sea-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const { preview, assemble } = await import('../server/media.ts')
  const film = newProject(),
    shot = film.shots[1],
    signal = new AbortController().signal
  shot.duration = 0.5
  const clip = await preview(dir, film, shot, 1, signal, () => {})
  assert.equal(clip.frames.length, 5)
  assert.equal(clip.frames.at(-1)?.index, 11)
  assert.ok(statSync(join(dir, clip.frames[0].file)).size > 5000)
  assert.ok(Math.max(...clip.peaks) > 0.03)
  const progress: number[] = []
  const file = await assemble(dir, [clip, clip], 'workprint', signal, (percent: number) =>
    progress.push(percent)
  )
  assert.ok(progress.some((p) => p > 0 && p < 100))
  const { streams } = JSON.parse(
    execFileSync('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', join(dir, file)], {
      encoding: 'utf8',
    })
  )
  assert.deepEqual(
    [streams[0].width, streams[0].height, streams[0].nb_frames, streams[1].channels, +streams[1].duration],
    [960, 540, '24', 2, 1]
  )
})

test('extended wave carries the musical lead-in to the original exit cut', async () => {
  const { soundtrack } = await import('../film/sound.ts')
  const track = soundtrack(3, 10, 16)
  const at = track.peaks.slice(9.55 * 30)
  assert.ok(Math.max(...at) > 0.13, JSON.stringify(at))
})

test('the score clock follows the selected duration of upstream shots', async () => {
  const { audioTiming } = await import('../server/media.ts')
  const { revise } = await import('../server/project.ts')
  const p = newProject()
  revise(p, 'wave', { duration: 10 })
  assert.deepEqual(audioTiming(p, p.shots[2], 1), { start: 13, duration: 3, total: 16 })
  assert.deepEqual(audioTiming(p, p.shots[1], 1), { start: 3, duration: 4, total: 10 })
})

test('dissolves straddle every edit without moving picture or audio, even after remix and export', async (t) => {
  const { Studio } = await import('../server/studio.ts')
  const { setTimeout: wait } = await import('node:timers/promises')
  const dir = mkdtempSync(join(tmpdir(), 'dissolve-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const studio = new Studio(dir)
  for (const [i, shot] of studio.project.shots.entries()) {
    const video = shot.id + '.mp4'
    shot.duration = 0.5
    execFileSync('ffmpeg', [
      '-v',
      'error',
      '-f',
      'lavfi',
      '-i',
      'color=c=' + (i === 1 ? 'white' : 'black') + ':s=64x64:r=24:d=0.5',
      '-c:v',
      'libx264',
      join(studio.dir, video),
    ])
    shot.versions[0].clip = { video, audio: '', peaks: [], frames: [{ file: '', index: 11 }] }
    studio.approve(shot.id, 1)
  }
  const note = studio.note('exit', 1, 0, 'At the cut')
  const finish = async (job: import('../server/studio.ts').Job) => {
    while (['running', 'queued'].includes(job.status)) await wait(50)
    assert.equal(job.status, 'done', job.error)
    return join(studio.dir, job.files[0])
  }
  const draft = await finish(studio.assemble('draft', 8))
  const gray = (file: string) =>
    execFileSync('ffmpeg', [
      '-v',
      'error',
      '-i',
      file,
      '-vf',
      'scale=1:1',
      '-pix_fmt',
      'gray',
      '-f',
      'rawvideo',
      '-',
    ])
  const pixels = gray(draft)
  assert.equal(pixels.length, 36)
  for (const cut of [12, 24]) {
    assert.ok(Math.abs(pixels[cut] - 128) < 6, pixels.toString('hex'))
    for (let i = cut - 3; i <= cut + 4; i++) {
      const delta = (pixels[i] - pixels[i - 1]) * (cut === 12 ? 1 : -1)
      assert.ok(delta > 0 && delta < 55, pixels.toString('hex'))
    }
  }
  assert.equal(note.frame, 24)
  const timing = JSON.parse(
    execFileSync(
      'ffprobe',
      ['-v', 'error', '-show_entries', 'stream=duration,start_time', '-of', 'json', draft],
      { encoding: 'utf8' }
    )
  )
  assert.deepEqual(
    timing.streams.map((s: { duration: string; start_time: string }) => [+s.start_time, +s.duration]),
    [
      [0, 1.5],
      [0, 1.5],
    ]
  )
  const saved = new Studio(dir)
  const remix = saved.updateAudio({ music: { volume: 0.3 } }, true)
  const remixed = await finish(remix.job!)
  const picture = (file: string) =>
    execFileSync('ffmpeg', ['-v', 'error', '-i', file, '-map', '0:v', '-c', 'copy', '-f', 'h264', '-'])
  assert.deepEqual(picture(remixed), picture(draft))
  assert.deepEqual(gray(await finish(saved.assemble('export'))), pixels)
  const hard = gray(await finish(saved.assemble('draft', 0)))
  assert.ok(hard[11] < 5 && hard[12] > 250)
})

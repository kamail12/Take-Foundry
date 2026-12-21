import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, existsSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { tmpdir, homedir } from 'node:os'
import { execFileSync } from 'node:child_process'
import { setTimeout as wait } from 'node:timers/promises'
import { Studio, type Job } from '../server/studio.ts'
import { dispatch } from '../server/tools.ts'
import { newProject } from '../server/project.ts'

async function finish(job: Job) {
  while (['queued', 'running'].includes(job.status)) await wait(60)
  assert.equal(job.status, 'done', job.error)
  return job
}

function samples(file: string) {
  return execFileSync(
    'ffmpeg',
    ['-v', 'error', '-i', file, '-map', '0:a:0', '-ac', '1', '-ar', '48000', '-f', 's16le', '-'],
    { maxBuffer: 5000000 }
  )
}

test('remix snapshots independent stems, reuses picture and never changes shot approval', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'mix-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const p = newProject()
  p.shots = [p.shots[0]]
  p.shots[0].duration = 0.5
  const studio = new Studio(dir, p)
  const call = (args: unknown) => dispatch(studio, 'update_audio', args) as any
  const info = dispatch(studio, 'get_audio', {}) as any
  assert.equal(info.mix.music.muted, false)
  for (const bad of [
    {},
    { music: { source: '../file' } },
    { blue: { text: '[[exec]]' } },
    { red: { voice: '--help' } },
    { effects: { volume: 5 } },
    { music: { path: '/tmp/x' } },
  ])
    assert.throws(() => call(bad))
  await finish(studio.preview('approach'))
  studio.approve('approach', 1)
  const before = structuredClone(p.shots)
  const draft = await finish(studio.assemble('draft'))
  const audio = (job: Job, track: string) =>
    samples(join(studio.dir, job.files.find((f) => f.endsWith('-' + track + '.wav'))!))
  const timing = JSON.parse(
    execFileSync(
      'ffprobe',
      [
        '-v',
        'error',
        '-show_entries',
        'stream=start_time:format=duration',
        '-of',
        'json',
        join(studio.dir, draft.files[0]),
      ],
      { encoding: 'utf8' }
    )
  )
  assert.equal(+timing.format.duration, 0.5)
  assert.ok(timing.streams.every((stream: { start_time: string }) => Number(stream.start_time) === 0))
  const oldMusic = audio(draft, 'music')
  assert.equal(oldMusic.length, 48000)
  assert.ok(oldMusic.some(Boolean))
  const oldEffects = audio(draft, 'effects')
  assert.notDeepEqual(oldMusic, oldEffects)
  const changed = call({ music: { source: 'bells', muted: true }, effects: { volume: 0.4 }, render: true })
  call({ effects: { muted: true } })
  const next = await finish(studio.job(changed.job.id))
  assert.notDeepEqual(audio(next, 'music'), oldMusic)
  assert.deepEqual(audio(next, 'effects'), oldEffects)
  const stat = (j: Job) => statSync(join(studio.dir, j.files.find((f) => f.endsWith('-effects.wav'))!))
  assert.equal(stat(draft).ino, stat(next).ino, 'unchanged effect stem reused on disk')
  assert.ok(samples(join(studio.dir, next.files[0])).some(Boolean))
  const exported = await finish(studio.assemble('export'))
  assert.ok(!samples(join(studio.dir, exported.files[0])).some(Boolean))
  const picture = (job: Job) =>
    execFileSync('ffmpeg', [
      '-v',
      'error',
      '-i',
      join(studio.dir, job.files[0]),
      '-map',
      '0:v',
      '-c',
      'copy',
      '-f',
      'h264',
      '-',
    ])
  assert.deepEqual(picture(next), picture(draft))
  assert.deepEqual(p.shots, before)
  assert.equal((dispatch(new Studio(dir), 'get_audio', {}) as any).mix.effects.volume, 0.4)
})

test(
  'farewell places two Polish lines on separate time-aligned files and narration stays independent',
  { skip: !existsSync(process.env.SUPERTONIC_CACHE_DIR ?? join(homedir(), '.cache/supertonic3')) },
  async (t) => {
    const dir = mkdtempSync(join(tmpdir(), 'speech-'))
    t.after(() => rmSync(dir, { recursive: true, force: true }))
    const studio = new Studio(dir)
    const append = (shotId: string) => dispatch(studio, 'update_shot', { shotId, append: true })
    assert.throws(() => append('farewell'))
    append('pier')
    append('farewell')
    assert.throws(() => append('farewell'))
    const { buildAudio } = await import('../server/audio.ts')
    const { mix } = dispatch(studio, 'update_audio', { narration: { text: 'Na morzu.', start: 0.25 } }) as any
    const result = await buildAudio(
      dir,
      'voices',
      mix,
      10,
      { farewell: 2, red: 4.7, blue: 7.55 },
      new AbortController().signal
    )
    const read = (file: string) => samples(join(dir, file))
    const red = read(result.tracks.red!),
      blue = read(result.tracks.blue!)
    assert.equal(red.length, 960000)
    assert.equal(blue.length, red.length)
    assert.ok(!red.subarray(0, 451200).some(Boolean))
    assert.ok(red.subarray(480000, 700000).some(Boolean))
    assert.ok(!blue.subarray(0, 724800).some(Boolean))
    assert.ok(blue.subarray(700000).some(Boolean))
    const narration = read(result.tracks.narration!)
    assert.ok(narration.subarray(24000, 192000).some(Boolean))
    assert.ok(!narration.subarray(480000).some(Boolean))
  }
)

test('wave sound and speech starts follow the selected camera takes, including older versions', async (t) => {
  const { audioCues } = await import('../server/media.ts')
  const { appendPier, appendFarewell, revise } = await import('../server/project.ts')
  const { pose } = await import('../film/motion.ts')
  const { buildAudio } = await import('../server/audio.ts')
  const dir = mkdtempSync(join(tmpdir(), 'sync-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const p = newProject()
  appendPier(p)
  appendFarewell(p)
  revise(p, 'approach', { duration: 6 })
  const wave = revise(p, 'wave', { duration: 6 })
  const farewell = revise(p, 'farewell', { duration: 12 })
  const selection = p.shots.map((s) => ({ shotId: s.id, version: s.versions.length }))
  revise(p, 'wave', { duration: 12 })
  const cues = audioCues(p, selection)
  const moment = (id: string, t: number, v: typeof wave) => pose(id, t * 24, 24, v).t
  assert.ok(Math.abs(moment('wave', cues.impact! - 6, wave) - 4.9) < 1e-6)
  assert.equal(cues.farewell, 20)
  assert.ok(Math.abs(moment('farewell', cues.red! - 20, farewell) - 23.7) < 1e-6)
  assert.ok(Math.abs(moment('farewell', cues.blue! - 20, farewell) - 26.55) < 1e-6)
  const result = await buildAudio(dir, 'sync', p.mix, 12, cues, new AbortController().signal)
  const effects = samples(join(dir, result.tracks.effects!))
  function energy(s: number) {
    let sum = 0
    for (let i = Math.floor(s * 48000); i < Math.floor(s * 48000) + 4800; i++)
      sum += effects.readInt16LE(i * 2) ** 2
    return sum
  }
  assert.ok(energy(cues.impact!) > 2 * energy(4.9))
})

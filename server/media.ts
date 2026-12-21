import { createInterface } from 'node:readline'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { join } from 'node:path'
import { mkdir, rm, writeFile, copyFile } from 'node:fs/promises'
import { cueTime } from '../film/timing.ts'
import type { AudioCues } from '../film/sound.ts'
import { buildAudio } from './audio.ts'
import { durationOf, versionOf, type Project, type Shot, type Clip } from './project.ts'
import { three, type Renderer } from './renderer.ts'

const run = promisify(execFile)
const audioEncode = ['-c:a', 'aac', '-b:a', '192k', '-movflags', '+faststart']
const encode = ['-c:v', 'libx264', '-preset', 'veryfast', '-crf', '16', '-pix_fmt', 'yuv420p', ...audioEncode]
function ffmpeg(dir: string, signal: AbortSignal, args: string[]) {
  return run('ffmpeg', ['-v', 'error', '-y', ...args], { cwd: dir, signal })
}
export function audioTiming(p: Project, s: Shot, n: number) {
  const lengths = p.shots.map((shot) => durationOf(shot, shot === s ? n : undefined))
  const index = p.shots.indexOf(s)
  const sum = (a: number, b: number) => a + b
  return {
    start: lengths.slice(0, index).reduce(sum, 0),
    duration: lengths[index],
    total: lengths.reduce(sum, 0),
  }
}
export function audioCues(p: Project, selection: { shotId: string; version: number }[]): AudioCues {
  const cues: AudioCues = {}
  let start = 0
  for (const shot of p.shots) {
    const n = selection.find((r) => r.shotId === shot.id)?.version
    const duration = durationOf(shot, n)
    const continuous = versionOf(shot, n).camera === 'continuous'
    const at = (offset: number) => start + (continuous ? cueTime(shot.id, duration, offset) : offset)
    if (shot.id === 'wave') cues.impact = at(1.9)
    if (shot.id === 'farewell') {
      cues.farewell = start
      cues.red = at(2.7)
      cues.blue = at(5.55)
    }
    start += duration
  }
  return cues
}

export async function preview(
  dir: string,
  p: Project,
  s: Shot,
  n: number,
  signal: AbortSignal,
  report: (progress: number) => void,
  renderer: Renderer = three
): Promise<Clip> {
  const stem = s.id + '-v' + n,
    work = join(dir, stem)
  const { start, duration, total } = audioTiming(p, s, n)
  const indices = Array.from({ length: p.fps * duration }, (_, i) => i)
  const video = stem + '.mp4'
  await mkdir(work, { recursive: true })
  try {
    let done = 0
    await renderer.render(
      { dir: work, shotId: s.id, settings: { ...versionOf(s, n), duration }, indices, fps: p.fps },
      signal,
      () => report(Math.floor((++done * 90) / indices.length))
    )
    const frames = []
    for (let i = 0; i < 5; i++) {
      const index = Math.min(indices.length - 1, Math.floor((indices.length * i) / 4))
      const file = stem + '-' + index + '.jpg'
      await copyFile(join(work, index + '.jpg'), join(dir, file))
      frames.push({ index, file })
    }
    const { audio, tracks, peaks } = await buildAudio(
      dir,
      stem,
      p.mix,
      duration,
      audioCues(p, [{ shotId: s.id, version: n }]),
      signal,
      start,
      total
    )
    report(95)
    await ffmpeg(dir, signal, [
      '-framerate',
      String(p.fps),
      '-i',
      stem + '/%d.jpg',
      '-i',
      audio,
      ...encode,
      video,
    ])
    return { video, audio, tracks, frames, peaks }
  } finally {
    await rm(work, { recursive: true, force: true })
  }
}
type Transition = { fps: number; frames: number; picture?: string }

// Extend each side of a cut by half the dissolve, then overlap the extensions.
// The original edit point, downstream frame numbers and audio remain fixed.
function dissolveGraph(lengths: number[], half: number, fps: number) {
  const filters = lengths.map((_, i) => {
    const before = i === 0 ? 0 : half
    const after = i === lengths.length - 1 ? 0 : half
    return `[${i}:v]fps=${fps},tpad=start=${before}:stop=${after}:start_mode=clone:stop_mode=clone[s${i}]`
  })
  let cut = 0
  let input = 's0'
  for (let i = 1; i < lengths.length; i++) {
    cut += lengths[i - 1]
    const output = i === lengths.length - 1 ? 'v' : 'cut' + i
    const offset = (cut - half) / fps
    filters.push(
      `[${input}][s${i}]xfade=transition=custom:expr=B+(A-B)*P*P*(3-2*P):duration=${
        (2 * half) / fps
      }:offset=${offset}[${output}]`
    )
    input = output
  }
  return filters.join(';')
}
export async function assemble(
  dir: string,
  clips: Clip[],
  stem: string,
  signal: AbortSignal,
  report: (percent: number) => void,
  mix?: string,
  transition?: Transition
) {
  const file = stem + '.mp4'
  const lengths = clips.map((c) => c.frames.at(-1)!.index + 1)
  const half = Math.floor(Math.min(transition?.frames ?? 0, ...lengths) / 2)
  const dissolve = transition && half > 0 && clips.length > 1
  if (mix && (!dissolve || transition.picture)) {
    const list = stem + '.ffconcat'
    const picture = dissolve && transition.picture
    if (!picture) await writeFile(join(dir, list), clips.map((c) => 'file ' + c.video).join('\n'))
    try {
      const input = picture ? ['-i', picture] : ['-copyts', '-f', 'concat', '-safe', '1', '-i', list]
      await ffmpeg(dir, signal, [
        ...input,
        '-i',
        mix,
        '-map',
        '0:v:0',
        '-map',
        '1:a:0',
        '-c:v',
        'copy',
        ...audioEncode,
        file,
      ])
      return file
    } finally {
      if (!picture) await rm(join(dir, list), { force: true })
    }
  }
  const total = lengths.reduce((n, frames) => n + frames, 0)
  const inputs = mix
    ? [...clips.flatMap((c) => ['-i', c.video]), '-i', mix]
    : clips.flatMap((c) => ['-i', c.video, '-i', c.audio])
  const graph =
    mix && transition
      ? dissolveGraph(lengths, half, transition.fps)
      : clips.map((_, i) => '[' + i * 2 + ':v][' + (i * 2 + 1) + ':a]').join('') +
        'concat=n=' +
        clips.length +
        ':v=1:a=1[v][a]'
  const task = ffmpeg(dir, signal, [
    '-progress',
    'pipe:1',
    '-stats_period',
    '0.1',
    ...inputs,
    '-filter_complex',
    graph,
    '-map',
    '[v]',
    '-map',
    mix ? clips.length + ':a:0' : '[a]',
    ...encode,
    file,
  ])
  createInterface({ input: task.child.stdout! }).on('line', (line) => {
    if (line.startsWith('frame=')) report(Math.min(99, Math.floor((100 * Number(line.slice(6))) / total)))
  })
  await task
  return file
}

// A row contains twelve full-aspect thumbnails. Only completed preview clips reach this adapter.
export async function thumbnailSheet(dir: string, clip: Clip) {
  const count = clip.frames.at(-1)!.index + 1
  const filter = 'scale=160:90,tile=12x' + Math.ceil(count / 12)
  const { stdout } = await run(
    'ffmpeg',
    [
      '-v',
      'error',
      '-i',
      clip.video,
      '-vf',
      filter,
      '-frames:v',
      '1',
      '-q:v',
      '3',
      '-c:v',
      'mjpeg',
      '-f',
      'image2pipe',
      'pipe:1',
    ],
    { cwd: dir, encoding: 'buffer', maxBuffer: 8 * 1024 * 1024 }
  )
  return stdout
}

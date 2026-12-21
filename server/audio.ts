import { execFile } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync } from 'node:fs'
import { mkdir, rename, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { isDeepStrictEqual, promisify } from 'node:util'
import { soundtrack, type AudioCues } from '../film/sound.ts'
import { channels, voices, type Channel, type Mix, type Tracks } from './mix.ts'

const run = promisify(execFile)
const library = resolve('audio')
export function catalog() {
  const local = existsSync(library)
    ? readdirSync(library, { withFileTypes: true })
        .filter((entry) => entry.isFile() && /^[a-z0-9][a-z0-9_-]{0,48}\.wav$/.test(entry.name))
        .map((entry) => 'local-' + entry.name.slice(0, -4))
    : []
  return {
    music: ['strings', 'bells', ...local],
    effects: ['sea', 'surf', ...local],
    speech: ['supertonic', ...local],
    voices,
  }
}
export function validateSource(id: Channel, source: string) {
  const options = catalog()
  if (!(id === 'music' || id === 'effects' ? options[id] : options.speech).includes(source))
    throw Error('Nieznane źródło audio')
}

async function speech(dir: string, line: Mix['red'], signal: AbortSignal) {
  const { text, voice, lang, speed } = line
  const hash = createHash('sha256')
    .update(JSON.stringify([text, voice, lang, speed]))
    .digest('hex')
  const cache = join(dir, '.voices')
  const file = join(cache, hash + '.wav')
  if (!existsSync(file)) {
    await mkdir(cache, { recursive: true })
    const tmp = file + '.tmp.wav'
    try {
      await run(
        'supertonic',
        [
          'tts',
          '--model',
          'supertonic-3',
          '--voice',
          voice,
          '--lang',
          lang,
          '--speed',
          String(speed),
          '-o',
          tmp,
          '--',
          text,
        ],
        {
          signal,
          timeout: 60000,
          env: { ...process.env, HF_HUB_OFFLINE: '1', HF_HUB_DISABLE_TELEMETRY: '1' },
        }
      )
      await rename(tmp, file)
    } catch (e) {
      signal.throwIfAborted()
      throw Error(
        'Supertonic 3: sprawdź lokalny model i polecenie supertonic. ' + (e as NodeJS.ErrnoException).code
      )
    } finally {
      await rm(tmp, { force: true })
    }
  }
  return file
}

// Stems are pre-fader and share the same sample zero. Only the listening mix applies mute and gain.
function sourceSettings({ volume, muted, ...settings }: Mix[Channel]) {
  return settings
}
type Prior = { tracks?: Tracks; mix?: Mix }
export async function buildAudio(
  dir: string,
  stem: string,
  mix: Mix,
  duration: number,
  cues: AudioCues,
  signal: AbortSignal,
  start = 0,
  total = duration,
  prior?: Prior
) {
  const tracks: Tracks = {}
  const work = join(dir, '.' + stem + '-mix')
  await mkdir(work, { recursive: true })
  const ff = (args: string[]) =>
    run('ffmpeg', ['-nostdin', '-v', 'error', '-y', ...args], { cwd: dir, signal })
  try {
    let generated: ReturnType<typeof soundtrack> | undefined
    for (const id of channels) {
      const { source } = mix[id]
      validateSource(id, source)
      const previous = prior?.tracks?.[id]
      if (
        previous &&
        prior?.mix &&
        !source.startsWith('local-') &&
        isDeepStrictEqual(sourceSettings(mix[id]), sourceSettings(prior.mix[id])) &&
        existsSync(join(dir, previous))
      ) {
        tracks[id] = previous
        continue
      }
      const bed = id === 'music' || id === 'effects'
      if ((id === 'red' || id === 'blue') && cues[id] === undefined) continue
      if (!bed && source === 'supertonic' && !mix[id].text) continue
      const onset = id === 'red' || id === 'blue' ? cues[id]! : id === 'narration' ? mix.narration.start : 0
      const at = onset - start
      if (at >= duration) continue
      const file = stem + '-' + id + '.wav'
      let input: string[]
      let offset = at
      if (source.startsWith('local-')) {
        input = ['-f', 'wav', '-i', join(library, source.slice(6) + '.wav')]
      } else if (bed) {
        generated ??= soundtrack(
          start,
          duration,
          total,
          mix.music.source === 'bells',
          mix.effects.source === 'surf',
          cues
        )
        const raw = join(work, id)
        await writeFile(raw, generated[id])
        input = ['-f', 's16le', '-ar', '48000', '-ac', '2', '-i', raw]
        offset = 0
      } else {
        input = ['-i', await speech(dir, mix[id], signal)]
      }
      const filters = ['aresample=48000']
      if (offset > 0) filters.push('adelay=' + Math.round(offset * 48000) + 'S:all=1')
      if (offset < 0)
        filters.push('atrim=start_sample=' + Math.round(-offset * 48000), 'asetpts=PTS-STARTPTS')
      filters.push('apad', 'atrim=end_sample=' + Math.round(duration * 48000))
      await ff([...input, '-af', filters.join(','), '-ac', '2', '-ar', '48000', file])
      tracks[id] = file
    }
    const ids = channels.filter((id) => tracks[id])
    const audio = stem + '.wav'
    const graph =
      ids
        .map((id, i) => '[' + i + ':a]volume=' + (mix[id].muted ? 0 : mix[id].volume) + '[s' + i + '];')
        .join('') +
      ids.map((_, i) => '[s' + i + ']').join('') +
      'amix=inputs=' +
      ids.length +
      ':normalize=0'
    await ff([...ids.flatMap((id) => ['-i', tracks[id]!]), '-filter_complex', graph, audio])
    return { audio, tracks, peaks: generated?.peaks ?? [] }
  } finally {
    await rm(work, { recursive: true, force: true })
  }
}

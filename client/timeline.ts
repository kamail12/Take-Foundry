import { durationOf, versionOf, type Project } from '../server/project.ts'

export function timeline(p: Project, selected: Record<string, number>) {
  let start = 0
  return p.shots.map((source, i) => {
    const shot = { ...source, duration: durationOf(source, selected[source.id]) }
    const end = start + shot.duration * p.fps
    const entry = {
      shot,
      start,
      end,
      version: versionOf(shot, selected[shot.id]),
      index: String(i + 1).padStart(2, '0'),
    }
    start = end
    return entry
  })
}
export type Sequence = ReturnType<typeof timeline>
export function locate(sequence: Sequence, frame: number) {
  return sequence.find((e) => e.end > frame) ?? sequence.at(-1)!
}
export function timecode(frame: number, fps: number) {
  return [Math.floor(frame / fps / 60), Math.floor(frame / fps) % 60, frame % fps]
    .map((x) => String(x).padStart(2, '0'))
    .join(':')
}

export function frameAt(x: number, width: number, total: number) {
  return Math.max(0, Math.min(total - 1, Math.floor((x * total) / width)))
}

export function ruler(total: number, fps: number, width: number) {
  const px = width / total
  const divisions = [8, 4, 2, 1].filter((d) => fps % d === 0).map((d) => fps / d)
  const major =
    [...divisions, 2 * fps, 5 * fps, 10 * fps, 30 * fps].find((step) => step * px >= 86) ?? 60 * fps
  const minor =
    [1, 2, 3, 4, 6, 8, 12, 24, 48, 120].find((step) => major % step === 0 && step * px >= 9) ?? major
  const ticks = []
  for (let frame = 0; frame <= total; frame += minor) {
    const stamp = timecode(frame, fps)
    const label = frame % major === 0 ? (major >= fps ? stamp.slice(0, 5) : stamp) : ''
    ticks.push({ frame, label })
  }
  return ticks
}

export function envelope(channels: Float32Array[], columns: number) {
  const step = channels[0].length / columns
  return Array.from({ length: columns }, (_, column) => {
    const from = Math.floor(column * step),
      end = Math.floor((column + 1) * step)
    let peak = 0
    for (const channel of channels) {
      for (let i = from; i < end; i++) peak = Math.max(peak, Math.abs(channel[i]))
    }
    return peak
  })
}

import { initialMix, type Mix, type Tracks } from './mix.ts'
export type Settings = {
  camera?: 'continuous' | 'cut'
  duration?: number
  escort?: boolean
  convoy?: boolean
  roll: number
  wave: number
  zoom: number
  reason: string
}
export type Clip = {
  tracks?: Tracks
  video: string
  audio: string
  frames: { file: string; index: number }[]
  peaks: number[]
}
export type Version = Settings & { number: number; clip?: Clip }
export type Shot = {
  id: string
  sceneId: string
  title: string
  plan: string
  duration: number
  versions: Version[]
  approved?: number
}
export type Note = {
  id: string
  sceneId: string
  shotId: string
  version: number
  localFrame: number
  frame: number
  seconds: number
  localSeconds: number
  text: string
}
export type Project = {
  showAllNotesOnOpen?: boolean
  transitionFrames: number
  mix: Mix
  title: string
  fps: number
  scenes: { id: string; title: string }[]
  shots: Shot[]
  notes: Note[]
}

function firstVersion(overrides: Partial<Settings> = {}): Version {
  return {
    number: 1,
    camera: 'continuous',
    roll: 12,
    wave: 1,
    zoom: 1,
    reason: 'Pierwsza wersja',
    ...overrides,
  }
}

export function newProject(): Project {
  const shot = (id: string, title: string, duration: number, plan: string): Shot => ({
    id,
    sceneId: 'crossing',
    title,
    duration,
    plan,
    versions: [firstVersion()],
  })
  return {
    transitionFrames: 0,
    mix: initialMix(),
    title: 'Między bojami',
    fps: 24,
    scenes: [{ id: 'crossing', title: 'Przeprawa' }],
    notes: [],
    shots: [
      shot('approach', 'Podejście', 3, 'Holownik obiera kurs na dwie boje.'),
      shot('wave', 'Boczna fala', 4, 'Fala uderza w burtę. Statek przechyla się i odzyskuje równowagę.'),
      shot('exit', 'Przejście', 3, 'Statek mija boje i wypływa w stronę słońca.'),
    ],
  }
}
export function appendPier(p: Project) {
  if (p.shots.some((s) => s.id === 'pier')) throw Error('Ujęcie już istnieje')
  p.scenes.push({ id: 'harbor', title: 'Przystań' })
  const version = firstVersion({ convoy: true })
  p.shots.push({
    id: 'pier',
    sceneId: 'harbor',
    title: 'Przy molo',
    plan: 'Oba holowniki zwalniają przy drewnianym molo.',
    duration: 5,
    versions: [version],
  })
  return version
}
export function appendFarewell(p: Project) {
  if (p.shots.at(-1)?.id !== 'pier') throw Error('Pożegnanie można dodać tylko po ujęciu przy molo')
  const version = firstVersion({ convoy: true, roll: 0 })
  p.shots.push({
    id: 'farewell',
    sceneId: 'harbor',
    title: 'Pożegnanie',
    duration: 8,
    plan: 'Załogi schodzą na molo i dziękują sobie za wspólny rejs.',
    versions: [version],
  })
  return version
}
export function shotById(p: Project, id: string) {
  const shot = p.shots.find((s) => s.id === id)
  if (!shot) throw Error('Nieznane ujęcie')
  return shot
}
export function versionOf(s: Shot, n?: number) {
  const v = n === undefined ? s.versions.at(-1) : s.versions.find((v) => v.number === n)
  if (!v) throw Error('Nieznana wersja')
  return v
}
export function durationOf(s: Shot, n?: number) {
  return versionOf(s, n).duration ?? s.duration
}
export function revise(p: Project, id: string, patch: Partial<Settings>) {
  const s = shotById(p, id)
  const { roll, wave, zoom, number, duration, escort, convoy, camera } = versionOf(s)
  const next = {
    roll,
    wave,
    zoom,
    duration,
    escort,
    convoy,
    camera,
    reason: 'Korekta',
    ...patch,
    number: number + 1,
  }
  delete p.showAllNotesOnOpen
  s.versions.push(next)
  return next
}
export function annotate(
  p: Project,
  id: string,
  n: number,
  localFrame: number,
  text: string,
  selected: Record<string, number> = {}
) {
  const s = shotById(p, id)
  versionOf(s, n)
  if (!Number.isInteger(localFrame) || localFrame < 0 || localFrame >= durationOf(s, n) * p.fps)
    throw Error('Klatka poza ujęciem')
  const frame = p.shots
    .slice(0, p.shots.indexOf(s))
    .reduce((f, a) => f + durationOf(a, selected[a.id]) * p.fps, localFrame)
  const note = {
    id: crypto.randomUUID(),
    sceneId: s.sceneId,
    shotId: id,
    version: n,
    localFrame,
    frame,
    seconds: frame / p.fps,
    localSeconds: localFrame / p.fps,
    text,
  }
  p.notes.push(note)
  return note
}
export function cut(p: Project, mode: 'draft' | 'export') {
  if (mode === 'export' && p.shots.some((s) => !s.approved)) throw Error('Brakuje akceptacji ujęć w UI')
  return p.shots.map((s) => {
    const v = versionOf(s, mode === 'export' ? s.approved : undefined)
    if (!v.clip) throw Error('Brakuje podglądu: ' + s.title)
    return { shotId: s.id, version: v.number }
  })
}

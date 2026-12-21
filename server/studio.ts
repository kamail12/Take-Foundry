import {
  cpSync,
  copyFileSync,
  constants,
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
  renameSync,
} from 'node:fs'
import { isDeepStrictEqual } from 'node:util'
import { join } from 'node:path'
import {
  annotate,
  appendPier,
  appendFarewell,
  cut,
  newProject,
  revise,
  shotById,
  versionOf,
  type Settings,
  type Project,
} from './project.ts'
import { initialMix, channels, type Mix, type Tracks, type Changes } from './mix.ts'
import { buildAudio, validateSource } from './audio.ts'
import { preview, assemble, audioCues } from './media.ts'

export type Job = {
  id: string
  kind: 'preview' | 'draft' | 'export'
  selection: ReturnType<typeof cut>
  status: 'queued' | 'running' | 'failed' | 'cancelled' | 'done'
  progress: number
  files: string[]
  transitionFrames?: number
  mix?: Mix
  tracks?: Tracks
  error?: string
}
export type Cue = {
  id: string
  shotId: string
  version: number
  frame: number
  panel: 'queue' | 'export' | 'project' | null
  notes: 'all' | 'current'
}
export type State = { project: Project; jobs: Job[]; cue?: Cue }
export class Studio {
  dir: string
  project: Project
  jobs: Job[] = []
  cue?: Cue
  private path: string
  private active?: AbortController
  static open(dir: string, mode: 'template' | 'plan' = 'template') {
    const file = join(dir, 'project.json')
    if (mode === 'template' && !existsSync(file)) {
      const template = join('demo', 'template')
      mkdirSync(dir, { recursive: true })
      cpSync(join(template, 'media'), join(dir, 'media'), {
        recursive: true,
        force: false,
        errorOnExist: true,
      })
      copyFileSync(join(template, 'project.json'), file, constants.COPYFILE_EXCL)
    }
    return new Studio(dir)
  }

  constructor(dir: string, initial = newProject()) {
    this.path = join(dir, 'project.json')
    this.dir = join(dir, 'media')
    mkdirSync(this.dir, { recursive: true })
    this.project = initial
    if (existsSync(this.path)) {
      const state: State = JSON.parse(readFileSync(this.path, 'utf8'))
      this.project = state.project
      this.project.mix ??= initialMix()
      this.project.transitionFrames ??= 0
      for (const note of this.project.notes) note.id ??= crypto.randomUUID()
      this.jobs = state.jobs
      for (const j of this.jobs) {
        if (j.status === 'running' || j.status === 'queued') {
          j.status = 'failed'
          j.error = 'Serwer został zatrzymany. Ponów render.'
        }
      }
    }
    this.save()
  }
  private save() {
    const tmp = this.path + '.tmp'
    writeFileSync(tmp, JSON.stringify({ project: this.project, jobs: this.jobs }, null, 2))
    renameSync(tmp, this.path)
  }
  approve(id: string, n: number) {
    const s = shotById(this.project, id)
    if (!versionOf(s, n).clip) throw Error('Najpierw wyrenderuj podgląd')
    s.approved = n
    this.save()
    return { shotId: id, approved: n }
  }
  updateAudio(changes: Changes, render: boolean) {
    const mix = structuredClone(this.project.mix)
    for (const id of channels) {
      const patch = changes[id]
      if (!patch) continue
      if (patch.source !== undefined) validateSource(id, patch.source)
      Object.assign(mix[id], patch)
    }
    const selection = render ? cut(this.project, 'draft') : undefined
    this.project.mix = mix
    this.save()
    return { mix, job: selection && this.enqueue('draft', selection) }
  }
  append(id: 'pier' | 'farewell') {
    const first = id === 'pier' ? appendPier(this.project) : appendFarewell(this.project)
    this.save()
    return first
  }
  update(id: string, patch: Partial<Settings>) {
    const next = revise(this.project, id, patch)
    this.save()
    return next
  }
  note(id: string, n: number, frame: number, text: string, selected?: Record<string, number>) {
    const note = annotate(this.project, id, n, frame, text, selected)
    this.save()
    return note
  }
  editNote(id: string, original: string, text: string) {
    const note = this.project.notes.find((n) => n.id === id)
    if (!note) throw Error('Nie znaleziono adnotacji')
    if (note.text !== original) throw Error('Treść została zmieniona. Otwórz adnotację ponownie.')
    note.text = text
    this.save()
    return note
  }
  job(id: string) {
    const job = this.jobs.find((j) => j.id === id)
    if (!job) throw Error('Nieznane zadanie')
    return job
  }
  preview(id: string, n?: number) {
    const version = versionOf(shotById(this.project, id), n).number
    const prev = this.jobs.find(
      (j) =>
        j.kind === 'preview' &&
        j.selection[0].shotId === id &&
        j.selection[0].version === version &&
        !['failed', 'cancelled'].includes(j.status)
    )
    return prev ?? this.enqueue('preview', [{ shotId: id, version }])
  }
  assemble(kind: 'draft' | 'export', transitionFrames = this.project.transitionFrames) {
    const selection = cut(this.project, kind)
    this.project.transitionFrames = transitionFrames
    return this.enqueue(kind, selection)
  }
  cancel(id: string) {
    const job = this.job(id)
    if (job.status === 'running') this.active?.abort()
    if (job.status === 'queued' || job.status === 'running') job.status = 'cancelled'
    this.save()
    return job
  }
  private enqueue(kind: Job['kind'], selection: Job['selection']) {
    const job: Job = {
      id: 'j' + (this.jobs.length + 1),
      kind,
      selection,
      status: 'queued',
      files: [],
      mix: structuredClone(this.project.mix),
      transitionFrames: kind === 'preview' ? 0 : this.project.transitionFrames,
      progress: 0,
    }
    this.jobs.push(job)
    this.save()
    void this.processNext()
    return job
  }
  private async processNext() {
    if (this.active) return
    const job = this.jobs.find((j) => j.status === 'queued')
    if (!job) return
    this.active = new AbortController()
    const { signal } = this.active
    job.status = 'running'
    this.save()
    try {
      if (job.kind === 'preview') {
        const { shotId, version } = job.selection[0],
          s = shotById(this.project, shotId)
        const clip = await preview(
          this.dir,
          { ...this.project, mix: job.mix! },
          s,
          version,
          signal,
          (p) => (job.progress = p)
        )
        signal.throwIfAborted()
        versionOf(s, version).clip = clip
        job.tracks = clip.tracks
        job.files = [
          clip.video,
          clip.audio,
          ...clip.frames.map((f) => f.file),
          ...Object.values(clip.tracks ?? {}),
        ]
      } else {
        const clips = job.selection.map((r) => versionOf(shotById(this.project, r.shotId), r.version).clip!)
        const stem = job.kind + '-' + job.id
        const seconds = clips.map((c) => (c.frames.at(-1)!.index + 1) / this.project.fps)
        const sum = (a: number, b: number) => a + b
        const prior = this.jobs.findLast(
          (j) =>
            j.status === 'done' &&
            j.kind !== 'preview' &&
            j.tracks &&
            isDeepStrictEqual(j.selection, job.selection)
        )
        const duration = seconds.reduce(sum, 0)
        const { tracks, audio } = await buildAudio(
          this.dir,
          stem,
          job.mix!,
          duration,
          audioCues(this.project, job.selection),
          signal,
          0,
          duration,
          prior
        )
        job.progress = 70
        const file = await assemble(
          this.dir,
          clips,
          stem,
          signal,
          (p) => (job.progress = 70 + Math.floor(0.3 * p)),
          audio,
          {
            fps: this.project.fps,
            frames: job.transitionFrames ?? 0,
            picture:
              prior &&
              prior.transitionFrames === job.transitionFrames &&
              existsSync(join(this.dir, prior.files[0]))
                ? prior.files[0]
                : undefined,
          }
        )
        signal.throwIfAborted()
        job.tracks = tracks
        job.files = [file, ...Object.values(tracks), audio]
      }
      job.progress = 100
      job.status = 'done'
    } catch (error) {
      if (!signal.aborted) {
        job.status = 'failed'
        job.error = String(error).slice(-600)
      }
    } finally {
      this.active = undefined
      this.save()
      void this.processNext()
    }
  }
}

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Doc } from './model.ts'
import type { Author, Diff, Op, Selection } from './schema.ts'
import { Store } from './store.ts'
import { EngineError, type Transport } from './transport.ts'

export type Job = {
  id: string
  state: 'queued' | 'running' | 'done' | 'failed' | 'cancelled'
  file: string
  /** Of the project. A job made from a finished film has `from` instead. */
  revision?: number
  from?: string
  /** The most bytes the file may take. */
  limit?: number
  range: [string, string]
  progress?: { frames: number; of: number }
  report?: { width: number; height: number; fps: number; frames: number; untouched: number; seconds: number; bytes: number; codec: string; elapsed: number; levels: { peak: number; over: number }; takes?: number; likeness?: { ssim: number; shapes?: number; worst: number; worstAt: string; verdict: string } }
  error?: { code: string; message: string }
}
export type Proposal = { id: string; label: string; by: Author; base: number; stale: boolean; diff: Diff; warnings: string[] }
export type Prep = { state: 'queued' | 'running' | 'ready' | 'offline' } | { state: 'failed'; error: string }
export type Recent = { path: string; title: string; at: string }
/** The one folder that holds projects, settings and cache. */
export type Place = { state: 'unset'; suggestion: string } | { state: 'missing' | 'ready'; path: string }
export type Usage = Place & { projects?: number; cache?: number; settings?: number; free?: number; largest?: { path: string; bytes: number }[] }
/** Language and layout of the window, kept by the engine with the other settings. */
export type WindowState = { lang?: 'en' | 'pl'; sizes?: Record<string, number> }
/** A film drawn by code, on its way into the project. */
export type Making = { id: string; name: string; state: Job['state']; progress?: { frames: number; of: number }; assetId?: string; log?: string[]; error?: { code: string; message: string; details?: { at?: string } | null } }
export type AppInfo = { version: string; agentCommand: string; recent: Recent[]; cacheLimit: number; copyMedia: boolean; ui: WindowState; storage: Place; moving: [number, number]; extensions: string[] }
export type ExportPlan = { file: string; width: number; height: number; fps: number; codec: string; seconds: number; frames: number; mbitPerSecond: number; bytes: number; needed: number; free: number | null; limit?: number; warnings?: string[] }

export type Shared = {
  connected: boolean
  /** Why the engine could not start. */
  fault: { code: string; message: string } | null
  open: boolean | null
  dir: string
  project: Doc | null
  revision: number
  saved: number
  undo: string | null
  redo: string | null
  jobs: Job[]
  making: Making[]
  proposals: Proposal[]
  media: Record<string, Prep>
  review: boolean
  recovered: boolean
  saveError: { code: string; message: string } | null
  recent: Recent[]
  /** Known while no project is open. */
  storage: Place | null
  /** Language in the settings. An assistant can change it too. */
  lang: WindowState['lang'] | null
}

const EMPTY: Shared = {
  connected: true,
  fault: null,
  open: null,
  dir: '',
  project: null,
  revision: 0,
  saved: 0,
  undo: null,
  redo: null,
  jobs: [],
  making: [],
  proposals: [],
  media: {},
  review: false,
  recovered: false,
  saveError: null,
  recent: [],
  storage: null,
  lang: null,
}

export type Edited = { revision: number; diff: Diff; created?: { op: number; ids: string[] }[]; warnings?: string[] }

/** Mirrors the state of the engine and sends edits based on the newest known revision. */
export class Client {
  readonly shared = new Store<Shared>(EMPTY)
  /** Called when an agent points at something. */
  onShow: (s: Selection, play: boolean) => void = () => {}
  private transport: Transport
  private known = { epoch: 0, tick: 0, revision: 0, shown: 0 }
  private running = false
  private queue: Promise<unknown> = Promise.resolve()
  private waiting: { revision: number; done: () => void }[] = []

  constructor(transport: Transport) {
    this.transport = transport
  }

  call = (name: string, args: object = {}) => this.transport.call(name, args)
  blob = (kind: string, query: Record<string, string | number>) => this.transport.blob(kind, query)

  start() {
    if (this.running) return
    this.running = true
    void this.watch()
  }
  stop() {
    this.running = false
  }

  private async watch() {
    while (this.running) {
      try {
        const { epoch, tick, revision } = this.known
        const news = await this.transport.call('watch', { epoch, tick, revision })
        if (this.running) this.apply(news)
      } catch (e) {
        const lost = !(e instanceof EngineError) || e.code === 'unreachable'
        this.shared.set({ connected: false, ...(!lost && { open: this.shared.value.open ?? false, fault: { code: e.code, message: e.message } }) })
        this.known.epoch = 0
        await new Promise((r) => setTimeout(r, 1000))
      }
    }
  }

  private apply(n: any) {
    if (!n.open) {
      this.known = { epoch: n.epoch, tick: 0, revision: 0, shown: 0 }
      // The project changed while we waited: ask again at once.
      if (n.epoch !== 0) this.shared.set({ ...EMPTY, open: false, recent: n.recent ?? [], storage: n.storage ?? null, lang: n.lang })
      return
    }
    if (n.dir === undefined) return void (this.known.epoch = 0)
    const first = this.known.epoch !== n.epoch
    // An assistant may point at something before the window has the project it opened.
    const pointed = n.shown > (first ? 0 : this.known.shown)
    this.known = { epoch: n.epoch, tick: n.tick, revision: n.revision, shown: n.shown }
    const { dir, revision, saved, undo, redo, jobs, making, proposals, media, review, recovered, saveError, lang } = n
    this.shared.set({ connected: true, open: true, dir, revision, saved, undo, redo, jobs, making, proposals, media, review, recovered, saveError, lang, ...(n.project && { project: n.project }) })
    if (pointed) this.onShow(n.selection, !!n.playing)
    this.waiting = this.waiting.filter((w) => w.revision > revision || w.done())
  }

  /** Resolves once the mirrored project has reached `revision`. */
  private reached(revision: number): Promise<void> {
    if ((this.shared.value.project?.revision ?? 0) >= revision) return Promise.resolve()
    return new Promise((done) => this.waiting.push({ revision, done }))
  }

  /** One undoable step. Edits run one after another, each on the result of the previous one. */
  edit(ops: (Op & { as?: string })[], label: string): Promise<Edited> {
    return this.serial((expectedRevision) => this.transport.call('edit_batch', { ops, label, expectedRevision }))
  }
  travel(back: boolean): Promise<Edited> {
    return this.serial((expectedRevision) => this.transport.call(back ? 'undo' : 'redo', { expectedRevision }))
  }
  accept(proposalId: string): Promise<Edited> {
    return this.serial(() => this.transport.call('edit_commit', { proposalId }))
  }

  private serial(send: (revision: number) => Promise<Edited>): Promise<Edited> {
    const run = async () => {
      const done = await send(this.shared.value.project?.revision ?? 0)
      await this.reached(done.revision)
      return done
    }
    const result = this.queue.then(run, run)
    this.queue = result.catch(() => {})
    return result
  }
}

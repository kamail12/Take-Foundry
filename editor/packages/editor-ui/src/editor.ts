// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import {
  Client, EngineError, Store, activeOf, assetOf, clipEnd, durationOf, findClip, floorToFrame, frameStart, frameTicks, keyTimes, moveKeys, roundToFrame, setAt, toggleKey, withLinked,
  type AppInfo, type Clip, type Doc, type Edited, type Op, type Property, type Region, type Selection, type Sequence, type Transport, type Usage,
} from '@takefoundry/editor-client'
import { explain, l, language, setLanguage, type Lang } from './language.ts'
import { MediaCache } from './media.ts'
import { Playback } from './playback.ts'

/** What the host window can do beyond the engine. Absent abilities fall back to typed paths. */
export type Platform = {
  pickFiles?(options: { title: string; extensions?: string[] }): Promise<string[]>
  pickFolder?(title: string): Promise<string | null>
  saveFile?(title: string, name: string): Promise<string | null>
  reveal?(path: string): Promise<void>
  /** Files dropped from the system. Returns a function that stops listening. */
  onDrop?(f: (paths: string[]) => void): () => void
  /** Choices from the system menu. */
  onMenu?(f: (id: string) => void): () => void
  /** The window buttons sit on top of the interface. */
  overlayTitle?: boolean
}

export type Dialog = null | { kind: 'export' } | { kind: 'new' } | { kind: 'legacy' } | { kind: 'shortcuts' } | { kind: 'agents' } | { kind: 'sequence' } | { kind: 'settings'; folder?: string } | { kind: 'path'; title: string; done: (path: string | null) => void }
export type Toast = { id: number; text: string; bad: boolean }
export const SIZES = { left: 288, right: 304, bottom: 320 }
export type Sizes = typeof SIZES

export type Ui = {
  playhead: number
  playing: boolean
  speed: number
  range: [number, number] | null
  clipIds: string[]
  captionId: string | null
  annotationId: string | null
  /** Pixels per second. */
  zoom: number
  snap: boolean
  ripple: boolean
  left: 'media' | 'shots' | 'transcript'
  right: 'inspect' | 'notes' | 'exports'
  /** A note being written. */
  draft: null | { text: string; region: Region | null; drawing: boolean }
  proposalId: string | null
  proposal: Doc | null
  /** The next rectangle drawn on the preview is where the camera goes. */
  aiming: boolean
  /** Clip whose look and movement will be pasted. */
  copied: string | null
  sizes: Sizes
  /** An asset being dragged from the media list. */
  carry: null | { assetId: string; x: number; y: number }
  dialog: Dialog
  toasts: Toast[]
}

const START: Ui = {
  playhead: 0, playing: false, speed: 1, range: null, clipIds: [], captionId: null, annotationId: null, zoom: 40, snap: true, ripple: true,
  left: 'media', right: 'inspect', draft: null, proposalId: null, proposal: null, aiming: false, copied: null, sizes: SIZES, carry: null, dialog: null, toasts: [],
}

type EditOp = Op & { as?: string }

/** Everything the interface can do, independent of how it is drawn. */
export class Editor {
  readonly client: Client
  readonly ui = new Store<Ui>(START)
  readonly media: MediaCache
  readonly playback: Playback
  readonly platform: Platform
  /** Set by the timeline: scroll so that a moment is visible, show everything. */
  reveal: (t: number) => void = () => {}
  fit: () => void = () => {}
  zoomBy: (k: number) => void = () => {}
  /** Moment under a window position, null outside of the tracks. */
  timeAt: (x: number, y: number) => number | null = () => null
  private pushed = ''
  private timer = 0
  private toastId = 0

  constructor(transport: Transport, platform: Platform = {}) {
    this.client = new Client(transport)
    this.platform = platform
    this.media = new MediaCache(this.client)
    this.playback = new Playback(this)
    this.client.onShow = (s, play) => this.follow(s, play)
    this.ui.subscribe(() => this.pushSelection())
    let dir = ''
    let revision = 0
    let spoken: Lang | null | undefined = null
    this.client.shared.subscribe(() => {
      const { project, dir: now, lang } = this.client.shared.value
      if (lang && lang !== spoken) setLanguage((spoken = lang))
      if (now !== dir) {
        dir = now
        this.playback.stop()
        this.media.clear()
        const { left, right, snap, ripple, sizes, toasts, dialog } = this.ui.value
        // Moving everything to another folder reopens the project under the settings.
        this.ui.set({ ...START, left, right, snap, ripple, sizes, toasts, dialog: dialog?.kind === 'settings' ? dialog : null })
      }
      if (project && project.revision !== revision) {
        revision = project.revision
        this.settle(project)
      }
    })
  }

  start() {
    this.client.start()
    void this.remember()
    const off = this.platform.onDrop?.((paths) => void this.importPaths(paths))
    const noMenu = this.platform.onMenu?.((id) => this.menu(id))
    return () => {
      noMenu?.()
      off?.()
      this.playback.stop()
      this.client.stop()
    }
  }

  private menu(id: string) {
    const dialog = (kind: 'new' | 'legacy' | 'export' | 'shortcuts' | 'agents' | 'settings') => this.ui.set({ dialog: { kind } })
    // Without a folder for projects there is only one thing to do.
    if (!this.project && this.client.shared.value.storage?.state !== 'ready') return
    if (id === 'new' || id === 'legacy' || id === 'settings') return dialog(id)
    if (id === 'open') return void this.open()
    if (!this.project) return
    if (id === 'export' || id === 'shortcuts' || id === 'agents') dialog(id)
    if (id === 'import') void this.importMedia()
    if (id === 'save') void this.save()
    if (id === 'close') void this.close()
    if (id === 'undo' || id === 'redo') void this.travel(id === 'undo')
  }

  // The window itself. Its settings live in the chosen folder with everything else.

  private async remember() {
    const info: AppInfo | null = await this.client.call('app_info').catch(() => null)
    if (info?.ui.lang) setLanguage(info.ui.lang)
    if (info?.ui.sizes) this.ui.set({ sizes: { ...SIZES, ...info.ui.sizes } })
  }
  private keep = (ui: object) => void this.client.call('settings_set', { ui }).catch(() => {})
  speak(lang: Lang) {
    setLanguage(lang)
    this.keep({ lang })
  }
  resize(sizes: Sizes, done: boolean) {
    this.ui.set({ sizes })
    if (done) this.keep({ sizes })
  }

  // The folder that holds everything

  usage = (): Promise<Usage | null> => this.run(this.client.call('storage_info'))
  async settleIn(path: string, bring = true): Promise<boolean> {
    this.playback.stop()
    const done = await this.run(this.client.call('storage_set', { path, bring }))
    if (!done) return false
    this.keep({ lang: language.value.lang, sizes: this.ui.value.sizes })
    return true
  }
  /** Looks again whether the folder can be reached. */
  async lookAgain() {
    const info: AppInfo | null = await this.run(this.client.call('app_info'))
    if (info) this.client.shared.set({ storage: info.storage, recent: info.recent })
    if (info?.storage.state === 'ready') await this.remember()
    else if (info) this.toast(l('Still not there', 'Nadal go nie ma'), true)
  }

  get project() {
    return this.client.shared.value.project
  }
  /** What the preview and the timeline show: the project or the proposal under review. */
  get shown(): Doc | null {
    return this.ui.value.proposal ?? this.project
  }
  get seq(): Sequence | null {
    return this.shown && activeOf(this.shown)
  }

  /** After a change: forget what is gone, keep the playhead on the frame grid. */
  private settle(p: Doc) {
    const seq = activeOf(p)
    const u = this.ui.value
    this.ui.set({
      clipIds: u.clipIds.every((id) => findClip(seq, id)) ? u.clipIds : u.clipIds.filter((id) => findClip(seq, id)),
      captionId: seq.captions.some((c) => c.id === u.captionId) ? u.captionId : null,
      annotationId: (p.annotations ?? []).some((n) => n.id === u.annotationId) ? u.annotationId : null,
      playhead: floorToFrame(seq.rate, u.playhead + frameTicks(seq.rate) / 4),
    })
    if (u.proposalId && !this.client.shared.value.proposals.some((x) => x.id === u.proposalId)) this.ui.set({ proposalId: null, proposal: null })
    this.playback.refresh()
  }

  private follow(s: Selection, play: boolean) {
    this.playback.stop()
    this.ui.set({ playhead: s.playhead, range: s.range, clipIds: s.clipIds, annotationId: s.annotationId, ...(s.annotationId && { right: 'notes' as const }) })
    this.reveal(s.playhead)
    if (play) void this.playback.play(1)
  }

  /** Lets agents know what is selected, at most ten times a second. */
  private pushSelection() {
    if (!this.project || this.timer) return
    this.timer = window.setTimeout(() => {
      this.timer = 0
      const { playhead, range, clipIds, annotationId } = this.ui.value
      const now = JSON.stringify({ playhead: Math.round(playhead), range, clipIds, annotationId })
      if (now === this.pushed || !this.project) return
      this.pushed = now
      this.client.call('selection_set', JSON.parse(now)).catch(() => {})
    }, 100)
  }

  toast(text: string, bad = false) {
    const id = ++this.toastId
    this.ui.set({ toasts: [...this.ui.value.toasts.slice(-3), { id, text, bad }] })
    setTimeout(() => this.dismiss(id), bad ? 7000 : 3500)
  }
  dismiss(id: number) {
    this.ui.set({ toasts: this.ui.value.toasts.filter((t) => t.id !== id) })
  }
  fail = (e: unknown) => {
    const known = e instanceof EngineError ? e : { message: String((e as Error)?.message ?? e) }
    this.toast(explain(known), true)
    return null
  }
  run = <T>(work: Promise<T>): Promise<T | null> => work.catch(this.fail)

  async edit(label: string, ...ops: EditOp[]): Promise<Edited | null> {
    if (!ops.length || this.ui.value.proposal) return null
    const done = await this.run(this.client.edit(ops, label))
    done?.warnings?.forEach((w) => this.toast(w))
    return done
  }

  // Moving around

  seek(t: number, reveal = false) {
    const seq = this.seq
    if (!seq) return
    const at = Math.max(0, Math.min(floorToFrame(seq.rate, t + 1), durationOf(seq)))
    this.ui.set({ playhead: at })
    if (this.ui.value.playing) this.playback.restart()
    if (reveal) this.reveal(at)
  }
  step(frames: number) {
    this.playback.stop()
    if (this.seq) this.seek(this.ui.value.playhead + frameStart(this.seq.rate, frames), true)
  }
  jump(direction: 1 | -1) {
    const seq = this.seq
    if (!seq) return
    const at = this.ui.value.playhead
    const edges = [0, ...seq.tracks.flatMap((t) => t.clips.flatMap((c) => [c.start, clipEnd(c)]))].sort((a, b) => a - b)
    const next = direction > 0 ? edges.find((e) => e > at) : edges.findLast((e) => e < at)
    if (next !== undefined) this.seek(next, true)
  }
  mark(edge: 'in' | 'out') {
    const seq = this.seq
    if (!seq) return
    const { playhead, range } = this.ui.value
    const end = Math.max(durationOf(seq), playhead + frameTicks(seq.rate))
    const next: [number, number] = edge === 'in' ? [playhead, range && range[1] > playhead ? range[1] : end] : [range && range[0] <= playhead ? range[0] : 0, playhead + frameTicks(seq.rate)]
    this.ui.set({ range: next })
  }

  // Editing

  /** Clips an edit at the playhead refers to: the selection, else what lies under the playhead. */
  private targets(): string[] {
    const seq = this.seq
    if (!seq) return []
    const { clipIds, playhead } = this.ui.value
    const inside = seq.tracks.filter((t) => !t.locked).flatMap((t) => t.clips).filter((c) => c.start < playhead && playhead < clipEnd(c))
    const chosen = inside.filter((c) => clipIds.includes(c.id))
    // One cut per linked group, the engine cuts the rest along.
    const seen = new Set<string>()
    return (chosen.length ? chosen : inside).filter((c) => !c.link || (!seen.has(c.link) && seen.add(c.link))).map((c) => c.id)
  }
  split() {
    const at = this.ui.value.playhead
    const ids = this.targets()
    if (!ids.length) return void this.toast(l('Move the playhead over a clip to split it', 'Ustaw głowicę nad klipem, żeby go podzielić'))
    return this.edit('Split', ...ids.map((clipId): Op => ({ type: 'clip.split', clipId, at })))
  }
  trimToPlayhead(edge: 'start' | 'end') {
    const at = this.ui.value.playhead
    const ripple = this.ui.value.ripple ? 'all' : 'none'
    const id = this.targets()[0]
    const from = id && this.seq && findClip(this.seq, id)?.clip.start
    if (!id) return
    return this.edit('Trim', { type: 'clip.trim', clipId: id, [edge]: at, ripple }).then((d) => {
      if (d && edge === 'start' && ripple === 'all') this.seek(from as number)
    })
  }
  remove(ripple = this.ui.value.ripple) {
    const { clipIds, captionId, annotationId } = this.ui.value
    if (clipIds.length) return this.edit('Delete', { type: 'clip.delete', clipIds, ripple: ripple ? 'all' : 'none' })
    if (captionId) return this.edit('Delete caption', { type: 'caption.delete', ids: [captionId] })
    if (annotationId) return this.edit('Delete note', { type: 'annotation.delete', id: annotationId })
  }
  removeRange() {
    const { range } = this.ui.value
    if (!range) return
    return this.edit('Delete range', { type: 'range.delete', start: range[0], end: range[1], ripple: this.ui.value.ripple ? 'all' : 'none' }).then((d) => {
      if (d) this.ui.set({ range: null, playhead: range[0] })
    })
  }
  /** Puts an asset on the timeline, by default after the last clip of its track. */
  insert(assetId: string, place: { start?: number; trackId?: string; mode?: 'overwrite' } = {}) {
    const a = assetOf(this.project!, assetId)
    const duration = a?.kind === 'image' ? { duration: '5s' } : {}
    return this.edit('Insert', { type: 'clip.insert', assetId, ...place, ...duration })
  }
  /** Drops an asset where the pointer was released. */
  drop(assetId: string, at: { clientX: number; clientY: number; metaKey: boolean; ctrlKey: boolean }) {
    const start = this.timeAt(at.clientX, at.clientY)
    const seq = this.seq
    if (start === null || !seq) return
    const under = document.elementsFromPoint(at.clientX, at.clientY).map((x) => (x as HTMLElement).dataset?.track).find(Boolean)
    const track = seq.tracks.find((t) => t.id === under)
    const fits = track && !track.locked && (track.kind === 'audio') === (assetOf(this.project!, assetId)?.kind === 'audio')
    return this.insert(assetId, { start, ...(fits && { trackId: track.id }), ...((at.metaKey || at.ctrlKey) && { mode: 'overwrite' as const }) })
  }
  addTitle() {
    const seq = this.seq
    if (!seq) return
    const start = this.ui.value.playhead
    const top = seq.tracks.filter((t) => t.kind === 'video').at(-1)
    return this.edit('Add title', { type: 'text.add', text: l('Title', 'Tytuł'), start, duration: '3s', ...(top && { trackId: top.id }), style: { size: 0.1, y: 0.5 } }).then((d) => {
      const id = d?.created?.[0]?.ids[0]
      if (id) this.ui.set({ clipIds: [id], captionId: null, right: 'inspect' })
    })
  }
  /** A clip over the marked range, or five seconds from the playhead. */
  private async lay(label: string, type: 'camera.add' | 'solid.add') {
    const seq = this.seq
    if (!seq) return
    const { playhead, range } = this.ui.value
    const start = range ? range[0] : playhead
    const duration = range ? range[1] - range[0] : Math.min(5 * 705_600_000, Math.max(durationOf(seq) - start, 705_600_000))
    const d = await this.edit(label, { type, start, duration: roundToFrame(seq.rate, duration), ...(type === 'solid.add' && { solid: { color: '#D92D20', aspect: 1 } }) } as EditOp)
    const id = d?.created?.[0]?.ids[0]
    if (id) this.ui.set({ clipIds: [id], captionId: null, right: 'inspect' })
  }
  addCamera = () => this.lay('Add camera', 'camera.add')
  addShape = () => this.lay('Add shape', 'solid.add')
  addCaption() {
    const seq = this.seq
    if (!seq) return
    const { playhead, range } = this.ui.value
    const start = range ? range[0] : playhead
    const next = seq.captions.find((c) => c.start >= start)?.start ?? Infinity
    const end = range ? range[1] : Math.min(next, start + roundToFrame(seq.rate, 2 * 705_600_000))
    return this.edit('Add caption', { type: 'caption.add', start, end, text: l('Caption', 'Napis') }).then((d) => {
      const id = d?.created?.[0]?.ids[0]
      if (id) this.ui.set({ captionId: id, clipIds: [], right: 'inspect' })
    })
  }
  async travel(back: boolean) {
    const s = this.client.shared.value
    if (back ? s.undo : s.redo) await this.run(this.client.travel(back))
  }

  // Movement

  /** New values at the playhead: keys where a property moves already, fixed values otherwise. */
  setValues(label: string, clip: Clip, values: Partial<Record<Property, number>>) {
    return this.edit(label, ...setAt(clip, values, this.ui.value.playhead))
  }
  toggleKey(clip: Clip, p: Property) {
    const t = this.ui.value.playhead
    if (t < clip.start || t >= clipEnd(clip)) return void this.toast(l('Move the playhead over the clip to set a key', 'Ustaw głowicę nad klipem, żeby dodać klucz'))
    return this.edit('Keyframe', ...toggleKey(clip, p, t))
  }
  moveKeys = (clip: Clip, from: number, to: number) => this.edit('Move keyframe', ...moveKeys(clip, from, to))
  /** Previous or next keyframe of the selected clips. */
  jumpKey(direction: 1 | -1) {
    const seq = this.seq
    if (!seq) return
    const { clipIds, playhead } = this.ui.value
    const times = clipIds.flatMap((id) => findClip(seq, id)?.clip ?? []).flatMap((c) => keyTimes(c).map((t) => c.start + t)).sort((a, b) => a - b)
    const next = direction > 0 ? times.find((t) => t > playhead) : times.findLast((t) => t < playhead)
    if (next !== undefined) this.seek(next, true)
  }
  copyLook() {
    const { clipIds } = this.ui.value
    const id = clipIds.find((c) => this.seq && findClip(this.seq, c)?.track.kind === 'video') ?? clipIds[0]
    if (!id) return
    this.ui.set({ copied: id })
    this.toast(l('Look and movement copied', 'Skopiowano wygląd i ruch'))
  }
  pasteLook() {
    const { copied, clipIds } = this.ui.value
    const to = clipIds.filter((c) => c !== copied)
    if (copied && to.length) return this.edit('Paste look', { type: 'clip.paste', from: copied, clipIds: to })
  }
  /** The camera travels to a part of the picture, starting at the playhead. */
  focus(clip: Clip, region: Region) {
    this.ui.set({ aiming: false })
    const at = Math.min(this.ui.value.playhead - clip.start, clip.duration - 705_600_000 * 0.8)
    return this.edit('Zoom to an area', { type: 'clip.animate', clipIds: [clip.id], preset: 'focus', region, start: Math.max(0, Math.round(at)) })
  }

  // Notes

  /** Opens the note editor for the frame under the playhead or the marked range. */
  beginNote() {
    this.playback.stop()
    if (!this.project || this.ui.value.proposal) return
    this.ui.set({ draft: { text: '', region: null, drawing: false }, right: 'notes', annotationId: null })
  }
  async saveNote() {
    const { draft, range, playhead, clipIds } = this.ui.value
    if (!draft?.text.trim()) return
    const inRange = range && playhead >= range[0] && playhead < range[1]
    const clip = clipIds.length === 1 ? { clipId: clipIds[0] } : {}
    const done = await this.edit('Add note', { type: 'annotation.add', text: draft.text.trim(), ...(inRange ? { start: range[0], end: range[1] } : { at: playhead }), region: draft.region, ...clip })
    if (done) this.ui.set({ draft: null, annotationId: done.created?.[0]?.ids[0] ?? null })
  }
  openNote(id: string) {
    const n = this.shown?.annotations?.find((x) => x.id === id)
    if (!n) return
    this.playback.stop()
    this.ui.set({ annotationId: id, clipIds: [], captionId: null, right: 'notes', draft: null })
    this.seek(n.placement.timelineStart, true)
  }

  // Files

  private askPath = (title: string) => new Promise<string | null>((resolve) => this.ui.set({ dialog: { kind: 'path', title, done: (p) => (this.ui.set({ dialog: null }), resolve(p)) } }))
  async askFiles(title: string, extensions?: string[]): Promise<string[]> {
    if (this.platform.pickFiles) return this.platform.pickFiles({ title, extensions })
    const p = await this.askPath(title)
    return p ? [p] : []
  }
  askFolder = (title: string) => (this.platform.pickFolder ? this.platform.pickFolder(title) : this.askPath(title))

  async importMedia() {
    await this.importPaths(await this.askFiles(l('Import media', 'Importuj materiały')))
  }
  async importPaths(paths: string[]) {
    if (!paths.length || !this.project) return
    const done = await this.run(this.client.call('media_import', { paths }))
    if (!done) return
    this.ui.set({ left: 'media' })
    if (done.failed) this.toast(l(`Could not read: ${done.failed.map((f: { path: string }) => f.path.split('/').at(-1)).join(', ')}`, `Nie udało się odczytać: ${done.failed.map((f: { path: string }) => f.path.split('/').at(-1)).join(', ')}`), true)
  }
  async open(path?: string) {
    const dir = path ?? (await this.askFolder(l('Open project folder', 'Otwórz folder projektu')))
    if (dir) await this.run(this.client.call('host_open', { path: dir }))
  }
  async save() {
    if (this.project && (await this.run(this.client.call('project_save')))) this.toast(l('Saved', 'Zapisano'))
  }
  async close() {
    this.playback.stop()
    await this.run(this.client.call('host_close'))
  }

  // Proposals

  async look(id: string | null) {
    this.playback.stop()
    if (!id) return this.ui.set({ proposalId: null, proposal: null })
    const doc = await this.run(this.client.call('proposal_project', { proposalId: id }))
    if (doc) this.ui.set({ proposalId: id, proposal: doc, clipIds: [], captionId: null })
  }
  async decide(id: string, yes: boolean) {
    this.ui.set({ proposalId: null, proposal: null })
    await this.run(yes ? this.client.accept(id) : this.client.call('edit_reject', { proposalId: id }))
  }

  select(ids: string[], add = false) {
    const now = this.ui.value.clipIds
    const next = add ? (ids.every((i) => now.includes(i)) ? now.filter((i) => !ids.includes(i)) : [...new Set([...now, ...ids])]) : ids
    this.ui.set({ clipIds: next, captionId: null, annotationId: null, ...(next.length && !this.ui.value.draft && { right: 'inspect' as const }) })
  }
  linked = (ids: string[]) => (this.seq ? withLinked(this.seq, ids) : ids)
}

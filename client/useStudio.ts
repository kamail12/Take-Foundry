import { useEffect, useRef, useState } from 'react'
import type { State, Job } from '../server/studio.ts'
import type { Note } from '../server/project.ts'
import { useMixer } from './useMixer.ts'
import { useLanguage } from './language.ts'
import { locate, timeline, timecode } from './timeline.ts'

export const media = (file: string) => '/media/' + file
export const busy = (job: Job) => job.status === 'queued' || job.status === 'running'
export function useConnection() {
  const [state, set] = useState<State>()
  const [offline, setOffline] = useState(false)
  const [error, setError] = useState('')
  const serial = useRef(0)
  async function refresh() {
    const n = ++serial.current
    try {
      const data = await (await fetch('/api/state')).json()
      if (serial.current === n) {
        set(data)
        setOffline(false)
      }
    } catch {
      setOffline(true)
    }
  }
  useEffect(() => {
    void refresh()
    const timer = setInterval(refresh, 800)
    return () => clearInterval(timer)
  }, [])
  async function post(name: string, args = {}) {
    try {
      const response = await fetch('/api/' + name, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(args),
      })
      const data = await response.json()
      if (!response.ok) throw Error(data.error)
      await refresh()
      return true
    } catch (e) {
      setError(String(e))
      return false
    }
  }
  return { ...useLanguage(state, error), post, offline, setError }
}

export function useStudio(
  { project: p, jobs, cue }: State,
  { post, setError, labels, language, chooseLanguage }: ReturnType<typeof useConnection>
) {
  const [selected, select] = useState<Record<string, number>>({})
  const seq = timeline(p, selected)
  const total = seq.at(-1)!.end
  const fps = p.fps
  const [frame, setFrame] = useState(() => (seq[1] ? Math.floor((seq[1].start + seq[1].end) / 2) : 0))
  const current = locate(seq, frame)
  const { shot, version: v, start } = current
  const [panel, setPanel] = useState<'queue' | 'export' | 'project' | null>(null)
  const [collapsed, fold] = useState<string[]>([])
  const [playing, play] = useState(false)
  const [muted, mute] = useState(false)
  const [draft, setDraft] = useState('')
  const [draftPin, pinTo] = useState<
    Pick<Note, 'frame' | 'version' | 'shotId' | 'localFrame'> & { selected: Record<string, number> }
  >()
  const [edit, setEdit] = useState<{ note: Note; text: string }>()
  const [saving, setSaving] = useState(false)
  const pin = edit?.note ?? draftPin
  const text = edit?.text ?? draft
  const change = (value: string) => (edit ? setEdit({ ...edit, text: value }) : setDraft(value))
  const [noteFilter, setAllNotes] = useState<boolean>()
  const allNotes = noteFilter ?? p.showAllNotesOnOpen ?? false
  const firstNote = useRef<HTMLButtonElement>(null)
  const shotHistory = p.notes.filter((n) => n.shotId === shot.id)
  useEffect(() => {
    if (allNotes) firstNote.current?.scrollIntoView({ block: 'nearest' })
  }, [allNotes])
  const markers = new Map<number, Note[]>()
  const notes: Note[] = []
  const byShot = new Map(seq.map((e) => [e.shot.id, e]))
  for (const note of p.notes) {
    const item = byShot.get(note.shotId)
    if (!item || (!allNotes && note.version !== item.version.number)) continue
    const frame = item.start + note.localFrame
    const visible = { ...note, frame }
    if (frame < item.end) {
      const group = markers.get(frame) ?? []
      group.push(visible)
      markers.set(frame, group)
    }
    notes.push(visible)
  }
  const video = useRef<HTMLVideoElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  const full = jobs.findLast(
    (j) =>
      j.kind !== 'preview' &&
      j.status === 'done' &&
      j.selection.length === seq.length &&
      seq.every((e, i) => j.selection[i]?.version === e.version.number && j.selection[i].shotId === e.shot.id)
  )
  const drafts = jobs.filter((j) => j.kind === 'draft' && j.status === 'done')
  const cutLabel =
    full?.kind === 'draft'
      ? labels.cut + ' ' + (drafts.indexOf(full) + 1)
      : full
      ? labels.export
      : labels.customCut
  const file = full?.files[0] ?? v.clip?.video
  const mixer = useMixer(video, file, full?.tracks, p.mix, post, setError)
  function jobTitle(j: Job) {
    const first = j.selection[0]
    if (j.kind === 'preview')
      return p.shots.find((s) => s.id === first.shotId)?.title + ' · v' + first.version
    if (j.kind === 'draft' && j.status === 'done') return labels.cut + ' ' + (drafts.indexOf(j) + 1)
    return labels.kind[j.kind]
  }
  const offset = full ? 0 : start
  const target = { shotId: shot.id, version: v.number }
  const job = jobs.findLast(
    (j) => j.kind === 'preview' && j.selection[0].shotId === shot.id && j.selection[0].version === v.number
  )
  const approved = p.shots.filter((s) => s.approved).length
  const stamp = (n: number) => timecode(n, fps)
  function seek(n: number) {
    video.current?.pause()
    play(false)
    setFrame(Math.min(total - 1, Math.max(0, n)))
  }
  function toggle() {
    if (!file) return
    if (playing) seek(displayed())
    else {
      if (frame === total - 1) setFrame(0)
      play(true)
    }
  }
  const lastDisplayed = useRef(frame)
  function displayed() {
    return playing ? lastDisplayed.current : frame
  }
  useEffect(() => {
    const el = video.current
    if (!el) {
      play(false)
      return
    }
    if (!playing || el.paused) {
      el.currentTime = (frame - offset + 0.01) / fps
      lastDisplayed.current = frame
    }
    if (!playing) {
      el.pause()
      return
    }
    let live = true,
      callback = 0
    function sync(_: number, meta: VideoFrameCallbackMetadata) {
      if (!live || !el) return
      const next = Math.min(total - 1, offset + Math.round(meta.mediaTime * fps))
      lastDisplayed.current = next
      setFrame(next)
      callback = el.requestVideoFrameCallback(sync)
    }
    callback = el.requestVideoFrameCallback(sync)
    el.play().catch((e) => {
      if (live) {
        play(false)
        setError(String(e))
      }
    })
    return () => {
      live = false
      el.cancelVideoFrameCallback(callback)
    }
  }, [playing, file, offset, playing ? null : frame])
  function ended() {
    if (full || current.end >= total) seek(total - 1)
    else setFrame(current.end)
  }
  function review(n: number) {
    if (saving || n === v.number) return
    if (edit && edit.text !== edit.note.text) {
      setError(labels.finishEdit)
      return
    }
    setEdit(undefined)
    setError('')
    selectVersion(n, shot.id, frame - start)
  }
  function selectVersion(n: number, id: string, local: number) {
    const next = { ...selected, [id]: n }
    const item = timeline(p, next).find((e) => e.shot.id === id)!
    video.current?.pause()
    play(false)
    setFrame(Math.min(item.start + local, item.end - 1))
    select(next)
  }
  const lastCue = useRef(cue?.id)
  useEffect(() => {
    if (!cue || lastCue.current === cue.id) return
    lastCue.current = cue.id
    if ((edit && edit.text !== edit.note.text) || saving || draft.trim()) return
    setEdit(undefined)
    video.current?.pause()
    play(false)
    pinTo(undefined)
    select({ [cue.shotId]: cue.version })
    setFrame(cue.frame)
    setAllNotes(cue.notes === 'all')
    setPanel(cue.panel)
  }, [cue?.id])
  function showNote(note: Note) {
    if (saving) return
    if (edit && edit.note.id !== note.id && edit.text !== edit.note.text) {
      setError(labels.finishEdit)
      return
    }
    selectVersion(note.version, note.shotId, note.localFrame)
    setEdit((previous) => (previous?.note.id === note.id ? { ...previous } : { note, text: note.text }))
  }
  useEffect(() => {
    if (edit) {
      input.current?.focus()
      input.current?.closest('.composer')?.scrollIntoView({ block: 'nearest' })
    }
  }, [edit?.note])
  function annotate() {
    if (edit && edit.text !== edit.note.text) {
      setError(labels.finishEdit)
      return
    }
    setEdit(undefined)
    const at = displayed()
    seek(at)
    const item = locate(seq, at)
    if (!draftPin || !draft.trim())
      pinTo({
        shotId: item.shot.id,
        version: item.version.number,
        frame: at,
        localFrame: at - item.start,
        selected: Object.fromEntries(seq.map((e) => [e.shot.id, e.version.number])),
      })
    input.current?.focus()
  }
  function cancelNote() {
    if (saving) return
    setError('')
    if (edit) {
      setEdit(undefined)
      return
    }
    pinTo(undefined)
    setDraft('')
  }
  async function save() {
    if (saving || !text.trim() || !pin) return
    setSaving(true)
    if (edit) {
      if (await post('edit_note', { id: edit.note.id, original: edit.note.text, text })) {
        setEdit(undefined)
        setError('')
      }
    } else if (draftPin) {
      const { frame: _, ...data } = draftPin
      if (await post('note', { ...data, text })) {
        pinTo(undefined)
        setDraft('')
      }
    }
    setSaving(false)
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        if (panel) setPanel(null)
        else if (edit) cancelNote()
      }
      if (e.target instanceof HTMLElement && e.target.closest('textarea,dialog')) return
      if (e.code === 'KeyM' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault()
        annotate()
        return
      }
      if (e.target instanceof HTMLElement && e.target.closest('input,button,a')) return
      if (e.code === 'Space') {
        e.preventDefault()
        toggle()
      }
      if (e.code === 'ArrowRight') seek(frame + 1)
      if (e.code === 'ArrowLeft') seek(frame - 1)
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })
  return {
    p,
    labels,
    language,
    chooseLanguage,
    seq,
    current,
    frame,
    stamp,
    fps,
    total,
    job,
    jobs,
    approved,
    playing,
    muted,
    video,
    file,
    offset,
    full,
    cutLabel,
    jobTitle,
    mixer,
    seek,
    previousCut: () => seek(seq.findLast((e) => e.start < frame)?.start ?? 0),
    nextCut: () => seek(Math.min(current.end, total - 1)),
    toggle,
    ended,
    review,
    panel,
    setPanel,
    collapsed,
    fold,
    post,
    input,
    annotate,
    save,
    text,
    change,
    pin,
    cancelNote,
    editing: edit?.note.id,
    saving,
    notes,
    allNotes,
    setAllNotes,
    firstNote,
    historyCount: shotHistory.length,
    currentCount: shotHistory.filter((n) => n.version === v.number).length,
    shotNotes: notes.filter((n) => n.shotId === shot.id),
    markers,
    showNote,
    pinTitle: pin && p.shots.find((s) => s.id === pin.shotId)?.title,
    focusNote: () => {
      if (!pin) annotate()
    },

    mute: () => mute(!muted),
    fullscreen: () => video.current?.requestFullscreen(),
    preview: () => post('queue_preview', target),
    approve: () => post('approve', target),
    cancel: (j: Job) => post('cancel_render', { jobId: j.id }),
    assemble: async (name: 'queue_preview' | 'queue_export') => {
      if (await post(name)) setPanel('queue')
    },
  }
}
export type Controller = ReturnType<typeof useStudio>

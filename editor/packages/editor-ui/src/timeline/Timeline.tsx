// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import {
  TICKS, activeOf, assetOf, clipEnd, clock, durationOf, findClip, frameTicks, roundToFrame, timecode, withLinked,
  type Annotation, type Caption, type Clip, type Sequence, type Track,
} from '@takefoundry/editor-client'
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type PointerEvent } from 'react'
import { useEditor, useProject, useShared, useUi } from '../context.ts'
import { l } from '../language.ts'
import { transitionName } from '../names.ts'
import { follow } from '../Preview.tsx'
import { IconButton, Rename } from '../ui/controls.tsx'
import { ClipView } from './ClipView.tsx'

const HEAD = 176
const RULER = 28
const LANE = 22
const HEIGHT = { video: 54, audio: 46 }
const SNAP = 8
const MIN_ZOOM = 0.5
const MAX_ZOOM = 1200

type Drag =
  | { kind: 'move'; ids: string[]; by: number; homes: Record<string, string>; ok: boolean }
  | { kind: 'trim'; id: string; edge: 'start' | 'end'; t: number }
  | { kind: 'caption'; id: string; start: number; end: number }
  | { kind: 'box'; x0: number; y0: number; x1: number; y1: number }

const stateOf = (n: Annotation) => (n.resolution ? 'resolved' : n.placement.link === 'detached' ? 'detached' : n.placement.link === 'attached' || n.placement.link === 'timelineOnly' ? 'open' : 'changed')

export function Timeline() {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const zoom = useUi((u) => u.zoom)
  const clipIds = useUi((u) => u.clipIds)
  const captionId = useUi((u) => u.captionId)
  const annotationId = useUi((u) => u.annotationId)
  const range = useUi((u) => u.range)
  const ripple = useUi((u) => u.ripple)
  const reviewing = useUi((u) => !!u.proposalId)
  const scroller = useRef<HTMLDivElement>(null)
  const [view, setView] = useState({ left: 0, width: 1200 })
  const [drag, setDrag] = useState<Drag | null>(null)
  const [guide, setGuide] = useState<number | null>(null)

  const total = durationOf(seq)
  const px = (t: number) => (t / TICKS) * zoom
  const time = (x: number) => (x / zoom) * TICKS
  const content = Math.max(px(total) + 400, view.width - HEAD)
  const tracks = useMemo(() => [...seq.tracks.filter((t) => t.kind === 'video').reverse(), ...seq.tracks.filter((t) => t.kind === 'audio')], [seq])

  const measure = useCallback(() => {
    const el = scroller.current!
    setView((v) => (v.left === el.scrollLeft && v.width === el.clientWidth ? v : { left: el.scrollLeft, width: el.clientWidth }))
  }, [])
  useLayoutEffect(() => {
    const watch = new ResizeObserver(measure)
    watch.observe(scroller.current!)
    return () => watch.disconnect()
  }, [measure])

  /** Changes the zoom and keeps the moment under `x` (window pixels) in place. */
  const zoomTo = useCallback(
    (next: number, x?: number) => {
      const el = scroller.current!
      const now = editor.ui.value.zoom
      const z = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, next))
      const at = x === undefined ? px2(editor.ui.value.playhead, now) - el.scrollLeft : x - el.getBoundingClientRect().left - HEAD
      const inside = at >= 0 && at <= el.clientWidth - HEAD ? at : (el.clientWidth - HEAD) / 2
      const t = (el.scrollLeft + inside) / now
      editor.ui.set({ zoom: z })
      requestAnimationFrame(() => {
        el.scrollLeft = t * z - inside
        measure()
      })
    },
    [editor, measure],
  )
  useEffect(() => {
    const el = scroller.current!
    editor.fit = () => {
      const s = editor.seq
      const len = s ? durationOf(s) / TICKS : 0
      editor.ui.set({ zoom: Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, len ? (el.clientWidth - HEAD - 60) / len : 40)) })
      el.scrollLeft = 0
    }
    editor.reveal = (t) => {
      const x = px2(t, editor.ui.value.zoom)
      const room = el.clientWidth - HEAD
      if (x < el.scrollLeft + 20 || x > el.scrollLeft + room - 40) el.scrollLeft = x - room / 3
    }
    editor.zoomBy = (k) => zoomTo(editor.ui.value.zoom * k)
    editor.timeAt = (x, y) => {
      const r = el.getBoundingClientRect()
      if (x < r.left + HEAD || x > r.right || y < r.top || y > r.bottom) return null
      const u = editor.ui.value
      const t = ((x - r.left - HEAD + el.scrollLeft) / u.zoom) * TICKS
      const s = editor.seq
      if (!s) return null
      const near = u.snap ? [0, u.playhead, ...s.tracks.flatMap((k) => k.clips.flatMap((c) => [c.start, clipEnd(c)]))].find((e) => Math.abs(px2(e - t, u.zoom)) < SNAP) : undefined
      return roundToFrame(s.rate, near ?? t)
    }
    // Pinching arrives as a wheel event with ctrl. React listens passively, which cannot stop the page zoom.
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return
      e.preventDefault()
      zoomTo(editor.ui.value.zoom * Math.exp(-e.deltaY * (Math.abs(e.deltaY) < 40 ? 0.01 : 0.002)), e.clientX)
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [editor, zoomTo])
  const opened = p.id + seq.id
  useEffect(() => {
    if (total) editor.fit()
    // Once per opened sequence and when the first clip arrives.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [opened, total > 0])

  // Follow the playhead while playing.
  useEffect(
    () =>
      editor.ui.subscribe(() => {
        const { playing, playhead, zoom: z } = editor.ui.value
        const el = scroller.current
        if (!playing || !el) return
        const x = px2(playhead, z)
        if (x > el.scrollLeft + el.clientWidth - HEAD - 30 || x < el.scrollLeft) el.scrollLeft = Math.max(0, x - 60)
      }),
    [editor],
  )

  const contentX = (clientX: number) => clientX - scroller.current!.getBoundingClientRect().left - HEAD + scroller.current!.scrollLeft

  /** Attracts any of `times` to edges nearby and returns the shift that aligns them. */
  const snapper = (ignore: string[]) => {
    const u = editor.ui.value
    const edges = [0, u.playhead, ...(u.range ?? []), ...seq.tracks.flatMap((t) => t.clips.filter((c) => !ignore.includes(c.id)).flatMap((c) => [c.start, clipEnd(c)]))]
    return (times: number[], off: boolean) => {
      if (!u.snap || off) return { shift: 0, line: null }
      let best = { shift: 0, line: null as number | null }
      let gap = time(SNAP)
      for (const t of times)
        for (const e of edges)
          if (Math.abs(e - t) < gap) {
            gap = Math.abs(e - t)
            best = { shift: e - t, line: e }
          }
      return best
    }
  }

  const onClip = useCallbackRef((e: PointerEvent, clip: Clip, track: Track, edge: 'start' | 'end' | null) => {
    if (e.button !== 0) return
    e.stopPropagation()
    const group = editor.linked([clip.id])
    const already = clipIds.includes(clip.id)
    if (e.shiftKey || e.metaKey || e.ctrlKey) return editor.select(group, true)
    if (!already) editor.select(e.altKey ? [clip.id] : group)
    if (reviewing || track.locked) return
    if (edge) {
      const snap = snapper(group)
      const asset = clip.content.type === 'media' ? assetOf(p, clip.content.assetId) : undefined
      const one = frameTicks(seq.rate)
      // Whole frames of source left beyond each edge, in timeline time.
      const spare = [Infinity, Infinity] as [number, number]
      if (asset && asset.kind !== 'image' && clip.speed !== 0) {
        const speed = clip.speed ?? 1
        const whole = (t: number) => Math.max(0, Math.floor(t / speed / one + 0.01) * one)
        const [before, after] = [whole(clip.sourceIn), whole(asset.duration - clip.sourceIn - clip.duration * speed)]
        spare.splice(0, 2, ...(clip.reverse ? [after, before] : [before, after]))
      }
      const at = (m: { clientX: number; altKey: boolean }) => {
        const raw = (edge === 'start' ? clip.start : clipEnd(clip)) + time(m.clientX - e.clientX)
        const s = snap([raw], m.altKey)
        setGuide(s.line)
        const t = roundToFrame(seq.rate, raw + s.shift)
        if (edge === 'start') return Math.min(clipEnd(clip) - one, Math.max(0, clip.start - spare[0], t))
        return Math.max(clip.start + one, Math.min(t, clipEnd(clip) + spare[1]))
      }
      follow(
        e,
        (_x, _y, m) => setDrag({ kind: 'trim', id: clip.id, edge, t: at(m) }),
        (m, moved) => {
          setGuide(null)
          if (!moved) return setDrag(null)
          void editor.edit('Trim', { type: 'clip.trim', clipId: clip.id, [edge]: at(m), ripple: ripple ? 'all' : 'none' }).then(() => setDrag(null))
          setGuide(null)
        },
      )
      return
    }
    const ids = already ? withLinked(seq, clipIds) : group
    const snap = snapper(ids)
    const first = Math.min(...ids.map((id) => findClip(seq, id)!.clip.start))
    const plan = (m: globalThis.PointerEvent): Extract<Drag, { kind: 'move' }> => {
      const by = time(m.clientX - e.clientX)
      const s = snap([clip.start + by, clipEnd(clip) + by], m.altKey)
      setGuide(s.line)
      const moved = Math.max(-first, roundToFrame(seq.rate, clip.start + by + s.shift) - clip.start)
      const under = document.elementsFromPoint(m.clientX, m.clientY).map((x) => (x as HTMLElement).dataset?.track).find(Boolean)
      const target = seq.tracks.find((t) => t.id === under)
      const to = target && target.kind === track.kind && !target.locked && ids.length <= group.length ? target.id : track.id
      const overwrite = m.metaKey || m.ctrlKey
      // The same choice the engine will make: linked sound takes a free track when its own is occupied.
      const homes: Record<string, string> = {}
      let blocked = false
      for (const id of ids) {
        const f = findClip(seq, id)!
        const free = (t: Track) => !t.clips.some((c) => !ids.includes(c.id) && c.start < clipEnd(f.clip) + moved && clipEnd(c) > f.clip.start + moved)
        const wanted = id === clip.id ? seq.tracks.find((t) => t.id === to)! : f.track
        const other = overwrite || free(wanted) || id === clip.id || to === track.id ? wanted : seq.tracks.find((t) => t.kind === f.track.kind && !t.locked && free(t))
        blocked ||= !overwrite && !(other && free(other))
        homes[id] = (other ?? wanted).id
      }
      return { kind: 'move', ids, by: moved, homes, ok: !blocked }
    }
    follow(
      e,
      (_x, _y, m) => setDrag(plan(m)),
      (m, moved) => {
        setGuide(null)
        if (!moved) {
          setDrag(null)
          if (already) editor.select(e.altKey ? [clip.id] : group)
          return
        }
        const d = plan(m)
        setGuide(null)
        const to = d.homes[clip.id]!
        if (!d.by && to === track.id) return setDrag(null)
        // The clip under the pointer goes first: the target track is meant for it.
        const clips = [clip.id, ...d.ids.filter((id) => id !== clip.id)]
        void editor.edit('Move', { type: 'clip.move', clipIds: clips, by: d.by, ...(to !== track.id && { trackId: to }), overwrite: m.metaKey || m.ctrlKey }).then(() => setDrag(null))
      },
    )
  })

  const scrub = (e: PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault()
    const snap = snapper([])
    const go = (m: { clientX: number; shiftKey: boolean }) => {
      const t = time(contentX(m.clientX))
      editor.seek(t + (m.shiftKey ? snap([t], false).shift : 0))
    }
    go(e)
    follow(e, (_x, _y, m) => go(m), () => {})
  }

  const drawRange = (e: PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault()
    const snap = snapper([])
    const at = (m: { clientX: number; altKey: boolean }) => {
      const t = Math.max(0, time(contentX(m.clientX)))
      return roundToFrame(seq.rate, t + snap([t], m.altKey).shift)
    }
    const from = at(e)
    const set = (m: globalThis.PointerEvent) => {
      const to = at(m)
      if (to !== from) editor.ui.set({ range: [Math.min(from, to), Math.max(from, to)] })
    }
    follow(e, (_x, _y, m) => set(m), (_m, moved) => !moved && editor.ui.set({ range: null }))
  }

  const boxSelect = (e: PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('.clip, .change')) return
    const area = scroller.current!.querySelector('.tracks')!.getBoundingClientRect()
    const at = (m: { clientX: number; clientY: number }) => [m.clientX - area.left - HEAD, m.clientY - area.top] as const
    const [x0, y0] = at(e)
    follow(
      e,
      (_x, _y, m) => {
        const [x1, y1] = at(m)
        setDrag({ kind: 'box', x0, y0, x1, y1 })
        const [a, b] = [time(Math.min(x0, x1)), time(Math.max(x0, x1))]
        let y = 0
        const ids: string[] = []
        for (const t of tracks) {
          const h = HEIGHT[t.kind] + 2
          if (y < Math.max(y0, y1) && y + h > Math.min(y0, y1)) ids.push(...t.clips.filter((c) => c.start < b && clipEnd(c) > a).map((c) => c.id))
          y += h
        }
        editor.select(ids)
      },
      (m, moved) => {
        setDrag(null)
        if (!moved) {
          editor.select([])
          editor.seek(time(contentX(m.clientX)))
        }
      },
    )
  }

  const onCaption = (e: PointerEvent, c: Caption) => {
    if (e.button !== 0) return
    e.stopPropagation()
    editor.ui.set({ captionId: c.id, clipIds: [], annotationId: null, right: 'inspect' })
    if (reviewing) return
    const el = e.currentTarget.getBoundingClientRect()
    const grip = Math.min(7, el.width / 4)
    const edge = e.clientX - el.left < grip ? 'start' : e.clientX > el.right - grip ? 'end' : null
    const one = frameTicks(seq.rate)
    const snap = snapper([])
    const at = (m: { clientX: number; altKey: boolean }) => {
      const by = time(m.clientX - e.clientX)
      const s = snap(edge === 'start' ? [c.start + by] : edge === 'end' ? [c.end + by] : [c.start + by, c.end + by], m.altKey).shift
      const d = roundToFrame(seq.rate, c.start + by + s) - c.start
      return { start: edge === 'end' ? c.start : Math.min(edge === 'start' ? c.end - one : Infinity, Math.max(0, c.start + d)), end: edge === 'start' ? c.end : Math.max(c.start + one, c.end + Math.max(-c.start, d)) }
    }
    follow(
      e,
      (_x, _y, m) => setDrag({ kind: 'caption', id: c.id, ...at(m) }),
      (m, moved) => (moved ? void editor.edit('Move caption', { type: 'caption.update', id: c.id, ...at(m) }).then(() => setDrag(null)) : setDrag(null)),
    )
  }

  const [left, right] = [view.left - 200, view.left + view.width + 200]
  const inView = (a: number, b: number) => px(b) > left && px(a) < right
  const notes = (p.annotations ?? []).filter((n) => n.anchor.sequenceId === seq.id && inView(n.placement.timelineStart, n.placement.timelineEnd))

  const rows = tracks.map((t) => {
    const dragged = drag?.kind === 'move' ? drag : null
    const clips: { clip: Clip; ghost?: 'ok' | 'bad' }[] = []
    for (const other of dragged ? seq.tracks : [t])
      for (const clip of other.clips) {
        const mine = dragged?.ids.includes(clip.id)
        const home = mine ? dragged!.homes[clip.id] : other.id
        if (home !== t.id) continue
        if (mine) clips.push({ clip: { ...clip, start: clip.start + dragged!.by }, ghost: dragged!.ok ? 'ok' : 'bad' })
        else if (drag?.kind === 'trim' && (clip.id === drag.id || (clip.link && clip.link === findClip(seq, drag.id)?.clip.link))) clips.push({ clip: trimmed(clip, drag, findClip(seq, drag.id)!.clip) })
        else clips.push({ clip })
      }
    return { t, clips: clips.filter(({ clip }) => inView(clip.start, clipEnd(clip))) }
  })

  return (
    <section className="timeline" aria-label={l('Timeline', 'Oś czasu')}>
      <Toolbar zoomTo={zoomTo} />
      <div className="scroller" ref={scroller} onScroll={measure} data-testid="timeline">
        <div className="sheet" style={{ width: HEAD + content }}>
          <div className="ruler-row" style={{ height: RULER }}>
            <div className="corner" style={{ width: HEAD }}>
              <span>{timecodeLabel(seq)}</span>
            </div>
            <div className="ruler" onPointerDown={scrub} data-testid="ruler">
              <Ruler seq={seq} zoom={zoom} left={view.left} width={view.width} />
            </div>
          </div>
          <div className="lane marks" style={{ height: LANE }}>
            <div className="lane-head" style={{ width: HEAD }}>
              {l('Range and notes', 'Zakres i uwagi')}
            </div>
            <div className="lane-body" onPointerDown={drawRange} data-testid="range-lane">
              {range && <div className="range-bar" style={{ left: px(range[0]), width: px(range[1] - range[0]) }} />}
              {notes.map((n) => (
                <button
                  key={n.id}
                  type="button"
                  className={`marker ${stateOf(n)}${n.anchor.range ? ' wide' : ''}${n.id === annotationId ? ' chosen' : ''}`}
                  style={{ left: px(n.placement.timelineStart), ...(n.anchor.range && { width: Math.max(6, px(n.placement.timelineEnd - n.placement.timelineStart)) }) }}
                  aria-label={`${l('Note', 'Uwaga')} ${timecode(seq.rate, n.placement.timelineStart)}: ${n.text}`}
                  title={n.text}
                  data-note={n.id}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={() => editor.openNote(n.id)}
                />
              ))}
            </div>
          </div>
          {!!seq.captions.length && (
            <div className="lane captions" style={{ height: LANE }}>
              <div className="lane-head" style={{ width: HEAD }}>
                {l('Captions', 'Napisy')}
              </div>
              <div className="lane-body">
                {seq.captions.map((c) => {
                  const at = drag?.kind === 'caption' && drag.id === c.id ? { ...c, ...drag } : c
                  return (
                    inView(at.start, at.end) && (
                      <button key={c.id} type="button" className={`caption${c.id === captionId ? ' selected' : ''}`} style={{ left: px(at.start), width: Math.max(3, px(at.end - at.start) - 1) }} title={c.text} onPointerDown={(e) => onCaption(e, c)}>
                        {c.text}
                      </button>
                    )
                  )
                })}
              </div>
            </div>
          )}
          <div className="tracks" onPointerDown={boxSelect}>
            {rows.map(({ t, clips }) => (
              <div key={t.id} className={`track ${t.kind}${t.locked ? ' locked' : ''}`} style={{ height: HEIGHT[t.kind] }} data-track={t.id}>
                <TrackHead track={t} seq={seq} />
                <div className="track-body" data-track={t.id}>
                  {clips.map(({ clip, ghost }) => (
                    <ClipView key={clip.id} clip={clip} track={t} zoom={zoom} height={HEIGHT[t.kind] - 2} left={view.left} right={view.left + view.width} selected={clipIds.includes(clip.id)} ghost={ghost} onDown={onClip} />
                  ))}
                  {clips.map(({ clip: c, ghost }) => {
                    if (!c.crossfade || ghost) return null
                    const name = `${l('Transition', 'Przejście')}: ${transitionName(c.transition?.kind ?? 'dissolve')}`
                    return <button key={c.id} type="button" className={`change${clipIds.includes(c.id) ? ' chosen' : ''}`} style={{ transform: `translateX(${px(c.start - c.crossfade / 2)}px)`, width: px(c.crossfade) }} aria-label={name} title={name} onPointerDown={(e) => e.stopPropagation()} onClick={() => editor.select(editor.linked([c.id]))} />
                  })}
                </div>
              </div>
            ))}
            {drag?.kind === 'box' && <div className="box" style={{ left: HEAD + Math.min(drag.x0, drag.x1), top: Math.min(drag.y0, drag.y1), width: Math.abs(drag.x1 - drag.x0), height: Math.abs(drag.y1 - drag.y0) }} />}
            {!total && <p className="empty-line">{l('Double-click a file in the media list or drag it here', 'Kliknij dwukrotnie plik na liście materiałów albo przeciągnij go tutaj')}</p>}
          </div>
          {range && <div className="range-shade" style={{ left: HEAD + px(range[0]), width: px(range[1] - range[0]) }} />}
          {guide !== null && <div className="guide" style={{ left: HEAD + px(guide) }} />}
          <Playhead left={view.left} />
        </div>
      </div>
    </section>
  )
}

const px2 = (t: number, zoom: number) => (t / TICKS) * zoom
const timecodeLabel = (s: Sequence) => `${s.width}×${s.height} · ${Number((s.rate.num / s.rate.den).toFixed(2))} kl./s`.replace('kl./s', l('fps', 'kl./s'))

/** A linked clip follows the trim of its partner by the same amount. */
function trimmed(c: Clip, d: Extract<Drag, { kind: 'trim' }>, lead: Clip): Clip {
  const speed = c.speed ?? 1
  if (d.edge === 'end') {
    const by = d.t - clipEnd(lead)
    return { ...c, duration: Math.max(1, c.duration + by), sourceIn: c.sourceIn - (c.reverse ? by * speed : 0) }
  }
  const by = d.t - lead.start
  return { ...c, start: c.start + by, duration: Math.max(1, c.duration - by), sourceIn: c.sourceIn + (c.reverse ? 0 : by * speed) }
}

/** Stable handler that always sees the latest state. */
function useCallbackRef<A extends unknown[]>(f: (...a: A) => void) {
  const latest = useRef(f)
  latest.current = f
  return useCallback((...a: A) => latest.current(...a), [])
}

/** Leaves the window when it would run over the track names. */
function Playhead({ left }: { left: number }) {
  const playhead = useUi((u) => u.playhead)
  const zoom = useUi((u) => u.zoom)
  return <div className="playhead" data-testid="playhead" hidden={px2(playhead, zoom) < left - 1} style={{ transform: `translateX(${HEAD + px2(playhead, zoom)}px)` }} />
}

const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600]
function Ruler({ seq, zoom, left, width }: { seq: Sequence; zoom: number; left: number; width: number }) {
  const one = frameTicks(seq.rate) / TICKS
  const frames = [1, 2, 5, 10].map((n) => n * one).filter((s) => s < 0.9)
  const step = [...frames, ...STEPS].find((s) => s * zoom >= 92) ?? 3600
  const parts = step >= 1 ? 5 : Math.min(5, Math.round(step / one))
  const out = []
  for (let i = Math.max(0, Math.floor(left / (step * zoom)) - 1); i * step * zoom < left + width; i++) {
    out.push(
      <span key={i} className="tick" style={{ left: i * step * zoom, width: step * zoom }}>
        <b>{step < 1 ? timecode(seq.rate, i * step * TICKS + 10) : clock(i * step * TICKS).replace(/\.0$/, '')}</b>
        {Array.from({ length: parts - 1 }, (_, k) => (
          <i key={k} style={{ left: `${((k + 1) / parts) * 100}%` }} />
        ))}
      </span>,
    )
  }
  return out
}

function TrackHead({ track, seq }: { track: Track; seq: Sequence }) {
  const editor = useEditor()
  const set = (label: string, patch: object) => void editor.edit(label, { type: 'track.set', trackId: track.id, ...patch })
  const audio = track.kind === 'audio'
  const removable = !track.clips.length && seq.tracks.filter((t) => t.kind === track.kind).length > 1
  return (
    <div className="track-head" style={{ width: HEAD }} onPointerDown={(e) => e.stopPropagation()}>
      <Rename value={track.name} label={l('Track name', 'Nazwa ścieżki')} onCommit={(name) => set('Rename track', { name })} />
      <span className="track-buttons">
        {track.duck && <span className="ducked" title={l('This track gets quieter under others', 'Ta ścieżka cichnie pod innymi')}>↓</span>}
        {audio ? (
          <>
            <button type="button" className={`letter${track.muted ? ' on' : ''}`} aria-pressed={!!track.muted} aria-label={l('Mute', 'Wycisz')} title={l('Mute', 'Wycisz')} onClick={() => set('Mute', { muted: !track.muted })}>
              M
            </button>
            <button type="button" className={`letter solo${track.solo ? ' on' : ''}`} aria-pressed={!!track.solo} aria-label={l('Solo', 'Solo')} title={l('Solo: play only this track', 'Solo: graj tylko tę ścieżkę')} onClick={() => set('Solo', { solo: !track.solo })}>
              S
            </button>
          </>
        ) : (
          <IconButton small icon={track.hidden ? 'eyeOff' : 'eye'} on={!!track.hidden} label={track.hidden ? l('Show track', 'Pokaż ścieżkę') : l('Hide track', 'Ukryj ścieżkę')} onClick={() => set('Visibility', { hidden: !track.hidden })} />
        )}
        <IconButton small icon={track.locked ? 'lock' : 'unlock'} on={!!track.locked} label={track.locked ? l('Unlock track', 'Odblokuj ścieżkę') : l('Lock track', 'Zablokuj ścieżkę')} onClick={() => set('Lock', { locked: !track.locked })} />
        {removable && <IconButton small icon="trash" label={l('Remove empty track', 'Usuń pustą ścieżkę')} onClick={() => void editor.edit('Remove track', { type: 'track.delete', trackId: track.id })} />}
      </span>
    </div>
  )
}

function Toolbar({ zoomTo }: { zoomTo: (z: number) => void }) {
  const editor = useEditor()
  const zoom = useUi((u) => u.zoom)
  const snap = useUi((u) => u.snap)
  const ripple = useUi((u) => u.ripple)
  const range = useUi((u) => u.range)
  const picked = useUi((u) => u.clipIds.length > 0 || !!u.captionId || !!u.annotationId)
  const undo = useShared((s) => s.undo)
  const redo = useShared((s) => s.redo)
  return (
    <div className="toolbar" role="toolbar" aria-label={l('Editing', 'Montaż')}>
      <IconButton icon="undo" label={undo ? `${l('Undo', 'Cofnij')}: ${undo}` : l('Undo', 'Cofnij')} keys="⌘Z" disabled={!undo} onClick={() => editor.travel(true)} />
      <IconButton icon="redo" label={redo ? `${l('Redo', 'Ponów')}: ${redo}` : l('Redo', 'Ponów')} keys="⇧⌘Z" disabled={!redo} onClick={() => editor.travel(false)} />
      <hr />
      <IconButton icon="split" label={l('Split at the playhead', 'Podziel w miejscu głowicy')} keys="S" onClick={() => editor.split()} />
      <IconButton icon="trimStart" label={l('Cut away everything before the playhead', 'Utnij to, co przed głowicą')} keys="Q" onClick={() => editor.trimToPlayhead('start')} />
      <IconButton icon="trimEnd" label={l('Cut away everything after the playhead', 'Utnij to, co za głowicą')} keys="W" onClick={() => editor.trimToPlayhead('end')} />
      <IconButton icon="trash" label={range && !picked ? l('Delete the marked range', 'Usuń zaznaczony zakres') : l('Delete', 'Usuń')} keys="⌫" disabled={!picked && !range} onClick={() => (picked ? editor.remove() : editor.removeRange())} />
      <hr />
      <IconButton icon="text" label={l('Add title', 'Dodaj tytuł')} keys="T" onClick={() => editor.addTitle()} />
      <IconButton icon="shape" label={l('Add shape or background', 'Dodaj kształt lub tło')} onClick={() => editor.addShape()} />
      <IconButton icon="camera" label={l('Add camera over everything', 'Dodaj kamerę nad wszystkim')} keys="V" onClick={() => editor.addCamera()} />
      <IconButton icon="caption" label={l('Add caption', 'Dodaj napis')} keys="C" onClick={() => editor.addCaption()} />
      <button type="button" className="note-button" title={l('Note on this frame or range (M)', 'Uwaga do tej klatki lub zakresu (M)')} onClick={() => editor.beginNote()}>
        <span className="flag" aria-hidden="true" /> {l('Note', 'Uwaga')}
      </button>
      <span className="grow" />
      <button type="button" className="quiet" onClick={() => editor.edit('Add track', { type: 'track.add', kind: 'video' })}>
        + {l('Video track', 'Ścieżka obrazu')}
      </button>
      <button type="button" className="quiet" onClick={() => editor.edit('Add track', { type: 'track.add', kind: 'audio' })}>
        + {l('Audio track', 'Ścieżka dźwięku')}
      </button>
      <hr />
      <IconButton icon="ripple" on={ripple} label={l('Close gaps after deleting and trimming', 'Zamykaj luki po usuwaniu i przycinaniu')} keys="R" onClick={() => editor.ui.set({ ripple: !ripple })} />
      <IconButton icon="magnet" on={snap} label={l('Snap to edges', 'Przyciągaj do krawędzi')} keys="N" onClick={() => editor.ui.set({ snap: !snap })} />
      <IconButton icon="fit" label={l('Show everything', 'Pokaż całość')} keys="⇧Z" onClick={() => editor.fit()} />
      <input type="range" className="zoom" aria-label={l('Zoom', 'Powiększenie')} min={Math.log(MIN_ZOOM)} max={Math.log(MAX_ZOOM)} step={0.01} value={Math.log(zoom)} style={{ '--at': `${((Math.log(zoom) - Math.log(MIN_ZOOM)) / (Math.log(MAX_ZOOM) - Math.log(MIN_ZOOM))) * 100}%` } as object} onChange={(e) => zoomTo(Math.exp(Number(e.target.value)))} />
    </div>
  )
}

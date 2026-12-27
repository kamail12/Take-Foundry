// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, assetOf, boxOf, clipEnd, corner, durationOf, findClip, frameAt, isOpen, pick, timecode, transformAt, type Region, type Transform } from '@takefoundry/editor-client'
import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from 'react'
import { useEditor, useProject, useShared, useUi } from './context.ts'
import { l } from './language.ts'
import { readPicture, type Picture } from './playback.ts'
import { IconButton } from './ui/controls.tsx'

/** Follows the pointer until it is released, wherever it goes. */
export function follow(e: PointerEvent, move: (dx: number, dy: number, e: globalThis.PointerEvent) => void, end: (e: globalThis.PointerEvent, moved: boolean) => void) {
  const [x, y] = [e.clientX, e.clientY]
  let moved = false
  const onMove = (m: globalThis.PointerEvent) => {
    if (!moved && Math.hypot(m.clientX - x, m.clientY - y) < 3) return
    moved = true
    move(m.clientX - x, m.clientY - y, m)
  }
  const onEnd = (m: globalThis.PointerEvent) => {
    removeEventListener('pointermove', onMove)
    removeEventListener('pointerup', onEnd)
    removeEventListener('pointercancel', onEnd)
    end(m, moved && m.type === 'pointerup')
  }
  addEventListener('pointermove', onMove)
  addEventListener('pointerup', onEnd)
  addEventListener('pointercancel', onEnd)
}

const CORNERS = [['nw', -0.5, -0.5], ['ne', 0.5, -0.5], ['se', 0.5, 0.5], ['sw', -0.5, 0.5]] as const
const box = (r: Region) => ({ left: `${r.x * 100}%`, top: `${r.y * 100}%`, width: `${r.w * 100}%`, height: `${r.h * 100}%` })

export function Preview() {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const playhead = useUi((u) => u.playhead)
  const playing = useUi((u) => u.playing)
  const proposalId = useUi((u) => u.proposalId)
  const media = useShared((s) => s.media)
  const stage = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [room, setRoom] = useState({ w: 640, h: 360 })
  const [error, setError] = useState('')
  const loader = useRef({ busy: false, next: null as null | (() => void) })

  useLayoutEffect(() => {
    const el = stage.current!
    const watch = new ResizeObserver(() => setRoom({ w: el.clientWidth - 14, h: el.clientHeight - 14 }))
    watch.observe(el)
    return () => watch.disconnect()
  }, [])
  const k = Math.min(room.w / seq.width, room.h / seq.height)
  const [w, h] = [Math.max(1, Math.floor(seq.width * k)), Math.max(1, Math.floor(seq.height * k))]

  useEffect(() => {
    editor.playback.draw = (pic: Picture) => {
      const c = canvas.current
      if (!c) return
      if (c.width !== pic.w || c.height !== pic.h) [c.width, c.height] = [pic.w, pic.h]
      c.getContext('2d', { alpha: false })!.putImageData(new ImageData(pic.data, pic.w, pic.h), 0, 0)
      c.dataset.frame = String(pic.frame)
    }
  }, [editor])

  // A small picture first, the full size once the playhead rests. Only the newest request counts.
  const frame = frameAt(seq.rate, playhead)
  const prepared = Object.values(media).filter((m) => m.state === 'ready').length
  useEffect(() => {
    if (playing) return
    const box = loader.current
    let live = true
    const load = (size: number) => {
      const go = () => {
        box.busy = true
        editor.client
          .blob('frame', { frame, size, ...(proposalId && { proposal: proposalId }) })
          .then((b) => {
            const pic = readPicture(b)
            if (live && pic) {
              editor.playback.draw(pic)
              if (canvas.current) canvas.current.dataset.revision = String(p.revision)
            }
            setError('')
          })
          .catch((e) => live && setError(e.message))
          .finally(() => {
            box.busy = false
            const next = box.next
            box.next = null
            next?.()
          })
      }
      if (box.busy) box.next = go
      else go()
    }
    const full = Math.min(1920, Math.ceil((Math.max(w, h) * Math.min(devicePixelRatio, 2)) / 160) * 160)
    load(Math.min(960, full))
    const later = full > 960 ? setTimeout(() => load(full), 250) : 0
    return () => {
      live = false
      clearTimeout(later)
    }
  }, [editor, frame, playing, proposalId, p.revision, p.activeSequence, prepared, w, h])

  return (
    <section className="monitor" aria-label={l('Preview', 'Podgląd')}>
      <div className="stage" ref={stage}>
        <div className="picture" style={{ width: w, height: h }}>
          <canvas ref={canvas} data-testid="preview" aria-label={l('Preview of the current frame', 'Podgląd bieżącej klatki')} role="img" />
          {!playing && <Overlay w={w} h={h} />}
          {error && <p className="stage-error">{error}</p>}
        </div>
      </div>
      <TransportBar />
    </section>
  )
}

function Overlay({ w, h }: { w: number; h: number }) {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const playhead = useUi((u) => u.playhead)
  const clipIds = useUi((u) => u.clipIds)
  const annotationId = useUi((u) => u.annotationId)
  const draft = useUi((u) => u.draft)
  const aiming = useUi((u) => u.aiming)
  const drawing = aiming || draft?.drawing
  const reviewing = useUi((u) => !!u.proposalId)
  const [drag, setDrag] = useState<Partial<Transform> | null>(null)
  const [rect, setRect] = useState<Region | null>(null)
  const root = useRef<HTMLDivElement>(null)

  const point = (e: { clientX: number; clientY: number }) => {
    const r = root.current!.getBoundingClientRect()
    const c = (v: number) => Math.min(1, Math.max(0, v))
    return { x: c((e.clientX - r.left) / r.width), y: c((e.clientY - r.top) / r.height) }
  }

  const one = clipIds.length ? clipIds.map((id) => findClip(seq, id)).filter((f) => f?.track.kind === 'video') : []
  const picked = one.length === 1 ? one[0]! : null
  const visible = picked && picked.clip.start <= playhead && playhead < clipEnd(picked.clip) && !picked.track.hidden ? picked.clip : null
  const asset = visible?.content.type === 'media' ? assetOf(p, visible.content.assetId) : undefined
  const placed = visible && boxOf(seq, visible, playhead, asset, drag)

  const down = (e: PointerEvent) => {
    if (e.button !== 0) return
    e.preventDefault()
    const from = point(e)
    if (drawing) {
      follow(
        e,
        (_x, _y, m) => {
          const to = point(m)
          setRect({ x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), w: Math.abs(to.x - from.x), h: Math.abs(to.y - from.y) })
        },
        (m, moved) => {
          const to = point(m)
          const region = { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), w: Math.abs(to.x - from.x), h: Math.abs(to.y - from.y) }
          setRect(null)
          if (!moved || region.w <= 0.01 || region.h <= 0.01) return
          if (!aiming) editor.ui.set({ draft: { ...editor.ui.value.draft!, region, drawing: false } })
          else if (picked) void editor.focus(picked.clip, region)
          else editor.ui.set({ aiming: false })
        },
      )
      return
    }
    const clip = pick(p, seq, playhead, from.x, from.y)
    if (!clip) return editor.select([])
    if (!clipIds.includes(clip.id)) editor.select([clip.id])
    if (reviewing || findClip(seq, clip.id)?.track.locked) return
    const t = transformAt(clip, playhead)
    const at = (dx: number, dy: number) => {
      // The middle of the canvas attracts the picture.
      const near = (v: number, size: number) => (Math.abs(v) * size < 6 ? 0 : Number(v.toFixed(4)))
      return { x: near(t.x + dx / w, w), y: near(t.y + dy / h, h) }
    }
    follow(
      e,
      (dx, dy) => setDrag(at(dx, dy)),
      (m, moved) => {
        if (moved) void editor.setValues('Position', clip, at(m.clientX - e.clientX, m.clientY - e.clientY)).then(() => setDrag(null))
        else setDrag(null)
      },
    )
  }

  const resize = (e: PointerEvent) => {
    e.stopPropagation()
    e.preventDefault()
    const r = root.current!.getBoundingClientRect()
    const [cx, cy] = [r.left + (placed!.cx / seq.width) * r.width, r.top + (placed!.cy / seq.height) * r.height]
    const start = Math.hypot(e.clientX - cx, e.clientY - cy)
    const base = transformAt(visible!, playhead)
    const at = (m: { clientX: number; clientY: number }) => {
      const s = Math.min(50, Math.max(0.02, (base.scale * Math.hypot(m.clientX - cx, m.clientY - cy)) / Math.max(start, 1)))
      return { scale: Math.abs(s - 1) < 0.02 ? 1 : Number(s.toFixed(3)) }
    }
    follow(
      e,
      (_x, _y, m) => setDrag(at(m)),
      (m, moved) => {
        if (moved) void editor.setValues('Scale', visible!, at(m)).then(() => setDrag(null))
        else setDrag(null)
      },
    )
  }

  const notes = (p.annotations ?? []).filter(
    (n) => n.anchor.sequenceId === seq.id && n.placement.region && n.placement.link !== 'detached' && (n.id === annotationId || isOpen(n)) && n.placement.timelineStart <= playhead && playhead < n.placement.timelineEnd,
  )
  const drawn = rect ?? draft?.region
  return (
    <div ref={root} className={`overlay${drawing ? ' drawing' : ''}`} onPointerDown={down}>
      {placed && !draft && !aiming && (
        <div className="handles">
          <svg viewBox={`0 0 ${seq.width} ${seq.height}`} preserveAspectRatio="none" aria-hidden="true">
            <polygon points={CORNERS.map(([, u, v]) => corner(placed, u, v).join()).join(' ')} />
          </svg>
          {!reviewing &&
            CORNERS.map(([name, u, v]) => {
              const [x, y] = corner(placed, u, v)
              return <i key={name} className={name} style={{ left: `${(x / seq.width) * 100}%`, top: `${(y / seq.height) * 100}%` }} onPointerDown={resize} />
            })}
        </div>
      )}
      {notes.map((n) => (
        <button key={n.id} type="button" className={`note-region${n.id === annotationId ? ' chosen' : ''}`} style={box(n.placement.region!)} aria-label={`${l('Note', 'Uwaga')}: ${n.text}`} title={n.text} onPointerDown={(e) => e.stopPropagation()} onClick={() => editor.openNote(n.id)} />
      ))}
      {drawn && <div className="note-region draft" style={box(drawn)} />}
      {drawing && <p className="hint">{aiming ? l('Drag over the part the camera should go to', 'Zaznacz miejsce, na które ma najechać kamera') : l('Drag over the area you mean', 'Zaznacz obszar, o który chodzi')}</p>}
    </div>
  )
}

function TransportBar() {
  const editor = useEditor()
  const seq = activeOf(useProject()!)
  const playhead = useUi((u) => u.playhead)
  const playing = useUi((u) => u.playing)
  const range = useUi((u) => u.range)
  return (
    <div className="transport">
      <span className="time" data-testid="timecode" title={l(`Frame ${frameAt(seq.rate, playhead)}`, `Klatka ${frameAt(seq.rate, playhead)}`)}>
        {timecode(seq.rate, playhead)}
      </span>
      <div className="group">
        <IconButton icon="prev" label={l('Previous cut', 'Poprzednie cięcie')} keys="↑" onClick={() => editor.jump(-1)} />
        <IconButton icon="back" label={l('One frame back', 'Klatka wstecz')} keys="←" onClick={() => editor.step(-1)} />
        <button type="button" className="play" aria-label={playing ? l('Pause', 'Pauza') : l('Play', 'Odtwórz')} title={l('Play or pause (Space)', 'Odtwórz lub zatrzymaj (spacja)')} onClick={() => editor.playback.toggle()}>
          <PlayGlyph playing={playing} />
        </button>
        <IconButton icon="forward" label={l('One frame forward', 'Klatka naprzód')} keys="→" onClick={() => editor.step(1)} />
        <IconButton icon="next" label={l('Next cut', 'Następne cięcie')} keys="↓" onClick={() => editor.jump(1)} />
      </div>
      <div className="group">
        <button type="button" className="mark" title={l('Mark the start of a range (I)', 'Zaznacz początek zakresu (I)')} onClick={() => editor.mark('in')}>
          I
        </button>
        <button type="button" className="mark" title={l('Mark the end of a range (O)', 'Zaznacz koniec zakresu (O)')} onClick={() => editor.mark('out')}>
          O
        </button>
        {range && <IconButton icon="close" small label={l('Clear the range', 'Usuń zaznaczenie zakresu')} keys="X" onClick={() => editor.ui.set({ range: null })} />}
      </div>
      <span className="time dim">{timecode(seq.rate, durationOf(seq))}</span>
    </div>
  )
}

const PlayGlyph = ({ playing }: { playing: boolean }) => (
  <svg width="20" height="20" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
    {playing ? <path d="M5 3.5h3.5v13H5zM11.5 3.5H15v13h-3.5z" /> : <path d="M5.5 3 16.5 10 5.5 17z" />}
  </svg>
)

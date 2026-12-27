// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { TICKS, activeOf, assetIdOf, assetOf, clock, keyTimes, roundToFrame, type Clip, type Track } from '@takefoundry/editor-client'
import { memo, useEffect, useRef, useState, useSyncExternalStore, type PointerEvent } from 'react'
import { nameOf } from '../changes.ts'
import { useEditor, useProject } from '../context.ts'
import { l } from '../language.ts'
import { follow } from '../Preview.tsx'
import { paintThumbs, paintWave } from './paint.ts'

const CHUNK = 512

type Props = {
  clip: Clip
  track: Track
  zoom: number
  height: number
  left: number
  right: number
  selected: boolean
  ghost?: 'ok' | 'bad' | undefined
  onDown: (e: PointerEvent, clip: Clip, track: Track, edge: 'start' | 'end' | null) => void
}

/** A clip on the timeline. Only the part near the window is painted, however long the clip is. */
export const ClipView = memo(function ClipView({ clip, track, zoom, height, left, right, selected, ghost, onDown }: Props) {
  const editor = useEditor()
  const p = useProject()!
  const asset = assetOf(p, assetIdOf(clip))
  const px = (t: number) => (t / TICKS) * zoom
  const [x, width] = [px(clip.start), Math.max(2, px(clip.duration))]
  const name = clip.content.type === 'text' ? clip.content.text.split('\n')[0]! : nameOf(p, clip)
  const speed = clip.speed ?? 1
  const from = Math.max(0, Math.floor((left - x) / CHUNK) * CHUNK)
  const to = Math.min(width, Math.ceil((right - x) / CHUNK) * CHUNK)
  const kind = { text: 'title', solid: 'shape', adjust: 'camera', media: track.kind }[clip.content.type]
  const label = `${name}, ${clock(clip.start)}–${clock(clip.start + clip.duration)}`
  return (
    <div
      className={`clip ${kind}${selected ? ' selected' : ''}${ghost ? ` ghost ${ghost}` : ''}${track.hidden || track.muted ? ' off' : ''}`}
      data-clip={clip.id}
      style={{ transform: `translateX(${x}px)`, width, height }}
      role="button"
      tabIndex={0}
      aria-label={label}
      aria-pressed={selected}
      title={label}
      onPointerDown={(e) => {
        const box = e.currentTarget.getBoundingClientRect()
        const grip = Math.min(8, width / 4)
        const at = e.clientX - box.left
        onDown(e, clip, track, at < grip ? 'start' : at > box.width - grip ? 'end' : null)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') editor.select(editor.linked([clip.id]), e.shiftKey)
      }}
    >
      {asset && to > from && <Strip clip={clip} kind={track.kind} from={from} width={to - from} height={height} zoom={zoom} />}
      <span className="clip-name" style={{ left: Math.max(6, left - x + 6) }}>
        {name}
        {(speed !== 1 || clip.reverse) && <em>{speed === 0 ? l('still', 'stop-klatka') : `${clip.reverse ? '−' : ''}${Number(speed.toFixed(2))}×`}</em>}
        {!!clip.gainDb && track.kind === 'audio' && <em>{`${clip.gainDb > 0 ? '+' : ''}${clip.gainDb} dB`}</em>}
      </span>
      {!!clip.fadeIn && <i className="fade in" style={{ width: px(clip.fadeIn) }} />}
      {!!clip.fadeOut && <i className="fade out" style={{ width: px(clip.fadeOut) }} />}
      {!!clip.motion?.length && <Keys clip={clip} px={px} from={left - x} to={right - x} locked={!!track.locked} />}
    </div>
  )
})

/** Diamonds where the clip has keyframes. Dragging one moves every key of that moment. */
function Keys({ clip, px, from, to, locked }: { clip: Clip; px: (t: number) => number; from: number; to: number; locked: boolean }) {
  const editor = useEditor()
  const { rate } = activeOf(useProject()!)
  const [drag, setDrag] = useState<{ key: number; at: number } | null>(null)
  const down = (e: PointerEvent, key: number) => {
    if (e.button !== 0) return
    e.stopPropagation()
    editor.select(editor.linked([clip.id]))
    editor.seek(clip.start + key)
    if (locked || editor.ui.value.proposalId) return
    const at = (dx: number) => Math.min(clip.duration, Math.max(0, roundToFrame(rate, key + dx / px(1))))
    follow(
      e,
      (dx) => setDrag({ key, at: at(dx) }),
      (m, moved) => {
        const to = at(m.clientX - e.clientX)
        if (moved && to !== key) void editor.moveKeys(clip, key, to)?.then(() => setDrag(null))
        else setDrag(null)
      },
    )
  }
  // Many keys on a few pixels, for example a shaking camera, are drawn as one row without gaps.
  let last = -Infinity
  return keyTimes(clip).map((k) => {
    const x = px(drag?.key === k ? drag.at : k)
    if (x < from - 10 || x > to + 10 || x - last < 3) return null
    last = x
    return <i key={k} className="key-mark" style={{ left: x }} title={`${l('Keyframe', 'Klucz')} ${clock(clip.start + k)}`} onPointerDown={(e) => down(e, k)} />
  })
}

function Strip({ clip, kind, from, width, height, zoom }: { clip: Clip; kind: 'video' | 'audio'; from: number; width: number; height: number; zoom: number }) {
  const { media } = useEditor()
  const p = useProject()!
  const id = assetIdOf(clip)!
  const version = useSyncExternalStore(media.loaded.subscribe, () => media.loaded.value.version)
  const canvas = useRef<HTMLCanvasElement>(null)
  const sheet = kind === 'video' ? media.sheet(id) : null
  const peaks = kind === 'audio' ? media.waveform(id) : null
  const { sourceIn, gainDb, speed, reverse, duration } = clip
  useEffect(() => {
    const el = canvas.current!
    const scale = Math.min(2, devicePixelRatio)
    el.width = Math.ceil(width * scale)
    el.height = Math.ceil(height * scale)
    const c = el.getContext('2d')!
    c.scale(scale, scale)
    if (peaks) paintWave(c, clip, peaks, from, width, height, zoom, getComputedStyle(el).color)
    if (sheet && p.sheets[id]) paintThumbs(c, clip, sheet, p.sheets[id], from, width, height, zoom)
    // The clip object changes with every revision, only these values affect the picture.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version, peaks, sheet, sourceIn, gainDb, speed, reverse, reverse && duration, from, width, height, zoom])
  return <canvas ref={canvas} className="strip" style={{ left: from, width, height }} aria-hidden="true" />
}

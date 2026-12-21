import { useLayoutEffect, useRef, useState, type PointerEvent } from 'react'
import { frameAt, ruler } from './timeline.ts'
import type { Controller } from './useStudio.ts'

export function useTimeline({ frame, total, fps, seek }: Controller) {
  const viewport = useRef<HTMLDivElement>(null)
  const [width, resize] = useState(0)
  const [left, setLeft] = useState(0)
  const [group, openGroup] = useState<number>()
  const [level, setLevel] = useState(0)
  const [hover, setHover] = useState<number>()
  const zoom = 2 ** level
  const length = width * zoom
  const percent = (f: number) => (f / total) * 100 + '%'
  const pixels = (f: number) => (f / total) * length
  const clampStamp = (at: number) => Math.max(left + 34, Math.min(left + width - 34, pixels(at)))
  const playVisible = pixels(frame) >= left && pixels(frame) <= left + width
  const hoverX = hover === undefined ? undefined : clampStamp(hover)
  const playX = clampStamp(frame)
  const displayHover = hoverX !== undefined && (!playVisible || Math.abs(playX - hoverX) > 78)
  const prevLength = useRef(0)

  useLayoutEffect(() => {
    const el = viewport.current!
    resize(el.clientWidth)
    const observer = new ResizeObserver(() => resize(el.clientWidth))
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  useLayoutEffect(() => {
    const el = viewport.current!
    const x = pixels(frame)
    if (prevLength.current !== length) {
      el.scrollLeft = x - width / 2
      prevLength.current = length
    } else if (x < el.scrollLeft || x > el.scrollLeft + width - 1) {
      el.scrollLeft = x - width / 2
    }
    setLeft(el.scrollLeft)
  }, [frame, length, width])
  function onScroll() {
    setLeft(viewport.current!.scrollLeft)
    setHover(undefined)
  }

  function track(event: PointerEvent<HTMLInputElement>) {
    const el = event.currentTarget
    const bounds = el.getBoundingClientRect()
    const at = frameAt(event.clientX - bounds.left, bounds.width, total)
    if (el.hasPointerCapture(event.pointerId)) {
      seek(at)
      setHover(undefined)
    } else if (event.pointerType === 'mouse') setHover(at)
  }
  function start(event: PointerEvent<HTMLInputElement>) {
    if (event.button !== 0 || !event.isPrimary) return
    event.preventDefault()
    const el = event.currentTarget
    el.focus({ preventScroll: true })
    el.setPointerCapture(event.pointerId)
    track(event)
  }
  return {
    viewport,
    group,
    openGroup,
    groupX: (at: number) => Math.max(left + 115, Math.min(left + width - 115, pixels(at))),
    zoom,
    level,
    setLevel,
    percent,
    pixels,
    hover,
    displayHover,
    playX,
    hoverX,
    playVisible,
    onScroll,
    ticks: ruler(total, fps, length).map((t) => {
      const half = t.label.length > 5 ? 25 : 17
      const x = Math.max(half, Math.min(length - half, pixels(t.frame)))
      const covered =
        x - half < left ||
        x + half > left + width ||
        (playVisible && Math.abs(playX - x) < half + 40) ||
        (displayHover && Math.abs(hoverX - x) < half + 40)
      return { ...t, covered }
    }),
    start,
    track,
    leave: () => setHover(undefined),
  }
}

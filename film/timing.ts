// Integral of a smooth acceleration ramp, followed by a constant angular speed.
// Mirror it for braking so the rig never stops just because a new file begins.
export function sweep(t: number, start: number, end: number, ramp: number) {
  const d = end - start
  const u = Math.max(0, Math.min(d, t - start))
  const fromEdge = Math.min(u, d - u)
  const k = fromEdge / ramp
  const travel = k < 1 ? ramp * k ** 3 * (1 - 0.5 * k) : fromEdge - ramp / 2
  return u < d / 2 ? travel / (d - ramp) : 1 - travel / (d - ramp)
}

// Keep the clock running at 1x at both joins. Only the extra (or missing)
// travel is eased in and out. Limiting the ramp by both spans keeps time
// moving forward even when stretching a short shot to its maximum length.
export function retime(seconds: number, duration: number, span: number) {
  if (seconds <= 0) return 0
  if (seconds >= duration) return span
  if (duration === span) return seconds
  if (seconds === duration / 2) return span / 2
  const ramp = Math.min(duration, span) * 0.2
  return seconds + (span - duration) * sweep(seconds, 0, duration, ramp)
}

// Coordinates on the authored path, independent of the edit timeline.
export const route: Record<string, [number, number]> = {
  approach: [0, 3],
  wave: [3, 13],
  exit: [13, 16],
  pier: [16, 21],
  farewell: [21, 29],
}

// Locate an event on the edit timeline using the same clock as the renderer.
export function cueTime(id: string, duration: number, offset: number) {
  const [start, end] = route[id]
  const span = end - start
  if (span === duration) return offset
  let low = 0,
    high = duration
  while (high - low > 1e-8) {
    const mid = (low + high) / 2
    if (retime(mid, duration, span) < offset) low = mid
    else high = mid
  }
  return (low + high) / 2
}

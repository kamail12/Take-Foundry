import type { Settings } from '../server/project.ts'
import { retime, route } from './timing.ts'

export function ease(value: number) {
  const u = Math.max(0, Math.min(1, value))
  return u * u * (3 - 2 * u)
}

export function pose(id: string, frame: number, fps: number, v: Settings) {
  const continuous = v.camera === 'continuous'
  const [start, end] = route[id]
  const span = end - start
  const duration = v.duration ?? (id === 'wave' ? 4 : span)
  const seconds = continuous ? retime(frame / fps, duration, span) : frame / fps
  const t = seconds + (id === 'exit' && !v.convoy && !continuous ? 7 : start)
  const progress = id === 'wave' ? seconds / (continuous ? span : duration) : id === 'approach' ? 0 : 1
  const formation = v.convoy || continuous ? ease((progress - 0.45) / 0.4) : 0
  const x = 1.32 * formation
  const docking = id === 'farewell' ? 1 : id === 'pier' ? Math.min(seconds / 5, 1) : 0
  let z = 20 - 2.25 * t
  if (id === 'wave') z = 13.25 - 9 * progress
  if (id === 'exit') z = 4.25 - seconds * 2.25
  if (id === 'pier' || id === 'farewell') z = -2.5 - 11.25 * (docking - docking ** 2 / 2)
  // Blend sailing speed through both boundaries while preserving the original endpoints.
  if (continuous) {
    if (id === 'approach') z -= 0.6 * seconds * (1 - seconds / 3)
    if (id === 'wave') z -= 7.5 * progress * (1 - progress) * (1 - 2 * progress)
    if (id === 'exit') z += 0.6 * seconds * (1 - seconds / 3) ** 2
  }
  const crest = 4.8 * (t - 4.76)
  const height =
    0.09 * Math.sin(z * 1.35 + t * 2 + x * 0.42) +
    0.07 * Math.sin(t * 3 + z * 0.55 + x * 1.6) +
    v.wave * 0.86 * Math.exp(-((x - crest) ** 2) * 0.27)
  const dt = t - 5
  const roll =
    0.036 * Math.sin(t * 3.1) -
    ((v.roll * Math.PI) / 180) * Math.cos(dt * 4.8) * Math.exp(-dt * dt * (dt < 0 ? 5 : 1.55))
  return { t, x, z, crest, height, roll, progress, formation, docking }
}

export function escortPose({ progress, t, crest, z: lead, formation }: ReturnType<typeof pose>, v: Settings) {
  const join = ease((progress - 0.0167) / 0.82)
  const turn = v.convoy || v.camera === 'continuous' ? 0 : Math.max(0, (progress - 0.75) / 0.25)
  const x = -3.15 - 0.6 * (1 - join) - 4.5 * turn * turn + 1.83 * formation
  const yaw = Math.atan(4 * turn) - 0.05 * (1 - formation) - 0.14 * Math.sin(formation * Math.PI)
  const z = lead + 13.5 - 13.25 * join
  const d = x - crest + 0.27 * Math.sin(z * 1.6 + t)
  const height =
    0.09 * Math.sin(z * 1.35 + t * 2 + x * 0.42) +
    0.07 * Math.sin(t * 3 + z * 0.55 + x * 1.6) +
    0.86 * v.wave * Math.exp(-d * d * 0.27)
  return { x, z, height, yaw, roll: 0.05 * Math.sin(t * 3.1 + x) - 0.17 * Math.exp(-d * d * 0.22) }
}

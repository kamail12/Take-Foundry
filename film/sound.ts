// Bells, plucked strings, a low engine pulse and filtered surf share the film clock.
const melody = [
  [0, 196],
  [0.46, 293.66],
  [0.93, 369.99],
  [1.4, 440],
  [1.86, 587.33],
  [2.8, 369.99],
  [3.26, 329.63],
  [3.73, 246.94],
  [4.2, 146.83],
  [5.6, 220],
  [6.06, 293.66],
  [6.53, 369.99],
  [7, 392],
  [7.46, 493.88],
  [7.93, 587.33],
  [8.4, 783.99],
  [8.4, 196],
  [8.86, 392],
]
// Bridge the extra sailing time and land on the same cadence at the exit cut.
const bridge = [392, 493.88, 587.33, 293.66, 493.88, 440, 369.99, 293.66, 196, 329.63, 392, 293.66, 246.94]
function score(extra: number) {
  if (extra <= 0) return melody
  const notes = melody.filter(([on]) => on < 5.6)
  for (let i = 0; i < extra * 2 - 0.1; i++) notes.push([5.6 + i * 0.5, bridge[i % bridge.length]])
  return notes.concat(melody.filter(([on]) => on >= 5.6).map(([on, hz]) => [on + extra, hz]))
}
const rate = 48000,
  tau = Math.PI * 2
export type AudioCues = { impact?: number; farewell?: number; red?: number; blue?: number }
export function soundtrack(
  start: number,
  duration: number,
  total: number,
  bells = false,
  calm = false,
  { impact: hit, farewell, red }: AudioCues = { impact: 4.9 }
) {
  const cues = score(total - 10)
  const pcm = Buffer.alloc(duration * rate * 4),
    scorePcm = Buffer.alloc(pcm.length),
    effectsPcm = Buffer.alloc(pcm.length),
    peaks: number[] = []
  let seed = 127,
    low = 0,
    air = 0
  for (let i = 0; i < duration * rate; i++) {
    const t = start + i / rate
    let music = 0
    for (const [on, hz] of cues) {
      const u = t - on
      if (u < 0 || u > 3) continue
      const phase = tau * hz * u * (bells ? 1.5 : 1)
      music +=
        0.115 *
        (Math.sin(phase) + 0.27 * Math.sin(phase * 2.003) + 0.09 * Math.sin(phase * 3.99)) *
        Math.min(1, u * 95) *
        Math.exp((bells ? -4 : -2.2) * u)
    }
    seed = (Math.imul(seed, 1664525) + 1013904223) | 0
    const noise = seed / 2147483648
    low += 0.032 * (noise - low)
    air += 0.36 * (noise - air)
    const impact = hit === undefined ? 0 : Math.exp(-((t - hit) ** 2) * 3)
    const surf = (0.085 + 0.035 * Math.cos(t * 4) + 0.48 * impact) * (low * 1.6 + 0.24 * air)
    const motor = 0.049 * Math.sin(tau * 62 * t + 0.35 * Math.sin(15 * t)) * (0.8 + 0.32 * Math.sin(50 * t))
    const gain = Math.max(0, Math.min(1, t * 5, (total - t) * 1.6))
    const k = Math.floor(i / 1600)
    for (const ch of [0, 1]) {
      const dock = farewell === undefined ? 0 : Math.min(1, Math.max(0, t - farewell + 1))
      const duck = red === undefined ? 0 : Math.min(1, Math.max(0, (t - red + 0.7) * 2))
      const scoreSample = gain * music * (ch ? 0.93 : 1) * (1 - 0.71 * duck)
      const fxSample = gain * (surf * (ch ? 0.83 : 1) * (1 - 0.6 * dock) + (calm ? 0 : motor * (1 - dock)))
      const sample = scoreSample + fxSample
      scorePcm.writeInt16LE(Math.round(30000 * Math.tanh(scoreSample)), 4 * i + 2 * ch)
      effectsPcm.writeInt16LE(Math.round(30000 * Math.tanh(fxSample)), 4 * i + 2 * ch)
      peaks[k] = Math.max(peaks[k] ?? 0, Math.abs(sample))
      pcm.writeInt16LE(Math.round(30000 * Math.tanh(sample)), 4 * i + 2 * ch)
    }
  }
  return { pcm, music: scorePcm, effects: effectsPcm, peaks: peaks.map((x) => +x.toFixed(3)) }
}

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { TICKS, type Clip, type Sheet } from '@takefoundry/editor-client'

/** Source time that plays at a distance from the start of the clip. */
function sourceAt(clip: Clip, t: number) {
  const speed = clip.speed ?? 1
  return clip.sourceIn + (clip.reverse ? clip.duration - t : t) * speed
}

/** Draws the part of a clip between `from` and `from + width` pixels. */
export function paintWave(c: CanvasRenderingContext2D, clip: Clip, peaks: Uint8Array, from: number, width: number, height: number, zoom: number, color: string) {
  c.fillStyle = color
  const middle = height / 2
  const gain = 10 ** ((clip.gainDb ?? 0) / 20)
  // Peaks come a hundred per second.
  const at = (x: number) => Math.floor((sourceAt(clip, (x / zoom) * TICKS) / TICKS) * 100)
  c.beginPath()
  for (let x = 0; x < width; x++) {
    const ends = [at(from + x), at(from + x + 1)]
    const a = Math.max(0, Math.min(...ends))
    const b = Math.max(a + 1, ...ends)
    let peak = 0
    // Far out, a handful of samples per pixel tells the same story.
    const step = Math.max(1, Math.floor((b - a) / 24))
    for (let i = a; i < b && i < peaks.length; i += step) peak = Math.max(peak, peaks[i]!)
    const h = Math.max(0.5, Math.min(1, (peak / 255) * gain) * (middle - 1))
    c.rect(x, middle - h, 1, h * 2)
  }
  c.fill()
}

export function paintThumbs(c: CanvasRenderingContext2D, clip: Clip, image: ImageBitmap, sheet: Sheet, from: number, width: number, height: number, zoom: number) {
  const w = (sheet.width / sheet.height) * height
  for (let i = Math.floor(from / w); i * w < from + width; i++) {
    const t = sourceAt(clip, ((i + 0.5) * w * TICKS) / zoom)
    const n = sheet.count === 1 ? 0 : Math.min(sheet.count - 1, Math.max(0, Math.floor(t / sheet.interval)))
    c.drawImage(image, (n % sheet.columns) * sheet.width, Math.floor(n / sheet.columns) * sheet.height, sheet.width, sheet.height, i * w - from, 0, w, height)
  }
}

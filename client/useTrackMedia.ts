import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { envelope } from './timeline.ts'
import { media } from './useStudio.ts'

// A fixed display gain across clips preserves the relative loudness of the cut.
function pathFor(peaks: number[]) {
  const edge = peaks.map((v) => Math.min(19, v * 57).toFixed(2))
  const upper = edge.map((y, i) => i + ',-' + y)
  const lower = edge.map((y, i) => i + ',' + y).reverse()
  return 'M' + upper.join(' ') + ' ' + lower.join(' ') + 'Z'
}

export function useWaveform(file: string | undefined, width: number, peaks?: number[]) {
  const [channels, setChannels] = useState<Float32Array[]>()
  useEffect(() => {
    if (!file) return
    const request = new AbortController()
    async function read(audio: string) {
      const res = await fetch(media(audio), { signal: request.signal })
      const decoder = new OfflineAudioContext(2, 1, 48000)
      const buffer = await decoder.decodeAudioData(await res.arrayBuffer())
      if (!request.signal.aborted)
        setChannels(Array.from({ length: buffer.numberOfChannels }, (_, i) => buffer.getChannelData(i)))
    }
    // The stored peaks remain available while decoding or if WAV decoding is unsupported.
    void read(file).catch(() => {})
    return () => request.abort()
  }, [file])
  const columns = Math.max(2, Math.round(width * 1.5))
  const detailed = useMemo(() => channels && pathFor(envelope(channels, columns)), [channels, columns])
  if (detailed) return { d: detailed, units: columns - 1 }
  if (peaks) return { d: pathFor(peaks), units: peaks.length - 1 }
}

// Keep the sheet for this take across zoom changes. At 1x the existing review images suffice.
export function useFilmstrip(file: string | undefined, frames: number, columns: number) {
  const ref = useRef<HTMLCanvasElement>(null)
  const [sheet, setSheet] = useState<HTMLImageElement>()
  const needed = columns > 0
  useEffect(() => {
    if (!file || !needed || sheet) return
    const image = new Image()
    image.onload = () => setSheet(image)
    image.src = '/timeline/' + file.replace(/\.mp4$/, '.jpg')
    return () => {
      image.onload = null
    }
  }, [file, needed, sheet])

  useLayoutEffect(() => {
    const canvas = ref.current
    if (!canvas || !sheet || !columns) return
    const w = sheet.naturalWidth / 12,
      h = sheet.naturalHeight / Math.ceil(frames / 12)
    canvas.width = w * columns
    canvas.height = h
    const ctx = canvas.getContext('2d')!
    for (let i = 0; i < columns; i++) {
      const frame = Math.floor(((i + 0.5) * frames) / columns)
      ctx.drawImage(sheet, (frame % 12) * w, Math.floor(frame / 12) * h, w, h, i * w, 0, w, h)
    }
    canvas.hidden = false
  }, [sheet, frames, columns])
  return ref
}

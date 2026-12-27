// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { TICKS, durationOf, frameAt, frameStart } from '@takefoundry/editor-client'
import type { Editor } from './editor.ts'

export type Picture = { frame: number; w: number; h: number; data: Uint8ClampedArray<ArrayBuffer> }

export function readPicture(b: ArrayBuffer): Picture | null {
  if (b.byteLength < 16) return null
  const v = new DataView(b)
  return { frame: Number(v.getBigInt64(0, true)), w: v.getUint32(8, true), h: v.getUint32(12, true), data: new Uint8ClampedArray(b, 16) }
}

const RATE = 48_000
const CHUNK = RATE / 2
const AHEAD = 1.5
/** Pictures fetched ahead of the sound. */
const BUFFER = 3

/** Sound is the clock. Pictures are fetched for the moment that is being heard, late ones are skipped. */
export class Playback {
  /** The preview canvas registers itself here. */
  draw: (p: Picture) => void = () => {}
  size = 960
  /** Frames drawn and skipped since playback started, for measurements. */
  stats = { drawn: 0, skipped: 0, started: 0 }
  private editor: Editor
  private audio: AudioContext | null = null
  private run = 0
  private nodes = new Set<AudioBufferSourceNode>()

  constructor(editor: Editor) {
    this.editor = editor
  }

  toggle(speed = 1) {
    if (this.editor.ui.value.playing && this.editor.ui.value.speed === speed) this.stop()
    else void this.play(speed)
  }

  stop() {
    if (!this.editor.ui.value.playing) return
    this.halt()
    this.editor.ui.set({ playing: false, speed: 1 })
    this.editor.client.call('stop').catch(() => {})
  }
  /** The cut changed or the playhead was moved while playing. */
  restart() {
    if (this.editor.ui.value.playing) void this.play(this.editor.ui.value.speed)
  }
  refresh() {
    this.restart()
  }

  private halt() {
    this.run++
    this.nodes.forEach((n) => n.stop())
    this.nodes.clear()
  }

  async play(speed: number) {
    const { editor } = this
    const seq = editor.seq
    if (!seq || editor.ui.value.proposal) return
    this.halt()
    const run = this.run
    const end = durationOf(seq)
    if (!end) return
    // Pressing play at the very end starts over.
    const from = editor.ui.value.playhead >= end - frameStart(seq.rate, 1) ? 0 : editor.ui.value.playhead
    editor.ui.set({ playing: true, speed, playhead: from })
    const audio = (this.audio ??= new AudioContext({ sampleRate: RATE, latencyHint: 'interactive' }))
    const first = frameAt(seq.rate, from)
    try {
      const [player] = await Promise.all([editor.client.call('play', { from: first, size: this.size }), audio.resume()])
      if (run !== this.run) return
      const zero = (from / TICKS) * RATE
      const pcm = (n: number) => editor.client.blob('pcm', { from: Math.round(zero + n * CHUNK), len: CHUNK }).then((b) => new Float32Array(b))
      const opening = await pcm(0)
      if (run !== this.run) return
      const begin = audio.currentTime + 0.06
      this.stats = { drawn: 0, skipped: 0, started: performance.now() }
      const schedule = (samples: Float32Array, n: number) => {
        const buffer = audio.createBuffer(2, CHUNK, RATE)
        const [left, right] = [buffer.getChannelData(0), buffer.getChannelData(1)]
        for (let i = 0; i < CHUNK; i++) {
          left[i] = samples[i * 2]!
          right[i] = samples[i * 2 + 1]!
        }
        const node = audio.createBufferSource()
        node.buffer = buffer
        node.playbackRate.value = speed
        node.connect(audio.destination)
        node.onended = () => this.nodes.delete(node)
        this.nodes.add(node)
        node.start(begin + (n * CHUNK) / RATE / speed)
      }
      schedule(opening, 0)
      void this.sound(run, audio, begin, speed, pcm, schedule)
      this.picture(run, audio, begin, speed, from, end, player.player)
    } catch (e) {
      if (run === this.run) {
        this.stop()
        editor.fail(e)
      }
    }
  }

  private async sound(run: number, audio: AudioContext, begin: number, speed: number, pcm: (n: number) => Promise<Float32Array>, schedule: (s: Float32Array, n: number) => void) {
    for (let n = 1; run === this.run; ) {
      if (begin + (n * CHUNK) / RATE / speed - audio.currentTime > AHEAD) {
        await new Promise((r) => setTimeout(r, 60))
        continue
      }
      const samples = await pcm(n).catch(() => null)
      if (run !== this.run) return
      if (samples) schedule(samples, n)
      n++
    }
  }

  private picture(run: number, audio: AudioContext, begin: number, speed: number, from: number, end: number, player: string) {
    const { editor, stats } = this
    const rate = editor.seq!.rate
    const latency = audio.outputLatency || audio.baseLatency || 0
    const last = frameAt(rate, end) - 1
    const step = Math.max(1, Math.round(speed))
    // Pictures wait here until the sound reaches them, so one slow answer does not cost a frame.
    const waiting: Picture[] = []
    let received = -1
    let shown = -1
    let busy = false
    const fetch = (now: number) => {
      const frame = Math.max(received + step, now)
      if (busy || waiting.length >= BUFFER || frame > last) return
      busy = true
      editor.client.blob('due', { player, frame }).then(
        (b) => {
          busy = false
          const p = readPicture(b)
          if (run !== this.run || !p) return
          received = p.frame
          waiting.push(p)
          fetch(now)
        },
        () => (busy = false),
      )
    }
    // The sound clock moves in steps longer than a frame. The window's clock is even, so it carries the
    // time and is kept in line with the latest step of the sound.
    let offset = -Infinity
    const tick = (now: number) => {
      if (run !== this.run) return
      const seen = audio.currentTime - now / 1000
      offset = seen > offset || offset - seen > 0.1 ? seen : offset + (seen - offset) * 0.01
      const heard = Math.max(0, now / 1000 + offset - latency - begin) * speed
      const at = from + heard * TICKS
      if (at >= end) {
        this.halt()
        editor.ui.set({ playing: false, speed: 1, playhead: frameStart(rate, Math.max(0, last)) })
        return
      }
      const frame = frameAt(rate, at)
      editor.ui.set({ playhead: frameStart(rate, frame) })
      // One frame late is invisible, a missing one is not. Only older pictures are dropped.
      let due = waiting[0] && waiting[0].frame <= frame ? waiting.shift() : undefined
      while (waiting[0] && waiting[0].frame < frame) due = waiting.shift()
      if (due) {
        if (stats.drawn) stats.skipped += Math.max(0, due.frame - shown - step)
        stats.drawn++
        shown = due.frame
        this.draw(due)
      }
      fetch(frame)
      requestAnimationFrame(tick)
    }
    requestAnimationFrame(tick)
  }
}

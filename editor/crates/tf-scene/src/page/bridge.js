// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Runs before the code of a scene. Takes over the clock, chance and the console, calls the scene
// once per frame and hands every picture to the program.
;((order) => {
  'use strict'
  const { width, height, fps, frames, page, stills } = order
  const tick = 1000 / fps
  const real = { fetch: window.fetch.bind(window), timer: window.setTimeout.bind(window), import: (n) => import(n) }
  const post = async (url, body) => {
    const r = await real.fetch(url, { method: 'POST', body })
    if (!r.ok) throw new Error(await r.text())
  }

  // Console, kept short so that a chatty scene costs nothing.
  let lines = 0
  const show = (v) => {
    if (v instanceof Error) return `${v.name}: ${v.message}`
    if (typeof v !== 'object' || v === null) return String(v)
    try {
      return JSON.stringify(v)
    } catch {
      return String(v)
    }
  }
  const log = (kind, args) => {
    if (lines++ < 200) post('/log', `${kind === 'log' ? '' : `${kind}: `}${args.map(show).join(' ')}`.slice(0, 2000)).catch(() => {})
  }
  for (const kind of ['log', 'info', 'debug', 'warn', 'error']) console[kind] = (...args) => log(kind === 'info' || kind === 'debug' ? 'log' : kind, args)

  let over = false
  const fail = (e, at) => {
    if (over) return
    over = true
    const where = { file: e?.sourceURL ?? at?.filename, line: e?.line ?? at?.lineno, column: e?.column ?? at?.colno }
    post('/failed', JSON.stringify({ message: show(e), ...where, stack: typeof e?.stack === 'string' ? e.stack.split('\n').slice(0, 6).join('\n') : undefined }))
  }
  window.addEventListener('error', (e) => {
    if (e.target && e.target !== window) return fail(new Error(`Cannot load ${e.target.src ?? e.target.href}`))
    fail(e.error ?? e.message, e)
  }, true)
  window.addEventListener('unhandledrejection', (e) => fail(e.reason))

  // Chance that repeats: the same scene gives the same film.
  let state = (Number(order.params?.seed ?? 1) * 2654435761) >>> 0
  const random = () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = Math.imul(state ^ (state >>> 15), 1 | state)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
  Math.random = random

  // Time only passes from frame to frame.
  let clock = 0
  let playing = false
  let ids = 0
  const epoch = Date.UTC(2025, 0, 1)
  const Clock = Date
  window.Date = class Date extends Clock {
    constructor(...a) {
      if (a.length) super(...a)
      else super(epoch + clock)
    }
    static now() {
      return epoch + clock
    }
  }
  performance.now = () => clock
  const channel = new MessageChannel()
  const waiting = []
  channel.port1.onmessage = () => waiting.shift()?.()
  /** As soon as possible. The timers of a page without a window are slow. */
  const soon = (f) => {
    waiting.push(f)
    channel.port2.postMessage(0)
  }
  const timers = new Map()
  let calls = new Map()
  const later = (f, delay, args, every) => {
    const id = ++ids
    const run = typeof f === 'function' ? () => f(...args) : () => (0, eval)(f)
    // While a module sets itself up nothing moves the clock, so a wait must not be a real one.
    if (!every && !playing && (!page || !(delay > 4))) {
      timers.set(id, null)
      soon(() => timers.delete(id) && run())
    } else timers.set(id, { at: clock + Math.max(delay || 0, 1), every: every ? Math.max(delay || 0, 1) : 0, run })
    return id
  }
  window.setTimeout = (f, delay, ...args) => later(f, delay, args, false)
  window.setInterval = (f, delay, ...args) => later(f, delay, args, true)
  window.clearTimeout = window.clearInterval = (id) => void timers.delete(id)
  window.requestAnimationFrame = (f) => {
    calls.set(++ids, f)
    if (!playing && !page) soon(() => playing || pump())
    return ids
  }
  window.cancelAnimationFrame = (id) => void calls.delete(id)
  window.requestIdleCallback = (f) => window.setTimeout(() => f({ didTimeout: false, timeRemaining: () => 10 }), 0)
  delete window.RTCPeerConnection

  const pump = () => {
    const list = calls
    calls = new Map()
    for (const f of list.values()) f(clock)
  }
  const ring = () => {
    for (let n = 0; n < 100000; n++) {
      let next = null
      for (const [id, t] of timers) if (t && t.at <= clock && (!next || t.at < next[1].at)) next = [id, t]
      if (!next) return
      const [id, t] = next
      if (t.every) t.at += t.every
      else timers.delete(id)
      t.run()
    }
    throw new Error('A timer keeps calling itself without waiting')
  }

  // Animations made with CSS or element.animate follow the same clock.
  const born = new WeakMap()
  const settle = () => {
    for (const a of document.getAnimations()) {
      if (!born.has(a)) born.set(a, clock)
      const at = clock - born.get(a)
      const end = a.effect?.getComputedTiming().endTime
      if (a.playState !== 'paused') a.pause()
      if (Number.isFinite(end) && at >= end) a.finish()
      else a.currentTime = at
    }
  }

  // Which canvas is drawn on, and with what.
  const drawn = new Map()
  const getContext = HTMLCanvasElement.prototype.getContext
  HTMLCanvasElement.prototype.getContext = function (kind, options) {
    const gl = kind.includes('webgl')
    const made = getContext.call(this, kind, gl ? { ...options, preserveDrawingBuffer: true } : options)
    if (made && !drawn.has(this)) drawn.set(this, { kind: gl ? 'gl' : kind, context: made })
    return made
  }

  const footage = async (name, options = {}) => {
    const f = order.footage.find((f) => f.id === name) ?? order.footage.find((f) => f.name === name)
    if (!f) throw new Error(`There is no footage "${name}". The project has: ${order.footage.map((f) => `${f.id} ${f.name}`).join(', ') || 'none'}`)
    const scale = Math.min(1, (options.width ?? width) / f.width)
    const [w, h] = [f.width, f.height].map((v) => Math.max(2, Math.round((v * scale) / 2) * 2))
    const pixels = new Uint8ClampedArray(w * h * 4)
    const textures = []
    // Graphics processors start at the bottom row. Turning the picture here is far faster than flipY.
    let turned = null
    const turn = () => {
      for (let y = 0; y < h; y++) turned.set(pixels.subarray(y * w * 4, (y + 1) * w * 4), (h - 1 - y) * w * 4)
    }
    let canvas = null
    let paper = null
    const paint = () => paper.putImageData(new ImageData(pixels, w, h), 0, 0)
    let last = -1
    const clip = {
      width: w,
      height: h,
      fps: f.fps,
      seconds: f.seconds,
      pixels,
      get canvas() {
        if (!canvas) {
          canvas = document.createElement('canvas')
          canvas.width = w
          canvas.height = h
          paper = getContext.call(canvas, '2d')
          paint()
        }
        return canvas
      },
      /** A texture that follows seek. Much faster than a texture made from the canvas. */
      texture(THREE) {
        if (!turned) {
          turned = new Uint8Array(pixels.length)
          turn()
        }
        const t = new THREE.DataTexture(turned, w, h)
        Object.assign(t, { colorSpace: THREE.SRGBColorSpace, magFilter: THREE.LinearFilter, minFilter: THREE.LinearFilter, needsUpdate: true })
        textures.push(t)
        return t
      },
      async seek(t) {
        const n = Math.max(0, Math.min(f.frames - 1, Math.floor(t * f.fps + 1e-6)))
        if (n === last) return clip
        const r = await real.fetch(`/footage?id=${f.id}&n=${n}&w=${w}&h=${h}`)
        if (!r.ok) throw new Error(await r.text())
        pixels.set(new Uint8Array(await r.arrayBuffer()))
        last = n
        if (canvas) paint()
        if (turned) turn()
        for (const t of textures) t.needsUpdate = true
        return clip
      },
    }
    return clip.seek(0)
  }

  const context = { width, height, fps, frames, seconds: frames / fps, params: order.params ?? {}, random, footage, draw: null }
  let canvas = null

  /** The canvas with the film, and how to read it. */
  const source = () => {
    const own = drawn.get(canvas)
    if (own) return [canvas, own]
    for (const [c, how] of drawn) if (c.isConnected) return [c, how]
    for (const [c, how] of drawn) return [c, how]
    throw new Error('Nothing was drawn. Draw on the canvas the scene is given')
  }
  let scratch = null
  let bytes = null
  let packs = []
  const send = (n, body, layout) => post(`/frame?n=${n}&${layout}`, body)

  /** Starts reading the picture. The answer finishes it, a little later when the graphics processor is busy. */
  const grab = (n) => {
    if (page) return () => post(`/shot?n=${n}`)
    const [c, { kind, context: g }] = source()
    if (kind === 'gl' && c.width === width && c.height === height) {
      bytes ??= new Uint8Array(width * height * 4)
      const two = 'fenceSync' in g
      const was = two ? [g.getParameter(g.READ_FRAMEBUFFER_BINDING), g.getParameter(g.PIXEL_PACK_BUFFER_BINDING)] : [g.getParameter(g.FRAMEBUFFER_BINDING)]
      const target = two ? g.READ_FRAMEBUFFER : g.FRAMEBUFFER
      g.bindFramebuffer(target, null)
      let finish
      if (two) {
        const pack = packs.pop() ?? g.createBuffer()
        g.bindBuffer(g.PIXEL_PACK_BUFFER, pack)
        g.bufferData(g.PIXEL_PACK_BUFFER, bytes.length, g.STREAM_READ)
        g.readPixels(0, 0, width, height, g.RGBA, g.UNSIGNED_BYTE, 0)
        g.bindBuffer(g.PIXEL_PACK_BUFFER, was[1])
        g.flush()
        finish = () => {
          const now = g.getParameter(g.PIXEL_PACK_BUFFER_BINDING)
          g.bindBuffer(g.PIXEL_PACK_BUFFER, pack)
          g.getBufferSubData(g.PIXEL_PACK_BUFFER, 0, bytes)
          g.bindBuffer(g.PIXEL_PACK_BUFFER, now)
          packs.push(pack)
          return send(n, bytes, 'flip=1')
        }
      } else {
        g.readPixels(0, 0, width, height, g.RGBA, g.UNSIGNED_BYTE, bytes)
        const sent = send(n, bytes, 'flip=1')
        finish = () => sent
      }
      g.bindFramebuffer(target, was[0])
      return finish
    }
    let from = g
    if (kind !== '2d' || c.width !== width || c.height !== height) {
      if (!scratch) {
        const s = document.createElement('canvas')
        s.width = width
        s.height = height
        scratch = getContext.call(s, '2d', { willReadFrequently: true })
        scratch.imageSmoothingQuality = 'high'
      }
      scratch.clearRect(0, 0, width, height)
      scratch.drawImage(c, 0, 0, width, height)
      from = scratch
    }
    const sent = send(n, from.getImageData(0, 0, width, height).data, 'straight=1')
    return () => sent
  }

  const round = (list) => list.map((v) => Math.round(v * 1e5) / 1e5)
  /** Where the camera is, for the notes that go with a rough film. */
  const look = (made) => {
    const c = made?.isCamera ? made : made?.camera
    if (!c?.isCamera) return null
    c.updateMatrixWorld()
    const e = c.matrixWorld.elements
    return { position: round([e[12], e[13], e[14]]), forward: round([-e[8], -e[9], -e[10]]), up: round([e[4], e[5], e[6]]), ...(c.isPerspectiveCamera ? { fov: round([c.fov])[0] } : {}) }
  }

  const start = async () => {
    let stepped = page
    if (document.readyState !== 'complete') await new Promise((done) => window.addEventListener('load', done, { once: true }))
    if (page) {
      await document.fonts.ready
      await context.ready
    } else {
      canvas = document.getElementById('film')
      context.canvas = canvas
      const made = await real.import(new URL(order.entry, document.baseURI).href)
      if (typeof made.default !== 'function') throw new Error('The scene has no default export. Write: export default async ({ canvas, width, height }) => (t, n) => { … }')
      const draw = await made.default(context)
      if (typeof draw === 'function') context.draw = draw
      else if (!context.draw) stepped = true
      stepped ||= !!made.stepped
    }
    playing = true
    const camera = []
    const wanted = stills ?? null
    const last = wanted ? Math.max(...wanted) : frames - 1
    const reads = []
    const queue = []
    for (let n = 0; n <= last && !over; n++) {
      const take = !wanted || wanted.includes(n)
      if (!take && !stepped) continue
      clock = n * tick
      ring()
      pump()
      const made = context.draw ? await context.draw(clock / 1000, n) : null
      settle()
      if (!take) continue
      const seen = look(made)
      if (seen) camera.push({ frame: n, ...seen })
      // A page has to stand still until its picture is taken.
      if (page) {
        await grab(n)()
        continue
      }
      // One picture stays with the graphics processor while the next one is worked out.
      reads.push(grab(n))
      if (reads.length > 1) queue.push(reads.shift()())
      if (queue.length > 2) await queue.shift()
    }
    for (const finish of reads) queue.push(finish())
    await Promise.all(queue)
    if (!over) await post('/done', JSON.stringify(camera))
  }
  if (page) window.scene = context
  start().catch(fail)
})(ORDER)

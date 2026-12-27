// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Measures what people and assistants wait for: calls, exports, scenes from code. With --load every processor
// core and the graphics chip are busy with something else meanwhile.
// Usage: node bench/run.mjs BIN FOOTAGE FOLDER [calls] [export] [large] [scenes] [--load[=processor|graphics]]
import { execFile } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, statfsSync, writeFileSync } from 'node:fs'
import { availableParallelism, loadavg } from 'node:os'
import { join, resolve } from 'node:path'
import { promisify } from 'node:util'
import { assemble } from './assemble.mjs'
import { BALL, kindOf, load } from './load.mjs'
import { connect } from './mcp.mjs'
import { revise } from './revise.mjs'

const [bin, footage, folder] = process.argv.slice(2, 5).map((p) => resolve(p))
const asked = process.argv.slice(5).filter((a) => !a.startsWith('--'))
const busyWith = kindOf(process.argv)
const does = (name) => !asked.length || asked.includes(name)
const run = promisify(execFile)
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const project = join(folder, 'project')
mkdirSync(folder, { recursive: true })
const rows = []
const say = (name, value) => { rows.push({ name, ...value }); console.log(name.padEnd(34), JSON.stringify(value)) }
const middle = (list) => { const s = [...list].sort((a, b) => a - b); const n = (x) => Math.round(x * 10) / 10; return { median: n(s[s.length >> 1]), worst: n(s.at(-1)) } }

// Memory of the engine and of what it started, as Activity Monitor counts it. Unlike the tool named
// footprint this does not stop the process while it looks.
const footprint = async (pid) => {
  if (process.platform !== 'darwin') return 0
  const all = (await run('ps', ['-axo', 'pid=,ppid='])).stdout.trim().split('\n').map((l) => l.trim().split(/\s+/).map(Number))
  const family = [pid, ...all.filter((p) => p[1] === pid).map((p) => p[0])]
  const { stdout } = await run('top', ['-l', '1', '-stats', 'pid,mem', ...family.flatMap((p) => ['-pid', String(p)])])
  const mb = { K: 1 / 1024, M: 1, G: 1024 }
  return Math.round(stdout.split('\n').map((l) => l.match(/^(\d+)\s+(\d+)([KMG])/)).filter((m) => m && family.includes(Number(m[1]))).reduce((n, m) => n + m[2] * mb[m[3]], 0))
}

if (!existsSync(join(project, 'project.json'))) {
  const log = await assemble(bin, footage, project)
  say('first cut', { calls: log.length, ms: Math.round(log.reduce((n, l) => n + l.ms, 0)) })
  const m = await connect(bin, ['--project', project])
  const from = m.log.length
  await revise(m, { commit: true })
  const own = m.log.slice(from)
  say('revision', { calls: own.length, ms: Math.round(own.reduce((n, l) => n + l.ms, 0)) })
  await m.close()
}
const calm = busyWith ? await load(bin, folder, busyWith) : null
const m = await connect(bin, ['--project', project])
const pid = Number((await run('pgrep', ['-f', `mcp-work --project ${project}`])).stdout.trim().split('\n')[0])
console.log(`load average ${loadavg()[0].toFixed(1)} on ${availableParallelism()} cores${busyWith ? `, kept busy: ${busyWith}` : ''}`)

if (does('calls')) {
  const { sequence } = await m.tool('project_summary')
  const total = parseInt(sequence.length)
  let rev = (await m.tool('project_summary')).revision
  const clip = (await m.tool('timeline_range', { start: '0f', end: '10f' })).lines.find((l) => l.startsWith('V1 ')).split(' ')[1]
  const time = async (name, n, f) => { const all = []; for (let i = 0; i < n; i++) { const t = performance.now(); await f(i); all.push(performance.now() - t) } say(name, { ms: middle(all) }) }
  await time('read 20 s of the timeline', 50, (i) => m.tool('timeline_range', { start: `${i}s`, end: `${i + 20}s` }))
  await time('one edit', 50, async (i) => { rev = (await m.tool('edit_batch', { expectedRevision: rev, ops: [{ type: 'clip.set', clipIds: [clip], transform: { x: (i % 5) / 1000 } }] })).revision })
  await time('fifty changes in one step', 20, async () => { rev = (await m.tool('edit_batch', { expectedRevision: rev, ops: Array.from({ length: 50 }, (_, k) => ({ type: 'caption.add', start: `${total + 10 + k * 40}f`, end: `${total + 40 + k * 40}f`, text: `${k}` })) })).revision; rev = (await m.tool('undo', { expectedRevision: rev })).revision })
  await time('look at a frame anywhere', 20, (i) => m.tool('preview_frame', { at: `${(i * 7919) % total}f` }))
  await time('sheet of twelve frames', 4, (i) => m.tool('preview_frame', { start: `${i * 1500}f`, end: `${i * 1500 + 1200}f`, count: 12 }))
  await m.tool('edit_batch', { expectedRevision: rev, ops: [{ type: 'clip.set', clipIds: [clip], transform: { x: 0 } }] })
}

const exported = async (name, args) => {
  const free = statfsSync(folder)
  const { id } = await m.tool('export_start', { name: `bench-${Date.now()}`, ...args })
  let peak = 0, busy = true
  const sampler = (async () => { while (busy) { peak = Math.max(peak, await footprint(pid)); await wait(3000) } })()
  let e
  do e = await m.tool('export_status', { id, wait: 30 }); while (e.state === 'queued' || e.state === 'running')
  busy = false
  await sampler
  if (!e.report) throw new Error(JSON.stringify(e))
  const now = statfsSync(folder)
  const r = e.report
  say(name, { seconds: Math.round(r.elapsed * 10) / 10, film: Math.round(r.seconds), fps: Math.round(r.frames / r.elapsed), fileMB: Math.round(r.bytes / 1e6), memoryMB: peak, diskMB: Math.round(((free.bavail - now.bavail) * now.bsize) / 1e6) })
}
if (does('export')) {
  await exported('1080p60 H.264, whole film', {})
  await exported('9:16 at 60 fps, 40 s', { shape: '9:16', start: '20s', end: '60s' })
}
if (does('large')) {
  await exported('4K at 60 fps HEVC, 20 s', { resolution: 2160, codec: 'hevc', start: '20s', end: '40s' })
  await exported('4K at 120 fps HEVC, 10 s', { resolution: 2160, fps: 120, codec: 'hevc', start: '20s', end: '30s' })
  await exported('1080p at 120 fps H.264, 20 s', { fps: 120, start: '20s', end: '40s' })
  await exported('1080p60 ProRes 422, 20 s', { codec: 'proRes422', start: '20s', end: '40s' })
}
if (does('scenes')) {
  await m.tool('scene_write', { scene: 'bench', files: { 'scene.js': BALL } })
  for (const [name, size] of [['scene, Three.js 1080p60, 10 s', [1920, 1080]], ['scene, Three.js 4K60, 5 s', [3840, 2160]]]) {
    const t = performance.now()
    const seconds = size[0] > 2000 ? 5 : 10
    const r = await m.tool('scene_render', { scene: 'bench', film: `bench-${size[0]}`, seconds, width: size[0], height: size[1], fps: 60, wait: 120, params: { run: Date.now() } })
    if (r.state !== 'done') throw new Error(JSON.stringify(r))
    const took = (performance.now() - t) / 1000
    say(name, { seconds: Math.round(took * 10) / 10, fps: Math.round((seconds * 60) / took) })
  }
}
await m.close()
await calm?.()
const file = join(folder, busyWith ? `loaded-${busyWith}.json` : 'quiet.json')
const before = existsSync(file) ? JSON.parse(readFileSync(file)) : []
writeFileSync(file, JSON.stringify([...before.filter((b) => !rows.some((r) => r.name === b.name)), ...rows], null, 1))
process.exit(0)

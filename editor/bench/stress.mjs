// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// A long film cut into hundreds of pieces: how do opening, editing, seeking, memory and export hold up?
// Usage: node bench/stress.mjs BIN FOOTAGE FOLDER   (footage from: node bench/fixture.mjs FOOTAGE 24)
import { execFile } from 'node:child_process'
import { statSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { promisify } from 'node:util'
import { assemble } from './assemble.mjs'
import { connect } from './mcp.mjs'

const [bin, footage, folder] = process.argv.slice(2, 5).map((p) => resolve(p))
const project = join(folder, 'project')
const run = promisify(execFile)
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const out = {}
const say = (name, value) => { out[name] = value; console.log(name, JSON.stringify(value)) }
const spread = (list) => { const s = [...list].sort((a, b) => a - b); const at = (q) => Math.round(s[Math.min(s.length - 1, Math.floor(q * s.length))] * 10) / 10; return { median: at(0.5), p95: at(0.95), worst: at(1) } }
// Resident memory counts sound mapped from the cache, which the system can drop at any time. On macOS
// `own` leaves it out, as Activity Monitor does.
const memory = async (pid) => {
  const own = process.platform === 'darwin' ? parseInt((await run('top', ['-l', '1', '-stats', 'pid,mem', '-pid', String(pid)])).stdout.trim().split(/\s+/).at(-1)) : undefined
  const rows = (await run('ps', ['-axo', 'pid=,ppid=,rss='])).stdout.trim().split('\n').map((l) => l.trim().split(/\s+/).map(Number))
  const mb = (list) => Math.round(list.reduce((n, r) => n + r[2], 0) / 1024)
  return { own, resident: mb(rows.filter((r) => r[0] === pid)), helpers: mb(rows.filter((r) => r[1] === pid)) }
}

let t = performance.now()
const log = await assemble(bin, footage, project)
say('assemble ms, tool by tool', Object.fromEntries(log.map((l) => [l.tool, l.ms])))
let m = await connect(bin, ['--project', project])
t = performance.now()
await m.tool('media_silences', { assetId: (await m.tool('media_search', { kind: 'video' })).assets[0].id }).catch(() => {})
say('sound of the long capture ready after ms', Math.round(performance.now() - t))

// Cut everything into pieces of three seconds, take every fifteenth out.
const { sequence, revision } = await m.tool('project_summary')
const frames = parseInt(sequence.length)
let rev = revision
// Each split names its right half for the next one.
let clip = (await m.tool('timeline_range', { start: '0f', end: '10f' })).lines.find((l) => l.startsWith('V1 ')).split(' ')[1]
const ops = []
for (let f = 180, i = 0; f < frames; f += 180, i++) { ops.push({ type: 'clip.split', clipId: clip, at: `${f}f`, as: `p${i}` }); clip = `$p${i}` }
t = performance.now()
rev = (await m.tool('edit_batch', { expectedRevision: rev, label: 'Pieces', ops })).revision
say('hundreds of cuts in one step, ms', Math.round(performance.now() - t))
const holes = []
for (let f = frames - 180 * 5; f > 0; f -= 2700) holes.push({ type: 'range.delete', start: `${f}f`, end: `${f + 180}f` })
t = performance.now()
rev = (await m.tool('edit_batch', { expectedRevision: rev, label: 'Tighten', ops: holes })).revision
say('ripple deletes in one step', { deletes: holes.length, ms: Math.round(performance.now() - t) })
const after = await m.tool('project_summary')
say('film', { length: after.sequence.time, tracks: after.tracks, captions: after.captions })

// Single edits on the big project, as a person makes them.
const total = parseInt(after.sequence.length)
const single = []
for (let i = 0; i < 40; i++) {
  const at = Math.floor((total * (i + 0.5)) / 40)
  const clip = (await m.tool('timeline_range', { start: `${at}f`, end: `${at + 1}f` })).lines.find((l) => l.startsWith('V1 ')).split(' ')[1]
  t = performance.now()
  rev = (await m.tool('edit_batch', { expectedRevision: rev, ops: [{ type: 'clip.set', clipIds: [clip], fadeIn: '5f' }] })).revision
  single.push(performance.now() - t)
}
say('one edit ms', spread(single))
const undo = []
for (let i = 0; i < 20; i++) { t = performance.now(); rev = (await m.tool('undo', { expectedRevision: rev })).revision; undo.push(performance.now() - t) }
say('undo ms', spread(undo))
const range = []
for (let i = 0; i < 40; i++) { t = performance.now(); await m.tool('timeline_range', { start: `${i * 1000}f`, end: `${i * 1000 + 1200}f` }); range.push(performance.now() - t) }
say('read 20 s of the timeline ms', spread(range))
await wait(1500)
say('project file KB', Math.round(statSync(join(project, 'project.json')).size / 1024))
await m.close()

// Open again, look at random places.
t = performance.now()
m = await connect(bin, ['--project', project])
await m.tool('project_summary')
say('open the project ms', Math.round(performance.now() - t))
const { stdout } = await run('pgrep', ['-f', `mcp-work --project ${project}`])
const pid = Number(stdout.trim().split('\n')[0])
const seeks = []
let seed = 7
for (let i = 0; i < 30; i++) {
  seed = (seed * 16807) % 2147483647
  t = performance.now()
  await m.tool('preview_frame', { at: `${seed % total}f` })
  seeks.push(performance.now() - t)
}
say('look at a random frame ms', spread(seeks))
say('memory after thirty looks MB', await memory(pid))
await wait(11_000)
say('memory at rest MB', await memory(pid))
let peak = { own: 0, resident: 0, helpers: 0 }
const { id } = await m.tool('export_start', { name: 'stress' })
let e
do {
  await wait(1000)
  const now = await memory(pid)
  for (const k in peak) peak[k] = Math.max(peak[k], now[k] ?? 0)
  e = await m.tool('export_status', { id })
} while (e.state === 'queued' || e.state === 'running')
say('export', { state: e.state, ...e.report, error: e.error })
say('memory during export MB', peak)
await m.close()
writeFileSync(join(folder, 'stress.json'), JSON.stringify(out, null, 1))

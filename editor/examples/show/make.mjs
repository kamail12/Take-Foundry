// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Makes the film in docs/example the way an assistant would: through MCP alone, without a window or a mouse.
// Usage: node examples/show/make.mjs [BIN] [PROJECT_FOLDER]
import { execFileSync } from 'node:child_process'
import { copyFileSync, cpSync, readFileSync, rmSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { connect } from '../../bench/mcp.mjs'

const here = import.meta.dirname
const editor = join(here, '../..')
const demo = join(editor, '../demo/template/media')
const [bin = join(editor, 'target/release/takefoundry'), folder = '/tmp/takefoundry-show'] = process.argv.slice(2).map((p) => resolve(p))
const began = performance.now()

// What a person does: a new project, and leave to read the folder with the footage.
rmSync(folder, { recursive: true, force: true })
const cli = (...args) => execFileSync(bin, args, { encoding: 'utf8' })
cli('new', folder, '--title', 'Show', '--size', '1920x1080', '--fps', '60')
cli('allow', folder, demo)

// Everything from here on is done with tools.
const m = await connect(bin, ['--project', folder])
const edit = async (label, ops) => m.tool('edit_batch', { expectedRevision: (await m.tool('project_summary')).revision, label, ops })

const shots = ['approach-v2.mp4', 'wave-v5.mp4', 'pier-v2.mp4', 'farewell-v2.mp4', 'draft-j15-music.wav']
const { assets: [approach, wave, pier, farewell, music] } = await m.tool('media_import', { paths: shots.map((f) => join(demo, f)) })

for (const name of ['title', 'wall', 'numbers']) cpSync(join(here, 'scenes', name), join(folder, 'scenes', name), { recursive: true })
const fonts = join(editor, 'packages/editor-ui/src/assets')
for (const [scene, font] of [['title', 'barlow-condensed-700'], ['numbers', 'barlow-condensed-700'], ['numbers', 'plex-latin']]) copyFileSync(join(fonts, `${font}.woff2`), join(folder, 'scenes', scene, `${font}.woff2`))

const numbers = JSON.parse(readFileSync(join(here, 'numbers.json'), 'utf8'))
const stay = 1.2
const render = async (scene, seconds, params = {}, size = [1920, 1080], film = scene) => {
  let r = await m.tool('scene_render', { scene, film, width: size[0], height: size[1], fps: 60, seconds, params, wait: 60 })
  while (r.state === 'running') r = await m.tool('scene_status', { id: r.id, wait: 60 })
  if (r.state !== 'done') throw new Error(JSON.stringify(r))
  return r.assetId
}
const title = await render('title', 4.6)
const wall = await render('wall', 5, { films: [approach, wave, farewell, pier], stay })
const chart = await render('numbers', 4.6, numbers)

const { tracks } = await m.tool('project_summary')
const [V1, A1] = ['V1', 'A1'].map((name) => tracks.map((t) => t.split(' ')).find((t) => t[1] === name)[0])
const cut = [
  // name, asset, source start, length, transition into it
  ['title', title, 0, 4.0],
  ['approach', approach, 0.2, 2.6, { kind: 'zoom', duration: '30f' }],
  ['wave', wave, 4.6, 3.6, { kind: 'whip', duration: '26f', direction: 'left' }],
  ['wall', wall, 0, 5, { kind: 'glitch', duration: '24f' }],
  ['pier', pier, stay, 3.4],
  ['farewell', farewell, 1.5, 3.9, { kind: 'flash', duration: '30f' }],
  ['chart', chart, 0, 4.1, { kind: 'push', duration: '36f', direction: 'up' }],
  ['end', title, 1.9, 2.4, { kind: 'iris', duration: '40f' }],
]
let at = 0
const starts = {}
const ops = [{ type: 'track.add', kind: 'video', name: 'Camera', as: 'above' }, { type: 'track.add', kind: 'video', name: 'Titles', as: 'titles' }, { type: 'track.add', kind: 'audio', name: 'Music', as: 'music' }]
for (const [name, assetId, sourceIn, length] of cut) {
  starts[name] = at
  ops.push({ type: 'clip.insert', assetId, trackId: V1, start: `${at.toFixed(3)}s`, sourceIn: `${sourceIn}s`, duration: `${length}s`, as: name })
  at += length
}
for (const [name, , , , transition] of cut) if (transition) ops.push({ type: 'clip.transition', clipId: `$${name}`, ...transition })
const label = (text, name, from, length, more = {}) => {
  const as = `label${ops.length}`
  ops.push(
    { type: 'text.add', text, start: `${(starts[name] + from).toFixed(3)}s`, duration: `${length}s`, trackId: '$titles', as, style: { size: 0.044, x: 0.5, y: 0.86, bold: true, color: '#FFFFFF', background: '#D92D20', outlineWidth: 0, ...more } },
    { type: 'clip.animate', clipIds: [`$${as}`], preset: 'slideIn', direction: 'up', amount: 0.12, duration: '18f', ease: [0.16, 1, 0.3, 1] },
    { type: 'clip.set', clipIds: [`$${as}`], fadeOut: '10f' },
  )
}
label('Zoom, whip, shake: camera moves with keyframes', 'approach', 0.3, 4.6)
label('A Three.js scene that plays films of the project', 'wall', 0.5, 3.0)
label('and cuts back to the footage on the same frame', 'pier', 0.4, 2.7)
ops.push(
  { type: 'clip.animate', clipIds: ['$approach'], preset: 'zoomIn', amount: 0.22 },
  { type: 'camera.add', start: `${starts.wave}s`, duration: `${3.6 + 5 + 3.4 + 3.9}s`, trackId: '$above', as: 'camera' },
  { type: 'clip.animate', clipIds: ['$camera'], preset: 'shake', start: '0.3s', duration: '2.6s', amount: 0.012 },
  { type: 'clip.set', clipIds: ['$approach', '$wave', '$pier', '$farewell'], look: { contrast: 0.12, saturation: 0.1, vignette: 0.28, grain: 0.05 } },
  { type: 'track.set', trackId: A1, gainDb: -7 },
  { type: 'clip.set', clipIds: ['$wave'], look: { contrast: 0.14, saturation: 0.12, glow: 0.22, vignette: 0.3, grain: 0.05 }, motionBlur: 0.5 },
  { type: 'clip.animate', clipIds: ['$pier'], preset: 'kenBurns', amount: 0.14, start: '0.4s' },
  { type: 'clip.animate', clipIds: ['$farewell'], preset: 'focus', region: { x: 0.19, y: 0.02, w: 0.62, h: 0.62 }, start: '0.8s', duration: '45f', hold: '1.4s' },
  { type: 'text.add', text: 'Titles are typed by the same engine', start: `${(starts.farewell + 0.7).toFixed(3)}s`, duration: '2.9s', trackId: '$titles', as: 'typed', style: { size: 0.06, y: 0.86, outlineWidth: 0.04 } },
  { type: 'clip.animate', clipIds: ['$typed'], preset: 'typewriter', duration: '1.5s' },
  { type: 'clip.set', clipIds: ['$typed'], fadeOut: '12f' },
  { type: 'clip.set', clipIds: ['$end'], fadeOut: '30f' },
  { type: 'clip.insert', assetId: music, trackId: '$music', start: '0s', as: 'bed' },
  { type: 'clip.trim', clipId: '$bed', end: `${Math.min(29, at).toFixed(3)}s` },
  { type: 'clip.set', clipIds: ['$bed'], fadeIn: '0.6s', fadeOut: '1.5s' },
)
await edit('The whole film', ops)

// The upright copy. Footage fills the frame, scenes are drawn again in the new shape.
const { sequence } = await m.tool('project_summary')
await edit('Upright copy', [{ type: 'sequence.add', name: '9:16', width: 1080, height: 1920, copyOf: sequence.id, fill: true }])
const tall = { [title]: await render('title', 4.6, {}, [1080, 1920], 'title upright'), [wall]: await render('wall', 5, { films: [approach, wave, farewell, pier], stay }, [1080, 1920], 'wall upright'), [chart]: await render('numbers', 4.6, numbers, [1080, 1920], 'numbers upright') }
const { lines } = await m.tool('timeline_range', { start: '0s', end: `${at}s` })
const changes = []
for (const line of lines) {
  const [track, clipId] = line.split(' ')
  const asset = line.match(/asset=(\S+)/)?.[1]
  if (tall[asset]) changes.push({ type: 'clip.swap', clipId, assetId: tall[asset] })
  if (track === 'Titles') changes.push({ type: 'clip.set', clipIds: [clipId], style: { size: 0.025, y: 0.8, maxWidth: 0.9 } })
  if (track === 'V1' && asset === farewell) {
    // Two faces do not fit side by side. The picture travels from one to the other instead of zooming.
    for (const property of ['scale', 'y']) changes.push({ type: 'clip.keys', clipId, property })
    changes.push({ type: 'clip.keys', clipId, property: 'x', replace: true, keys: [{ at: '1.1s', value: 0.62 }, { at: '2.2s', value: -0.5 }] })
  }
}
await edit('Scenes, titles and faces in the new shape', changes)
console.log(`film of ${at.toFixed(1)} s in two shapes: ${m.log.length} calls, ${((performance.now() - began) / 1000).toFixed(1)} s, of which ${(m.log.filter((l) => l.tool.startsWith('scene_')).reduce((n, l) => n + l.ms, 0) / 1000).toFixed(1)} s drawing scenes`)

const upright = (await m.tool('project_summary')).sequence.id
for (const [name, sequenceId] of [['show-16x9', sequence.id], ['show-9x16', upright]]) {
  let r = await m.tool('export_start', { name, sequenceId, resolution: 720, bitrate: 3 })
  while (!['done', 'failed', 'cancelled'].includes(r.state)) r = await m.tool('export_status', { id: r.id, wait: 30 })
  console.log(name, r.state, r.file ?? r.error)
}
await m.close()

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Creates the benchmark cut from the footage of fixture.mjs. Usage: node bench/assemble.mjs BIN FOOTAGE PROJECT
import { execFileSync } from 'node:child_process'
import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { connect } from './mcp.mjs'

export async function assemble(bin, footage, project, env = {}) {
  rmSync(project, { recursive: true, force: true })
  const options = { env: { ...process.env, ...env }, encoding: 'utf8' }
  execFileSync(bin, ['new', project, '--title', 'Harbour', '--size', '1920x1080', '--fps', '60'], options)
  execFileSync(bin, ['allow', project, footage], options)
  const length = JSON.parse(readFileSync(join(footage, 'about.json'), 'utf8')).seconds
  const m = await connect(bin, ['--project', project], env)
  const { assets } = await m.tool('media_import', { paths: ['gameplay.mp4', 'screen.mp4', 'narration.wav', 'music.wav', 'badge.png'].map((f) => join(footage, f)) })
  const [game, screen, voice, music, badge] = assets
  await m.tool('transcript_import', { assetId: voice, path: join(footage, 'narration.json') })
  const { tracks, revision } = await m.tool('project_summary')
  const track = (name) => tracks.map((t) => t.split(' ')).find((t) => t[1] === name)[0]
  await m.tool('edit_batch', {
    expectedRevision: revision,
    label: 'Rough cut',
    ops: [
      { type: 'track.set', trackId: track('A1'), name: 'Game' },
      { type: 'track.set', trackId: track('A2'), name: 'Voice' },
      { type: 'track.add', kind: 'audio', name: 'Music', as: 'music' },
      { type: 'clip.insert', assetId: game, start: '0s', duration: `${length}s` },
      { type: 'track.set', trackId: track('A1'), gainDb: -14 },
      { type: 'clip.insert', assetId: voice, start: '2s', trackId: track('A2') },
      { type: 'clip.insert', assetId: music, start: '0s', duration: `${length}s`, trackId: '$music', as: 'bed' },
      { type: 'clip.set', clipIds: ['$bed'], fadeIn: '1s', fadeOut: '3s' },
      { type: 'audio.duck', trackId: '$music', by: [track('A2')], amountDb: -12 },
      { type: 'clip.insert', assetId: screen, start: '40s', duration: '15s', trackId: track('V2'), as: 'pip' },
      { type: 'clip.set', clipIds: ['$pip'], transform: { scale: 0.42, x: 0.27, y: -0.24 }, fadeIn: '0.3s', fadeOut: '0.3s' },
      { type: 'clip.insert', assetId: badge, start: '1s', duration: '5s', trackId: track('V2'), as: 'badge' },
      { type: 'clip.set', clipIds: ['$badge'], transform: { scale: 0.35, x: -0.29, y: 0.21 }, fadeIn: '0.4s', fadeOut: '0.4s' },
      { type: 'track.add', kind: 'video', name: 'Titles', as: 'titles' },
      { type: 'text.add', text: 'The harbour crossing', start: '1.2s', duration: '4.6s', trackId: '$titles', style: { size: 0.05, x: 0.23, y: 0.71, align: 'left' } },
      { type: 'caption.generate' },
    ],
  })
  await m.close()
  return m.log
}

if (process.argv[1] === import.meta.filename) console.table(await assemble(...process.argv.slice(2, 5)))

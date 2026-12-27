// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// What an assistant does with a marked range: reads only that range, removes a false start, corrects the captions
// and softens the joins. One transaction, sent as a proposal. Usage: node bench/revise.mjs BIN [PROJECT]
import { connect } from './mcp.mjs'

export async function revise(m, { commit = false } = {}) {
  const look = await m.tool('selection_get')
  const [start, end] = look.range ? [look.range.start, look.range.end] : ['1443f', '3009f']
  const speech = look.speech ?? (await m.tool('transcript_range', { start, end })).speech
  const { lines } = await m.tool('timeline_range', { start, end })
  const span = (text) => speech.find((l) => l.includes(text)).split(' ')[0].split('–')
  const from = span('That is fine.')[0]
  const to = span('Um, let me say that again')[1]
  const id = (test) => lines.find(test).split(' ')[1]
  const clip = (track) => id((l) => l.startsWith(`${track} `))
  const fine = lines.find((l) => l.startsWith('caption') && l.includes('That is fine, because')).split(' ')
  const own = lines.find((l) => l.startsWith('caption') && l.includes('"its own."')).split(' ')
  const shift = parseInt(to) - parseInt(from)
  const at = (t) => `${parseInt(t) - shift}f`
  // The music plays on through the cut: its track is locked meanwhile, then trimmed to the new length.
  const { tracks, sequence } = await m.tool('project_summary')
  const music = tracks.find((t) => t.includes(' Music ')).split(' ')[0]
  const ops = [
    { type: 'track.set', trackId: music, locked: true },
    { type: 'range.delete', start: from, end: to },
    { type: 'track.set', trackId: music, locked: false },
    { type: 'clip.trim', clipId: clip('Music'), end: at(sequence.length), ripple: 'none' },
    { type: 'caption.delete', ids: [fine[1], own[1]] },
    { type: 'caption.add', start: at(fine[2].split('–')[0]), end: at(own[2].split('–')[1]), text: 'Speed comes back on its own.\nBalance does not.' },
    { type: 'clip.set', clipIds: [clip('Voice')], fadeOut: '6f' },
    { type: 'clip.set', clipIds: [clip('Game')], fadeOut: '12f' },
  ]
  const { revision } = look
  return m.tool(commit ? 'edit_batch' : 'edit_preview', { expectedRevision: revision, label: 'Remove the false start', ops })
}

if (process.argv[1] === import.meta.filename) {
  const [, , bin, project] = process.argv
  const m = await connect(bin, project ? ['--project', project] : [])
  console.log(JSON.stringify(await revise(m), null, 1))
  console.table(m.log)
  await m.close()
}

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, assetOf, clock, findClip, frameStart, type Clip, type Doc, type Rate } from '@takefoundry/editor-client'
import { count, l } from './language.ts'
import { isProperty, propertyName, transitionName, transitions } from './names.ts'

const fields: Record<string, [string, string]> = {
  track: ['track', 'ścieżka'],
  start: ['start', 'początek'],
  end: ['end', 'koniec'],
  src: ['source from', 'materiał od'],
  gain: ['volume', 'głośność'],
  fadeIn: ['fade in', 'narastanie'],
  fadeOut: ['fade out', 'wyciszenie'],
  crossfade: ['transition', 'przejście'],
  transition: ['transition', 'przejście'],
  opacity: ['opacity', 'krycie'],
  transform: ['position', 'położenie'],
  crop: ['crop', 'kadr'],
  speed: ['speed', 'tempo'],
  pan: ['left and right', 'lewo i prawo'],
  look: ['look', 'wygląd'],
  mask: ['mask', 'maska'],
  key: ['green screen', 'zielone tło'],
  blend: ['mixing', 'mieszanie'],
  motionBlur: ['motion blur', 'rozmycie ruchu'],
  keys: ['movement', 'ruch'],
  colour: ['colour', 'kolor'],
  asset: ['media', 'materiał'],
  text: ['text or its style', 'tekst albo jego styl'],
}
const links: Record<string, [string, string]> = {
  attached: ['linked', 'przypięta'],
  partial: ['partly linked', 'przypięta częściowo'],
  sourceReplaced: ['media replaced', 'materiał podmieniony'],
  detached: ['detached', 'odłączona'],
  timelineOnly: ['timeline only', 'tylko na osi czasu'],
}
const captions = (n: string) => count(+n, ['caption', 'captions'], ['napis', 'napisy', 'napisów'])

/** First words of a longer text. */
const start = (text: string) => {
  const line = text.split('\n')[0]!
  return line.length <= 44 ? line : `${line.slice(0, 44).replace(/\s+\S*$/, '')}…`
}

/** What people call a clip. */
export function nameOf(p: Doc, { content: c }: Clip): string {
  if (c.type === 'text') return l(`“${c.text.split('\n')[0]}”`, `„${c.text.split('\n')[0]}”`)
  if (c.type === 'media') return assetOf(p, c.assetId)?.name ?? '?'
  return c.type === 'solid' ? l('Shape', 'Kształt') : l('Camera', 'Kamera')
}

/** Turns every "120f" into 0:04.0. */
export const times = (s: string, rate: Rate) => s.replace(/(\d+)f\b/g, (_, n) => clock(frameStart(rate, +n)))

/** The engine describes a change with ids and frames, for agents. People get names and times. */
export function readable(line: string, p: Doc): string {
  const seq = activeOf(p)
  const at = (s: string) => times(s, seq.rate)
  const clipName = (id: string) => {
    const found = findClip(seq, id)
    if (!found) return id
    return `${nameOf(p, found.clip)} (${found.track.name})`
  }
  let m: RegExpExecArray | null
  if ((m = /^\+ (?!sequence|track|asset|caption)\S+ on (.+) (\d+f–\d+f) \((\S+) from (.+)\)$/.exec(line))) {
    const what = m[3] === 'text' ? l('text', 'tekst') : m[3] === 'solid' ? l('shape', 'kształt') : m[3] === 'adjust' || m[3] === 'camera' ? l('camera', 'kamera') : (assetOf(p, m[3])?.name ?? m[3])
    return l(`New clip on ${m[1]}: ${what}, ${at(m[2]!)}`, `Nowy klip na ${m[1]}: ${what}, ${at(m[2]!)}`)
  }
  if ((m = /^- (\S+) on .+ (\d+f–\d+f)$/.exec(line))) return l(`Removed: ${clipName(m[1]!)}, ${at(m[2]!)}`, `Usunięte: ${clipName(m[1]!)}, ${at(m[2]!)}`)
  if ((m = /^\+ caption \S+ (\d+f–\d+f) ([^]+)$/.exec(line))) return l(`New caption ${at(m[1]!)}: ${m[2]}`, `Nowy napis ${at(m[1]!)}: ${m[2]}`)
  if ((m = /^\+ (\d+) captions /.exec(line))) return l(`Added ${captions(m[1]!)}`, `Dodane: ${captions(m[1]!)}`)
  if ((m = /^~ (\d+) captions$/.exec(line))) return l(`Moved or changed ${captions(m[1]!)}`, `Przesunięte lub zmienione: ${captions(m[1]!)}`)
  if ((m = /^- (\d+) captions$/.exec(line))) return l(`Removed ${captions(m[1]!)}`, `Usunięte: ${captions(m[1]!)}`)
  if ((m = /^~ (\S+) (.+)$/.exec(line)) && findClip(seq, m[1]!)) {
    const parts = m[2]!.split(', ').map((part) => {
      const [key, ...rest] = part.split(' ')
      if (rest[0] === 'keys' && isProperty(key!)) return `${propertyName(key)}: ${l('keys', 'klucze')} ${rest[1]?.replace('→', ' → ')}`
      if (key === 'transition' && rest[0]) return `${l('transition', 'przejście')} ${rest[0].split('→').map((k) => transitions.find((t) => t === k) ?? k).map((k) => transitionName(k as 'dissolve')).join(' → ')}`
      const value = key === 'asset' ? rest.join(' ').replace(/[^→]+/g, (id) => assetOf(p, id)?.name ?? id) : at(rest.join(' '))
      return `${fields[key!] ? l(...fields[key!]!) : key} ${value.replace('→', ' → ')}`.trim()
    })
    return `${clipName(m[1]!)}: ${parts.join(', ')}`
  }
  const note = /^([~+-]) (\S+)(.*)$/.exec(line)
  const known = note && (p.annotations ?? []).find((n) => n.id === note[2])
  if (known) {
    const name = l(`Note “${start(known.text)}”`, `Uwaga „${start(known.text)}”`)
    if (note[1] === '-') return l(`${name} removed`, `${name}: usunięta`)
    const what = note[3]!.trim().replace(/\w+→\w+/g, (s) => (/\df→/.test(s) ? s : s.split('→').map((k) => (links[k] ? l(...links[k]!) : k)).join(' → ')))
    return `${name}: ${at(what).replace(/^at |(?<=, )at /, l('at ', 'miejsce ')).replace('resolved', l('resolved', 'załatwiona')).replace('reopened', l('reopened', 'otwarta ponownie'))}`
  }
  return at(line)
}

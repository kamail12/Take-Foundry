// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Editor } from './editor.ts'
import { l } from './language.ts'

/** The list people see and the keys that work are the same table. */
type Shortcut = { keys: string; when: (e: KeyboardEvent) => boolean; run: (editor: Editor, e: KeyboardEvent) => void; text: () => string; repeat?: boolean }
const mod = (e: KeyboardEvent) => e.metaKey || e.ctrlKey
const plain = (e: KeyboardEvent) => !mod(e) && !e.altKey
const key = (k: string) => (e: KeyboardEvent) => plain(e) && !e.shiftKey && e.key.toLowerCase() === k
const command = (k: string, shift = false) => (e: KeyboardEvent) => mod(e) && e.shiftKey === shift && e.key.toLowerCase() === k

export const SHORTCUTS: Shortcut[] = [
  { keys: 'Space', when: (e) => plain(e) && e.key === ' ', run: (x) => x.playback.toggle(), text: () => l('Play or pause', 'Odtwórz lub zatrzymaj') },
  { keys: 'L', when: key('l'), run: (x) => x.playback.play(x.ui.value.playing ? Math.min(4, x.ui.value.speed * 2) : 1), text: () => l('Play, again for faster', 'Odtwórz, ponownie: szybciej') },
  { keys: 'K', when: key('k'), run: (x) => x.playback.stop(), text: () => l('Stop', 'Zatrzymaj') },
  { keys: 'J', when: key('j'), run: (x) => (x.playback.stop(), x.seek(x.ui.value.playhead - 705_600_000, true)), text: () => l('One second back', 'Sekunda wstecz'), repeat: true },
  { keys: '← →', when: (e) => plain(e) && !e.shiftKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight'), run: (x, e) => x.step(e.key === 'ArrowLeft' ? -1 : 1), text: () => l('One frame', 'Jedna klatka'), repeat: true },
  { keys: '⇧← ⇧→', when: (e) => plain(e) && e.shiftKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight'), run: (x, e) => x.step(e.key === 'ArrowLeft' ? -10 : 10), text: () => l('Ten frames', 'Dziesięć klatek'), repeat: true },
  { keys: '↑ ↓', when: (e) => plain(e) && (e.key === 'ArrowUp' || e.key === 'ArrowDown'), run: (x, e) => (x.playback.stop(), x.jump(e.key === 'ArrowUp' ? -1 : 1)), text: () => l('Previous or next cut', 'Poprzednie lub następne cięcie'), repeat: true },
  { keys: 'Home End', when: (e) => plain(e) && (e.key === 'Home' || e.key === 'End'), run: (x, e) => (x.playback.stop(), x.seek(e.key === 'Home' ? 0 : Infinity, true)), text: () => l('Beginning or end', 'Początek lub koniec') },
  { keys: 'I', when: key('i'), run: (x) => x.mark('in'), text: () => l('Start of a range', 'Początek zakresu') },
  { keys: 'O', when: key('o'), run: (x) => x.mark('out'), text: () => l('End of a range', 'Koniec zakresu') },
  { keys: 'X', when: key('x'), run: (x) => x.ui.set({ range: null }), text: () => l('Clear the range', 'Usuń zaznaczenie zakresu') },
  { keys: 'M', when: key('m'), run: (x) => x.beginNote(), text: () => l('Note on the frame or range', 'Uwaga do klatki lub zakresu') },
  { keys: 'S', when: (e) => key('s')(e) || command('b')(e), run: (x) => void x.split(), text: () => l('Split at the playhead', 'Podziel w miejscu głowicy') },
  { keys: 'Q W', when: (e) => key('q')(e) || key('w')(e), run: (x, e) => void x.trimToPlayhead(e.key.toLowerCase() === 'q' ? 'start' : 'end'), text: () => l('Cut away before or after the playhead', 'Utnij przed głowicą lub za nią') },
  { keys: '⌫', when: (e) => plain(e) && !e.shiftKey && (e.key === 'Delete' || e.key === 'Backspace'), run: (x) => void (hasPick(x) ? x.remove() : x.removeRange()), text: () => l('Delete the selection or the range', 'Usuń zaznaczenie lub zakres') },
  { keys: '⇧⌫', when: (e) => plain(e) && e.shiftKey && (e.key === 'Delete' || e.key === 'Backspace'), run: (x) => void x.remove(!x.ui.value.ripple), text: () => l('Delete, the other way with the gap', 'Usuń, z luką odwrotnie niż zwykle') },
  { keys: 'T', when: key('t'), run: (x) => void x.addTitle(), text: () => l('Add title', 'Dodaj tytuł') },
  { keys: 'C', when: key('c'), run: (x) => void x.addCaption(), text: () => l('Add caption', 'Dodaj napis') },
  { keys: 'V', when: key('v'), run: (x) => void x.addCamera(), text: () => l('Add camera over everything', 'Dodaj kamerę nad wszystkim') },
  { keys: ', .', when: (e) => key(',')(e) || key('.')(e), run: (x, e) => x.jumpKey(e.key === ',' ? -1 : 1), text: () => l('Previous or next keyframe', 'Poprzedni lub następny klucz'), repeat: true },
  { keys: '⌥⌘C', when: (e) => mod(e) && e.altKey && e.code === 'KeyC', run: (x) => x.copyLook(), text: () => l('Copy look and movement', 'Kopiuj wygląd i ruch') },
  { keys: '⌥⌘V', when: (e) => mod(e) && e.altKey && e.code === 'KeyV', run: (x) => void x.pasteLook(), text: () => l('Paste look and movement', 'Wklej wygląd i ruch') },
  { keys: 'N', when: key('n'), run: (x) => x.ui.set({ snap: !x.ui.value.snap }), text: () => l('Snapping', 'Przyciąganie') },
  { keys: 'R', when: key('r'), run: (x) => x.ui.set({ ripple: !x.ui.value.ripple }), text: () => l('Close gaps', 'Zamykanie luk') },
  { keys: '+ −', when: (e) => !e.altKey && ['+', '=', '-', '_'].includes(e.key), run: (x, e) => x.zoomBy(e.key === '+' || e.key === '=' ? 1.4 : 1 / 1.4), text: () => l('Zoom the timeline', 'Powiększ oś czasu'), repeat: true },
  { keys: '⇧Z', when: (e) => plain(e) && e.shiftKey && e.key.toLowerCase() === 'z', run: (x) => x.fit(), text: () => l('Show everything', 'Pokaż całość') },
  { keys: '⌘A', when: command('a'), run: (x) => x.select(x.seq?.tracks.filter((t) => !t.locked).flatMap((t) => t.clips.map((c) => c.id)) ?? []), text: () => l('Select all', 'Zaznacz wszystko') },
  { keys: '⌘Z', when: command('z'), run: (x) => void x.travel(true), text: () => l('Undo', 'Cofnij'), repeat: true },
  { keys: '⇧⌘Z', when: (e) => command('z', true)(e) || command('y')(e), run: (x) => void x.travel(false), text: () => l('Redo', 'Ponów'), repeat: true },
  { keys: '⌘S', when: command('s'), run: (x) => void x.save(), text: () => l('Save', 'Zapisz') },
  { keys: '⌘I', when: command('i'), run: (x) => void x.importMedia(), text: () => l('Import media', 'Importuj materiały') },
  { keys: '⌘E', when: command('e'), run: (x) => x.ui.set({ dialog: { kind: 'export' } }), text: () => l('Export', 'Eksportuj') },
  { keys: '⌘,', when: (e) => mod(e) && e.key === ',', run: (x) => x.ui.set({ dialog: { kind: 'settings' } }), text: () => l('Settings', 'Ustawienia') },
  { keys: 'Esc', when: (e) => e.key === 'Escape', run: (x) => x.ui.set({ clipIds: [], captionId: null, annotationId: null, draft: null, aiming: false }), text: () => l('Clear the selection', 'Odznacz') },
  { keys: '?', when: (e) => e.key === '?', run: (x) => x.ui.set({ dialog: { kind: 'shortcuts' } }), text: () => l('This list', 'Ta lista') },
]

const hasPick = ({ ui: { value: u } }: Editor) => u.clipIds.length > 0 || !!u.captionId || !!u.annotationId
const typing = (e: KeyboardEvent) => {
  const el = e.target as HTMLElement
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement || el.isContentEditable) return true
  return el instanceof HTMLInputElement && el.type !== 'range' && el.type !== 'checkbox'
}

export function handleKey(editor: Editor, e: KeyboardEvent) {
  // The desktop menu leaves these to the page, so text fields need them back.
  if (editor.platform.overlayTitle && mod(e) && typing(e)) {
    const k = e.key.toLowerCase()
    if (k === 'z') return e.preventDefault(), void document.execCommand(e.shiftKey ? 'redo' : 'undo')
    if (k === 'a') return e.preventDefault(), (e.target as HTMLInputElement).select?.()
  }
  if (!editor.project || editor.ui.value.dialog || e.defaultPrevented || typing(e)) return
  const hit = SHORTCUTS.find((s) => s.when(e))
  if (!hit || (e.repeat && !hit.repeat)) return
  // A focused button or slider keeps the keys it needs itself.
  const el = e.target as HTMLElement
  if (el instanceof HTMLInputElement && (e.key.startsWith('Arrow') || e.key === 'Home' || e.key === 'End')) return
  e.preventDefault()
  // Space plays, it does not press whichever button was clicked last.
  if (e.key === ' ' && el instanceof HTMLButtonElement) el.blur()
  hit.run(editor, e)
}

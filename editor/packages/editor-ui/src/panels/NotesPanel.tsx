// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { TICKS, activeOf, assetOf, frameAt, isDetached, isOpen, timecode, type Annotation } from '@takefoundry/editor-client'
import { useEffect, useRef, useState } from 'react'
import { useEditor, useProject, useUi } from '../context.ts'
import { l } from '../language.ts'
import { Button, TextArea } from '../ui/controls.tsx'

type Filter = 'open' | 'detached' | 'resolved' | 'all'
const fits = (f: Filter, n: Annotation) => f === 'all' || (f === 'open' ? isOpen(n) : f === 'resolved' ? !isOpen(n) : isDetached(n))

export function NotesPanel() {
  const editor = useEditor()
  const p = useProject()!
  const chosen = useUi((u) => u.annotationId)
  const draft = useUi((u) => !!u.draft)
  const reviewing = useUi((u) => !!u.proposalId)
  const [filter, setFilter] = useState<Filter>('open')
  const all = (p.annotations ?? []).toSorted((a, b) => a.placement.timelineStart - b.placement.timelineStart)
  const list = all.filter((n) => fits(filter, n) || n.id === chosen)
  const tab = (id: Filter, name: string) => {
    const n = all.filter((x) => fits(id, x)).length
    return (
      <button key={id} type="button" aria-pressed={filter === id} onClick={() => setFilter(id)}>
        {name} {!!n && <span>{n}</span>}
      </button>
    )
  }
  return (
    <div className="panel" role="tabpanel">
      {draft ? (
        <Draft />
      ) : (
        <Button className="wide" disabled={reviewing} onClick={() => editor.beginNote()}>
          {l('Add a note to this frame', 'Dodaj uwagę do tej klatki')} <kbd>M</kbd>
        </Button>
      )}
      <div className="chips" role="group" aria-label={l('Show notes', 'Pokaż uwagi')}>
        {tab('open', l('Open', 'Otwarte'))}
        {(filter === 'detached' || all.some(isDetached)) && tab('detached', l('Detached', 'Odłączone'))}
        {tab('resolved', l('Resolved', 'Rozwiązane'))}
        {tab('all', l('All', 'Wszystkie'))}
      </div>
      <ul className="notes">
        {list.map((n) => (
          <Note key={n.id} note={n} chosen={n.id === chosen} />
        ))}
      </ul>
      {!list.length && !draft && (
        <p className="empty">
          {all.length ? l('Nothing here.', 'Nic tu nie ma.') : l('Stop on a frame or mark a range, then write what should change. The note stays with that material when the cut changes.', 'Zatrzymaj się na klatce albo zaznacz zakres i napisz, co zmienić. Uwaga trzyma się tego materiału, gdy zmieniasz montaż.')}
        </p>
      )}
    </div>
  )
}

function Draft() {
  const editor = useEditor()
  const seq = activeOf(useProject()!)
  const draft = useUi((u) => u.draft)!
  const range = useUi((u) => u.range)
  const playhead = useUi((u) => u.playhead)
  const inRange = range && playhead >= range[0] && playhead < range[1]
  const field = useRef<HTMLTextAreaElement>(null)
  useEffect(() => field.current?.focus(), [])
  const set = (patch: Partial<typeof draft>) => editor.ui.set({ draft: { ...draft, ...patch } })
  return (
    <form
      className="note-form"
      onSubmit={(e) => {
        e.preventDefault()
        void editor.saveNote()
      }}
    >
      <p className="where" data-testid="draft-place">
        {inRange ? `${timecode(seq.rate, range[0])} – ${timecode(seq.rate, range[1])}` : `${timecode(seq.rate, playhead)} · ${l('frame', 'klatka')} ${frameAt(seq.rate, playhead)}`}
      </p>
      <textarea
        ref={field}
        rows={3}
        aria-label={l('Note', 'Uwaga')}
        placeholder={l('What should change here?', 'Co tu zmienić?')}
        value={draft.text}
        onChange={(e) => set({ text: e.target.value })}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void editor.saveNote()
          if (e.key === 'Escape') editor.ui.set({ draft: null })
        }}
      />
      <div className="row">
        <Button aria-pressed={draft.drawing} onClick={() => set(draft.region ? { region: null, drawing: false } : { drawing: !draft.drawing })}>
          {draft.region ? l('Remove area', 'Usuń obszar') : l('Mark an area', 'Zaznacz obszar')}
        </Button>
        <span className="grow" />
        <Button kind="plain" onClick={() => editor.ui.set({ draft: null })}>{l('Cancel', 'Anuluj')}</Button>
        <Button kind="solid" type="submit" disabled={!draft.text.trim()}>{l('Save', 'Zapisz')}</Button>
      </div>
    </form>
  )
}

const reasons = { clipDeleted: ['the clip was deleted', 'klip został usunięty'], trimmedOut: ['this part was trimmed away', 'ten fragment został odcięty'], sequenceDeleted: ['the sequence was deleted', 'sekwencja została usunięta'] } as const

export function linkText(n: Annotation) {
  const { link, detached } = n.placement
  if (link === 'detached') return l(`Detached: ${reasons[detached?.reason ?? 'clipDeleted'][0]}`, `Odłączona: ${reasons[detached?.reason ?? 'clipDeleted'][1]}`)
  if (link === 'partial') return l('Part of the marked material is gone', 'Część zaznaczonego materiału zniknęła')
  if (link === 'sourceReplaced') return l('Another take is in this place now', 'W tym miejscu jest teraz inna wersja ujęcia')
  if (link === 'timelineOnly') return l('Marks time only, no clip was here', 'Wskazuje sam czas, nie było tu klipu')
  return ''
}

function Note({ note: n, chosen }: { note: Annotation; chosen: boolean }) {
  const editor = useEditor()
  const p = useProject()!
  const seq = p.sequences.find((s) => s.id === n.anchor.sequenceId) ?? activeOf(p)
  const reviewing = useUi((u) => !!u.proposalId)
  const row = useRef<HTMLLIElement>(null)
  useEffect(() => {
    if (chosen) row.current?.scrollIntoView({ block: 'nearest' })
  }, [chosen])
  const piece = n.anchor.pieces[0]
  const asset = assetOf(p, piece?.assetId)
  const state = linkText(n)
  const at = n.placement.timelineStart
  const open = () => {
    if (seq.id !== p.activeSequence && p.sequences.includes(seq)) void editor.edit('Open sequence', { type: 'sequence.activate', sequenceId: seq.id }).then(() => editor.openNote(n.id))
    else editor.openNote(n.id)
  }
  return (
    <li ref={row} className={`note${chosen ? ' chosen' : ''}${n.resolution ? ' done' : ''}`} data-note={n.id} data-link={n.placement.link}>
      <button type="button" className="note-main" aria-expanded={chosen} onClick={open}>
        <span className="where">
          {timecode(seq.rate, at + 10)}
          {n.anchor.range && ` – ${timecode(seq.rate, n.placement.timelineEnd + 10)}`}
          <em>{n.author === 'agent' ? 'agent' : ''}</em>
        </span>
        <span className="note-text">{n.text}</span>
        {state && <span className={`link-state ${n.placement.link}`}>{state}</span>}
        {n.resolution && <span className="link-state resolved">{`${n.resolution.by === 'agent' ? l('Resolved by the agent', 'Rozwiązana przez agenta') : l('Resolved', 'Rozwiązana')}${n.resolution.note ? `: ${n.resolution.note}` : ''}`}</span>}
      </button>
      {chosen && (
        <div className="note-more">
          {asset && piece && (
            <p className="dim">
              {`${asset.name}, ${l('source', 'źródło')} ${(piece.sourceStart / TICKS).toFixed(3)} s · ${l('clip', 'klip')} ${piece.clipId} · ${l('project version', 'wersja projektu')} ${n.anchor.revision}`}
            </p>
          )}
          <TextArea label={l('Text', 'Treść')} value={n.text} onCommit={(text) => editor.edit('Edit note', { type: 'annotation.update', id: n.id, text })} />
          <fieldset className="row" disabled={reviewing}>
            {n.resolution ? (
              <Button onClick={() => editor.edit('Reopen note', { type: 'annotation.reopen', id: n.id })}>{l('Reopen', 'Otwórz ponownie')}</Button>
            ) : (
              <Button kind="solid" onClick={() => editor.edit('Resolve note', { type: 'annotation.resolve', id: n.id })}>{l('Resolve', 'Rozwiązana')}</Button>
            )}
            {isDetached(n) && <Button title={l('Attach to what is under the playhead', 'Przypnij do tego, co jest pod głowicą')} onClick={() => editor.edit('Attach note', { type: 'annotation.relink', id: n.id, at: editor.ui.value.playhead })}>{l('Pin here', 'Przypnij tutaj')}</Button>}
            <span className="grow" />
            <Button kind="plain" onClick={() => editor.edit('Delete note', { type: 'annotation.delete', id: n.id })}>{l('Delete', 'Usuń')}</Button>
          </fieldset>
        </div>
      )}
    </li>
  )
}

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, clock, frameStart, isOpen, type Transport } from '@takefoundry/editor-client'
import { useEffect, useLayoutEffect, useMemo, useRef, useSyncExternalStore, type MouseEvent, type PointerEvent } from 'react'
import { Dialogs } from './Dialogs.tsx'
import { readable } from './changes.ts'
import { Logo } from './Logo.tsx'
import { EditorContext, useEditor, useProject, useShared, useUi } from './context.ts'
import { Editor, type Platform, type Sizes, type Ui } from './editor.ts'
import { count, language, l } from './language.ts'
import { ExportsPanel } from './panels/ExportsPanel.tsx'
import { Inspector } from './panels/Inspector.tsx'
import { MediaPanel } from './panels/MediaPanel.tsx'
import { NotesPanel } from './panels/NotesPanel.tsx'
import { ShotsPanel } from './panels/ShotsPanel.tsx'
import { TranscriptPanel } from './panels/TranscriptPanel.tsx'
import { Preview, follow } from './Preview.tsx'
import { handleKey } from './shortcuts.ts'
import { Timeline } from './timeline/Timeline.tsx'
import { Button, IconButton, Rename, Tabs } from './ui/controls.tsx'
import { Welcome } from './Welcome.tsx'

/** The whole editor. Needs only a transport to the engine, so it can live in any shell. */
export function TakeFoundryEditor({ transport, platform, onReady }: { transport: Transport; platform?: Platform; onReady?: (e: Editor) => void }) {
  const editor = useMemo(() => new Editor(transport, platform), [transport, platform])
  useSyncExternalStore(language.subscribe, () => language.value.lang)
  useEffect(() => {
    onReady?.(editor)
    const keys = (e: KeyboardEvent) => handleKey(editor, e)
    addEventListener('keydown', keys)
    const stop = editor.start()
    return () => {
      removeEventListener('keydown', keys)
      stop()
    }
  }, [editor, onReady])
  return (
    <EditorContext value={editor}>
      <div className={`takefoundry${platform?.overlayTitle ? ' overlay-title' : ''}`} onClick={letGo}>
        <Screen />
        <Dialogs />
        <Toasts />
      </div>
    </EditorContext>
  )
}

/** After a mouse click the keyboard belongs to the timeline again, not to the button. */
const letGo = (e: MouseEvent) => {
  const button = (e.target as HTMLElement).closest('button')
  if (button && e.detail > 0 && !button.closest('dialog')) button.blur()
}

function Screen() {
  const open = useShared((s) => s.open)
  const ready = useShared((s) => !!s.project)
  if (open === null) return <main className="welcome" aria-busy="true" />
  return ready ? <Workspace /> : <Welcome />
}

function Workspace() {
  const editor = useEditor()
  const p = useProject()!
  const left = useUi((u) => u.left)
  const right = useUi((u) => u.right)
  const sizes = useUi((u) => u.sizes)
  const busy = useShared((s) => [...s.jobs, ...s.making].filter((j) => j.state === 'running' || j.state === 'queued').length)
  const open = (p.annotations ?? []).filter(isOpen).length
  const shots = !!p.shots?.length

  const grab = (key: keyof Sizes, sign: 1 | -1) => (e: PointerEvent) => {
    e.preventDefault()
    const from = sizes[key]
    const limit = key === 'bottom' ? innerHeight - 260 : 480
    const at = (d: number) => Math.round(Math.min(limit, Math.max(key === 'bottom' ? 180 : 220, from + sign * d)))
    const now = (): Sizes => editor.ui.value.sizes
    follow(
      e,
      (dx, dy) => editor.resize({ ...now(), [key]: at(key === 'bottom' ? dy : dx) }, false),
      (_e, moved) => moved && editor.resize(now(), true),
    )
  }
  return (
    <div className="workspace" style={{ '--left': `${sizes.left}px`, '--right': `${sizes.right}px`, '--bottom': `${sizes.bottom}px` } as object}>
      <TopBar />
      <aside className="side left">
        <Tabs<Ui['left']>
          label={l('Sources', 'Źródła')}
          value={left === 'shots' && !shots ? 'media' : left}
          onChange={(v) => editor.ui.set({ left: v })}
          items={[{ id: 'media', name: l('Media', 'Materiały') }, ...(shots ? [{ id: 'shots' as const, name: l('Shots', 'Ujęcia') }] : []), { id: 'transcript', name: l('Transcript', 'Transkrypcja') }]}
        />
        {left === 'transcript' ? <TranscriptPanel /> : left === 'shots' && shots ? <ShotsPanel /> : <MediaPanel />}
        <i className="grab right-edge" onPointerDown={grab('left', 1)} />
      </aside>
      <Preview />
      <aside className="side right">
        <i className="grab left-edge" onPointerDown={grab('right', -1)} />
        <Proposals />
        <Tabs<Ui['right']>
          label={l('Details', 'Szczegóły')}
          value={right}
          onChange={(v) => editor.ui.set({ right: v })}
          items={[
            { id: 'inspect', name: l('Inspector', 'Inspektor') },
            { id: 'notes', name: l('Notes', 'Uwagi'), badge: open },
            { id: 'exports', name: l('Exports', 'Eksport'), badge: busy },
          ]}
        />
        {right === 'notes' ? <NotesPanel /> : right === 'exports' ? <ExportsPanel /> : <Inspector />}
      </aside>
      <div className="bottom">
        <i className="grab top-edge" onPointerDown={grab('bottom', -1)} />
        <Timeline />
      </div>
      <Carry />
    </div>
  )
}

function TopBar() {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const revision = useShared((s) => s.revision)
  const saved = useShared((s) => s.saved)
  const saveError = useShared((s) => s.saveError)
  const recovered = useShared((s) => s.recovered)
  const review = useShared((s) => s.review)
  const connected = useShared((s) => s.connected)
  const preparing = useShared((s) => Object.values(s.media).filter((m) => m.state === 'queued' || m.state === 'running').length)
  const told = useRef('')
  useLayoutEffect(() => {
    if (recovered && told.current !== p.id) editor.toast(l('Restored the work that was not saved last time', 'Odzyskano pracę, która nie została zapisana'))
    told.current = p.id
  }, [recovered, p.id, editor])
  const status = !connected
    ? l('No connection to the engine', 'Brak połączenia z silnikiem')
    : saveError
      ? l(`Not saved: ${saveError.message}`, `Nie zapisano: ${saveError.message}`)
      : preparing
        ? l(`Preparing ${count(preparing, ['file', 'files'], ['plik', 'pliki', 'plików'])}`, `Przygotowuję ${count(preparing, ['file', 'files'], ['plik', 'pliki', 'plików'])}`)
        : saved === revision
          ? l('Saved', 'Zapisano')
          : l('Autosaved', 'Autozapis')
  return (
    <header className="topbar" data-tauri-drag-region>
      <button type="button" className="home" aria-label={l('Close the project', 'Zamknij projekt')} title={l('Close the project', 'Zamknij projekt')} onClick={() => editor.close()}>
        <Logo size={22} />
      </button>
      <Rename label={l('Project title', 'Tytuł projektu')} value={p.title} onCommit={(title) => editor.edit('Rename project', { type: 'project.rename', title })} />
      <span className={`status${saveError || !connected ? ' bad' : ''}`} role="status">{status}</span>
      <span className="grow" data-tauri-drag-region />
      <select className="sequence" aria-label={l('Sequence', 'Sekwencja')} value={seq.id} onChange={(e) => (e.target.value === '+' ? editor.ui.set({ dialog: { kind: 'sequence' } }) : editor.edit('Open sequence', { type: 'sequence.activate', sequenceId: e.target.value }))}>
        {p.sequences.map((s) => (
          <option key={s.id} value={s.id}>{`${s.name} (${s.width}×${s.height})`}</option>
        ))}
        <option value="+">{l('New sequence…', 'Nowa sekwencja…')}</option>
      </select>
      <span className="grow" data-tauri-drag-region />
      <IconButton icon="keyboard" label={l('Keyboard shortcuts', 'Skróty klawiszowe')} keys="?" onClick={() => editor.ui.set({ dialog: { kind: 'shortcuts' } })} />
      <IconButton icon="gear" label={l('Settings', 'Ustawienia')} keys="⌘," onClick={() => editor.ui.set({ dialog: { kind: 'settings' } })} />
      <Button onClick={() => editor.ui.set({ dialog: { kind: 'agents' } })}>{review ? l('Agents: review', 'Agenci: podgląd') : l('Agents', 'Agenci')}</Button>
      <Button kind="solid" onClick={() => editor.ui.set({ dialog: { kind: 'export' } })}>{l('Export', 'Eksportuj')}</Button>
    </header>
  )
}

/** Changes an agent would like to make. Nothing happens until a person decides. */
function Proposals() {
  const editor = useEditor()
  const p = useShared((s) => s.project)!
  const list = useShared((s) => s.proposals)
  const looking = useUi((u) => u.proposalId)
  const x = list.find((q) => q.id === looking) ?? list[0]
  if (!x) return null
  const { diff } = x
  const length = diff.duration?.map((d) => clock(frameStart(activeOf(p).rate, parseInt(d))))
  return (
    <section className="proposal" aria-label={l('Proposed change', 'Proponowana zmiana')}>
      <header>
        <b>{x.label}</b>
        {list.length > 1 && <small>{l(`${list.length - 1} more`, `jeszcze ${list.length - 1}`)}</small>}
      </header>
      <ul>
        {length && <li>{l(`Length ${length.join(' → ')}`, `Długość ${length.join(' → ')}`)}</li>}
        {[...diff.changes, ...(diff.annotations ?? [])].map((c, i) => <li key={i}>{readable(c, p)}</li>)}
        {x.warnings.map((w) => <li key={w} className="bad">{w}</li>)}
      </ul>
      {x.stale && <p className="bad">{l('The project changed since. Ask for a new version.', 'Projekt się od tego czasu zmienił. Poproś o nową wersję.')}</p>}
      <div className="row">
        <Button aria-pressed={looking === x.id} onClick={() => editor.look(looking === x.id ? null : x.id)}>{looking === x.id ? l('Show current', 'Pokaż obecny') : l('Look', 'Obejrzyj')}</Button>
        <span className="grow" />
        <Button kind="plain" onClick={() => editor.decide(x.id, false)}>{l('Reject', 'Odrzuć')}</Button>
        <Button kind="solid" disabled={x.stale} onClick={() => editor.decide(x.id, true)}>{l('Apply', 'Zastosuj')}</Button>
      </div>
    </section>
  )
}

function Carry() {
  const carry = useUi((u) => u.carry)
  const p = useProject()!
  if (!carry) return null
  return <div className="carry" style={{ transform: `translate(${carry.x + 10}px, ${carry.y + 10}px)` }}>{p.assets.find((a) => a.id === carry.assetId)?.name}</div>
}

function Toasts() {
  const editor = useEditor()
  const toasts = useUi((u) => u.toasts)
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((t) => (
        <button key={t.id} type="button" className={`toast${t.bad ? ' bad' : ''}`} onClick={() => editor.dismiss(t.id)}>
          {t.text}
        </button>
      ))}
    </div>
  )
}

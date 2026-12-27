// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { useState } from 'react'
import { useEditor, useShared } from './context.ts'
import { explain, l } from './language.ts'
import { Logo } from './Logo.tsx'
import { Button } from './ui/controls.tsx'

export function Welcome() {
  const editor = useEditor()
  const recent = useShared((s) => s.recent)
  const connected = useShared((s) => s.connected)
  const fault = useShared((s) => s.fault)
  const place = useShared((s) => s.storage)
  const home = place?.state === 'ready'
  return (
    <main className="welcome">
      <div className="drag" data-tauri-drag-region />
      <div className="welcome-main">
        <h1>
          <Logo size={58} />
        </h1>
        {place && place.state !== 'ready' ? (
          <Settle key={place.state} />
        ) : (
          <>
            <p>{l('Cut, note, revise. Everything stays on this computer.', 'Montuj, notuj uwagi, poprawiaj. Wszystko zostaje na tym komputerze.')}</p>
            <div className="welcome-actions">
              <Button kind="solid" disabled={!home} onClick={() => editor.ui.set({ dialog: { kind: 'new' } })}>{l('New project', 'Nowy projekt')}</Button>
              <Button disabled={!home} onClick={() => editor.open()}>{l('Open project', 'Otwórz projekt')}</Button>
              <Button disabled={!home} onClick={() => editor.ui.set({ dialog: { kind: 'legacy' } })}>{l('Import from TakeFoundry 1', 'Import z TakeFoundry 1')}</Button>
            </div>
            {home && (
              <button type="button" className="home-folder" title={l('Settings', 'Ustawienia')} onClick={() => editor.ui.set({ dialog: { kind: 'settings' } })}>
                <span>{l('Everything is kept in', 'Wszystko leży w')}</span> {place.path}
              </button>
            )}
          </>
        )}
        {!connected && <p className="bad">{fault ? explain(fault) : l('The editing engine does not answer.', 'Silnik montażu nie odpowiada.')}</p>}
      </div>
      {!!recent.length && home && (
        <nav className="recent" aria-label={l('Recent projects', 'Ostatnie projekty')}>
          <h2>{l('Recent', 'Ostatnie')}</h2>
          <ul>
            {recent.map((r) => (
              <li key={r.path}>
                <button type="button" onClick={() => editor.open(r.path)}>
                  <b>{r.title}</b>
                  <small>{r.path}</small>
                </button>
              </li>
            ))}
          </ul>
        </nav>
      )}
    </main>
  )
}

/** The first start, or a start without the disk that holds the folder. */
function Settle() {
  const editor = useEditor()
  const place = useShared((s) => s.storage)!
  const missing = place.state === 'missing'
  const [path, setPath] = useState(place.state === 'unset' ? place.suggestion : '')
  const [busy, setBusy] = useState(false)
  const pick = async () => {
    const chosen = await editor.askFolder(l('Folder for everything', 'Folder na wszystko'))
    if (chosen) setPath(chosen)
  }
  const use = async () => {
    setBusy(true)
    await editor.settleIn(path, false)
    setBusy(false)
  }
  return (
    <section className="settle" aria-label={l('Folder for everything', 'Folder na wszystko')}>
      <h2>{missing ? l('The folder with your work cannot be reached', 'Folder z Twoją pracą jest niedostępny') : l('Where should everything be kept?', 'Gdzie trzymać wszystko?')}</h2>
      <p>
        {missing
          ? l('Connect the disk and look again, or continue in another folder. The old one stays as it is.', 'Podłącz dysk i sprawdź ponownie albo pracuj dalej w innym folderze. Stary zostaje bez zmian.')
          : l('Projects, exports, settings and cache go into this one folder. An external disk works too. You can change it later in the settings.', 'Projekty, eksporty, ustawienia i pamięć podręczna trafią do tego jednego folderu. Może leżeć na zewnętrznym dysku. Później zmienisz go w ustawieniach.')}
      </p>
      {missing && <div className="place"><span className="path">{place.path}</span><Button onClick={() => editor.lookAgain()}>{l('Look again', 'Sprawdź ponownie')}</Button></div>}
      {(!missing || path) && <div className="place"><span className="path">{path}</span><Button onClick={pick}>{l('Change', 'Zmień')}</Button></div>}
      <div className="welcome-actions">
        {missing && !path ? <Button onClick={pick}>{l('Choose another folder', 'Wybierz inny folder')}</Button> : <Button kind="solid" disabled={busy || !path} onClick={use}>{l('Use this folder', 'Użyj tego folderu')}</Button>}
        <button type="button" className="quiet" onClick={() => editor.speak(l('pl', 'en') as 'pl')}>{l('Polski', 'English')}</button>
      </div>
    </section>
  )
}

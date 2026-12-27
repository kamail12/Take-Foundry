// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, clock, fps, isOpen, type Asset, type Doc } from '@takefoundry/editor-client'
import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type PointerEvent } from 'react'
import { useEditor, useProject, useShared, useUi } from '../context.ts'
import { Icon } from '../icons.tsx'
import { l } from '../language.ts'
import { follow } from '../Preview.tsx'
import { Button, IconButton } from '../ui/controls.tsx'

const about = (a: Asset) =>
  [a.kind !== 'image' && clock(a.duration), a.video && `${a.video.width}×${a.video.height}`, a.video && a.kind === 'video' && `${Number(fps(a.video.rate).toFixed(2))} ${l('fps', 'kl./s')}${a.video.vfr ? ' VFR' : ''}`, a.kind === 'audio' && a.audio && `${a.audio.sampleRate / 1000} kHz`]
    .filter(Boolean)
    .join(' · ')

export function MediaPanel() {
  const editor = useEditor()
  const p = useProject()!
  const media = useShared((s) => s.media)
  const [find, setFind] = useState('')
  const [kind, setKind] = useState<'all' | Asset['kind']>('all')
  const [chosen, setChosen] = useState<string | null>(null)
  const used = useMemo(() => usage(p), [p])
  const missing = p.assets.filter((a) => media[a.id]?.state === 'offline')
  const words = find.toLowerCase().split(/\s+/).filter(Boolean)
  const list = p.assets.filter((a) => (kind === 'all' || a.kind === kind) && words.every((w) => a.name.toLowerCase().includes(w)))

  const relink = async (a: Asset) => {
    const [path] = await editor.askFiles(l(`Where is ${a.name}?`, `Gdzie jest ${a.name}?`))
    if (path) await editor.run(editor.client.call('media_relink', { assetId: a.id, path }))
  }
  const search = async () => {
    const path = await editor.askFolder(l('Folder to search', 'Folder do przeszukania'))
    const done = path && (await editor.run(editor.client.call('media_find_missing', { path })))
    if (done) editor.toast(l(`Found ${done.found.length} of ${missing.length}`, `Znaleziono ${done.found.length} z ${missing.length}`), !done.found.length)
  }

  return (
    <div className="panel" role="tabpanel">
      <div className="panel-tools">
        <label className="search">
          <Icon name="search" size={14} />
          <input type="search" placeholder={l('Search', 'Szukaj')} aria-label={l('Search media', 'Szukaj materiałów')} value={find} onChange={(e) => setFind(e.target.value)} />
        </label>
        <Button kind="plain" onClick={() => editor.importMedia()}>
          <Icon name="plus" size={14} /> {l('Import', 'Importuj')}
        </Button>
      </div>
      {p.assets.length > 6 && (
        <div className="chips" role="group" aria-label={l('Kind', 'Rodzaj')}>
          {([['all', l('All', 'Wszystko')], ['video', l('Video', 'Obraz')], ['audio', l('Audio', 'Dźwięk')], ['image', l('Images', 'Grafika')]] as const).map(([id, name]) => (
            <button key={id} type="button" aria-pressed={kind === id} onClick={() => setKind(id)}>
              {name}
            </button>
          ))}
        </div>
      )}
      {!!missing.length && (
        <div className="alert">
          <p>{l(`Missing files: ${missing.length}. Edits stay intact until you point to them.`, `Brakujące pliki: ${missing.length}. Montaż czeka nienaruszony, aż je wskażesz.`)}</p>
          <Button onClick={search}>{l('Search a folder', 'Przeszukaj folder')}</Button>
        </div>
      )}
      <ul className="media" aria-label={l('Media', 'Materiały')}>
        {list.map((a) => (
          <MediaItem key={a.id} asset={a} uses={used.get(a.id) ?? 0} chosen={chosen === a.id} onChoose={() => setChosen(a.id)} onRelink={() => relink(a)} />
        ))}
      </ul>
      {!p.assets.length && (
        <div className="empty">
          <p>{l('Drop files here or import them. The originals are never changed.', 'Upuść tu pliki albo je zaimportuj. Oryginały nigdy nie są zmieniane.')}</p>
          <Button kind="solid" onClick={() => editor.importMedia()}>
            {l('Import media', 'Importuj materiały')}
          </Button>
        </div>
      )}
      {!!p.assets.length && !list.length && <p className="empty">{l('Nothing matches.', 'Nic nie pasuje.')}</p>}
    </div>
  )
}

function usage(p: Doc) {
  const n = new Map<string, number>()
  for (const s of p.sequences) for (const t of s.tracks) for (const c of t.clips) if (c.content.type === 'media') n.set(c.content.assetId, (n.get(c.content.assetId) ?? 0) + 1)
  return n
}

function MediaItem({ asset: a, uses, chosen, onChoose, onRelink }: { asset: Asset; uses: number; chosen: boolean; onChoose: () => void; onRelink: () => void }) {
  const editor = useEditor()
  const state = useShared((s) => s.media[a.id]?.state)
  const failed = useShared((s) => { const m = s.media[a.id]; return m?.state === 'failed' ? m.error : null })
  const reviewing = useUi((u) => !!u.proposalId)
  // The clip this material can stand in for: a single one, or a picture with its own sound.
  const picked = useUi((u) => u.clipIds)
  const seq = activeOf(useProject()!)
  const clips = chosen ? seq.tracks.flatMap((t) => t.clips.filter((c) => picked.includes(c.id) && c.content.type === 'media' && c.content.assetId !== a.id && (t.kind === 'video' ? a.video : a.audio)).map((c) => ({ ...c, kind: t.kind }))) : []
  const target = clips.find((c) => c.kind === 'video') ?? clips[0]
  const swap = clips.length === 1 || (clips.length === 2 && clips[0]!.link && clips[0]!.link === clips[1]!.link) ? target : undefined
  const drag = (e: PointerEvent) => {
    if (e.button !== 0 || reviewing || (e.target as HTMLElement).closest('.icon-button')) return
    onChoose()
    follow(
      e,
      (_x, _y, m) => editor.ui.set({ carry: { assetId: a.id, x: m.clientX, y: m.clientY } }),
      (m, moved) => {
        editor.ui.set({ carry: null })
        if (moved) editor.drop(a.id, m)
      },
    )
  }
  return (
    <li>
      <div
        className={`media-item${chosen ? ' chosen' : ''}${state === 'offline' ? ' offline' : ''}`}
        role="button"
        tabIndex={0}
        aria-label={`${a.name}, ${about(a)}`}
        title={`${a.name}\n${a.path}`}
        data-asset={a.id}
        onPointerDown={drag}
        onDoubleClick={() => editor.insert(a.id)}
        onKeyDown={(e) => e.key === 'Enter' && editor.insert(a.id)}
      >
        <Thumb asset={a} />
        <span className="media-text">
          <b>{a.name}</b>
          <small>
            {state === 'offline' ? l('File is missing', 'Brak pliku') : failed ? l('Could not be prepared', 'Nie udało się przygotować') : state === 'ready' ? about(a) : l('Preparing', 'Przygotowuję')}
          </small>
        </span>
        <span className="media-end">
          {uses > 0 && <span className="uses" title={l(`Used ${uses}×`, `Użyto ${uses}×`)}>{uses}</span>}
          {swap && state !== 'offline' && <IconButton small icon="swap" label={l('Put in place of the selected clip', 'Wstaw w miejsce zaznaczonego klipu')} onClick={() => editor.edit('Replace clip', { type: 'clip.swap', clipId: swap.id, assetId: a.id })} />}
          {state === 'offline' ? (
            <IconButton small icon="link" label={l('Point to the file', 'Wskaż plik')} onClick={onRelink} />
          ) : (
            <IconButton small icon="plus" label={l('Add to the timeline', 'Dodaj na oś czasu')} onClick={() => editor.insert(a.id)} />
          )}
          {!uses && <IconButton small icon="trash" label={l('Remove from the project', 'Usuń z projektu')} onClick={() => editor.edit('Remove media', { type: 'asset.delete', assetId: a.id })} />}
        </span>
      </div>
    </li>
  )
}

export function Thumb({ asset, at = 0.3 }: { asset: Asset; at?: number }) {
  const { media } = useEditor()
  const p = useProject()!
  const version = useSyncExternalStore(media.loaded.subscribe, () => media.loaded.value.version)
  const canvas = useRef<HTMLCanvasElement>(null)
  const sheet = p.sheets[asset.id]
  const image = asset.video ? media.sheet(asset.id) : null
  useEffect(() => {
    const el = canvas.current
    if (!el || !image || !sheet) return
    const n = Math.min(sheet.count - 1, Math.floor(sheet.count * at))
    el.width = sheet.width
    el.height = sheet.height
    el.getContext('2d')!.drawImage(image, (n % sheet.columns) * sheet.width, Math.floor(n / sheet.columns) * sheet.height, sheet.width, sheet.height, 0, 0, sheet.width, sheet.height)
  }, [version, image, sheet, at])
  return <span className="thumb">{image && sheet ? <canvas ref={canvas} aria-hidden="true" /> : <Icon name={asset.kind === 'audio' ? 'sound' : asset.kind === 'image' ? 'image' : 'film'} />}</span>
}

/** Open notes that sit on material of one shot. */
export const notesOf = (p: Doc, shotId: string) => (p.annotations ?? []).filter((n) => isOpen(n) && n.origin?.shotId === shotId).length

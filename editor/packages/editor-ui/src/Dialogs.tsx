// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, durationOf, fps, timecode, type AppInfo, type ExportPlan, type Rate, type Usage } from '@takefoundry/editor-client'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { useEditor, useProject, useShared, useUi } from './context.ts'
import { l, language, space, type Lang } from './language.ts'
import { SHORTCUTS } from './shortcuts.ts'
import { Button, Check, Choice, Field, NumberField } from './ui/controls.tsx'

/** Uses the browser's own dialog: focus stays inside, Escape closes, the rest is inert. */
function Modal({ title, children, onClose, wide }: { title: string; children: ReactNode; onClose: () => void; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = ref.current!
    if (!el.open) el.showModal()
  }, [])
  return (
    <dialog ref={ref} className={wide ? 'wide' : ''} aria-label={title} onCancel={(e) => (e.preventDefault(), onClose())} onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog-body">
        <h2>{title}</h2>
        {children}
      </div>
    </dialog>
  )
}

export function Dialogs() {
  const editor = useEditor()
  const dialog = useUi((u) => u.dialog)
  const close = () => editor.ui.set({ dialog: null })
  switch (dialog?.kind) {
    case 'export':
      return <ExportDialog onClose={close} />
    case 'new':
      return <NewDialog onClose={close} />
    case 'legacy':
      return <LegacyDialog onClose={close} />
    case 'sequence':
      return <SequenceDialog onClose={close} />
    case 'agents':
      return <AgentsDialog onClose={close} />
    case 'settings':
      return <SettingsDialog folder={dialog.folder} onClose={close} />
    case 'path':
      return <PathDialog title={dialog.title} done={dialog.done} />
    case 'shortcuts':
      return (
        <Modal title={l('Keyboard shortcuts', 'Skróty klawiszowe')} onClose={close} wide>
          <dl className="keys">
            {SHORTCUTS.map((s) => (
              <div key={s.keys}>
                <dt><kbd>{s.keys}</kbd></dt>
                <dd>{s.text()}</dd>
              </div>
            ))}
          </dl>
          <p className="dim">{l('On the timeline: ⌘ or Ctrl while dropping overwrites, Alt turns snapping off, Shift adds to the selection, ⌘ or Ctrl with the wheel zooms.', 'Na osi czasu: ⌘ lub Ctrl przy upuszczaniu nadpisuje, Alt wyłącza przyciąganie, Shift dodaje do zaznaczenia, ⌘ lub Ctrl z kółkiem powiększa.')}</p>
        </Modal>
      )
    default:
      return null
  }
}

function PathDialog({ title, done }: { title: string; done: (p: string | null) => void }) {
  const [path, setPath] = useState('')
  return (
    <Modal title={title} onClose={() => done(null)}>
      <form onSubmit={(e) => (e.preventDefault(), done(path.trim() || null))}>
        <Field label={l('Full path on this computer', 'Pełna ścieżka na tym komputerze')}>{(id) => <input id={id} autoFocus value={path} onChange={(e) => setPath(e.target.value)} />}</Field>
        <footer>
          <Button kind="plain" onClick={() => done(null)}>{l('Cancel', 'Anuluj')}</Button>
          <Button kind="solid" type="submit" disabled={!path.trim()}>{l('Choose', 'Wybierz')}</Button>
        </footer>
      </form>
    </Modal>
  )
}

const SHAPES = [
  ['1920x1080', '16:9 · 1920×1080'],
  ['3840x2160', '16:9 · 3840×2160, 4K'],
  ['1080x1920', '9:16 · 1080×1920'],
  ['2160x3840', '9:16 · 2160×3840, 4K'],
  ['1080x1080', '1:1 · 1080×1080'],
  ['1080x1350', '4:5 · 1080×1350'],
  ['2560x1080', '21:9 · 2560×1080'],
] as const
const RATES: Rate[] = [{ num: 24000, den: 1001 }, { num: 24, den: 1 }, { num: 25, den: 1 }, { num: 30000, den: 1001 }, { num: 30, den: 1 }, { num: 50, den: 1 }, { num: 60000, den: 1001 }, { num: 60, den: 1 }, { num: 120, den: 1 }]
const rateName = (r: Rate) => Number(fps(r).toFixed(3)).toString()

/** Folder picker with a typed path as the fallback. */
function Folder({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  const { platform } = useEditor()
  return (
    <Field label={label}>
      {(id) => (
        <span className="row">
          <input id={id} value={value} onChange={(e) => onChange(e.target.value)} />
          {platform.pickFolder && <Button onClick={() => platform.pickFolder!(label).then((p) => p && onChange(p))}>{l('Browse', 'Przeglądaj')}</Button>}
        </span>
      )}
    </Field>
  )
}

function NewDialog({ onClose }: { onClose: () => void }) {
  const editor = useEditor()
  const place = useShared((s) => s.storage)
  const [title, setTitle] = useState(l('Untitled', 'Bez tytułu'))
  const [shape, setShape] = useState<string>(SHAPES[0][0])
  const [rate, setRate] = useState('60')
  const [busy, setBusy] = useState(false)
  const create = async () => {
    const [width, height] = shape.split('x').map(Number)
    setBusy(true)
    const ok = await editor.run(editor.client.call('host_create', { title: title.trim(), width, height, rate: RATES.find((r) => rateName(r) === rate)! }))
    setBusy(false)
    if (ok) onClose()
  }
  return (
    <Modal title={l('New project', 'Nowy projekt')} onClose={onClose}>
      <form onSubmit={(e) => (e.preventDefault(), void create())}>
        <Field label={l('Title', 'Tytuł')}>{(id) => <input id={id} autoFocus value={title} onFocus={(e) => e.target.select()} onChange={(e) => setTitle(e.target.value)} />}</Field>
        <div className="grid2">
          <ShapeField value={shape} onChange={setShape} />
          <Choice label={l('Frames per second', 'Klatki na sekundę')} value={rate} options={RATES.map((r) => [rateName(r), rateName(r)] as const)} onChange={setRate} />
        </div>
        {place?.state === 'ready' && <p className="dim path">{l('Saved in ', 'Zapis w ')}{place.path}/Projects</p>}
        <footer>
          <Button kind="plain" onClick={onClose}>{l('Cancel', 'Anuluj')}</Button>
          <Button kind="solid" type="submit" disabled={busy || !title.trim()}>{l('Create', 'Utwórz')}</Button>
        </footer>
      </form>
    </Modal>
  )
}

const ShapeField = ({ value, onChange }: { value: string; onChange: (v: string) => void }) => (
  <Field label={l('Picture', 'Obraz')}>
    {(id) => <select id={id} value={value} onChange={(e) => onChange(e.target.value)}>{SHAPES.map(([v, name]) => <option key={v} value={v}>{name}</option>)}</select>}
  </Field>
)

function LegacyDialog({ onClose }: { onClose: () => void }) {
  const editor = useEditor()
  const [source, setSource] = useState('')
  const [busy, setBusy] = useState(false)
  const go = async () => {
    setBusy(true)
    const r = await editor.run(editor.client.call('legacy_import', { source }))
    setBusy(false)
    if (!r) return
    onClose()
    editor.toast(l(`Imported ${r.shots} shots, ${r.takes} takes and ${r.notes} notes`, `Zaimportowano ujęcia: ${r.shots}, wersje: ${r.takes}, uwagi: ${r.notes}`))
    if (r.missing.length) editor.toast(l(`Files that were already missing: ${r.missing.join(', ')}`, `Plików brakowało już wcześniej: ${r.missing.join(', ')}`), true)
  }
  return (
    <Modal title={l('Import from TakeFoundry 1', 'Import z TakeFoundry 1')} onClose={onClose}>
      <form onSubmit={(e) => (e.preventDefault(), void go())}>
        <p>{l('Shots, takes, notes and rendered media are copied into a new project. The old one is only read.', 'Ujęcia, wersje, uwagi i wyrenderowane pliki zostaną skopiowane do nowego projektu. Stary jest tylko odczytywany.')}</p>
        <Folder label={l('Old project (folder with .studio)', 'Stary projekt (folder z .studio)')} value={source} onChange={setSource} />
        <footer>
          <Button kind="plain" onClick={onClose}>{l('Cancel', 'Anuluj')}</Button>
          <Button kind="solid" type="submit" disabled={busy || !source}>{busy ? l('Importing', 'Importuję') : l('Import', 'Importuj')}</Button>
        </footer>
      </form>
    </Modal>
  )
}

function SequenceDialog({ onClose }: { onClose: () => void }) {
  const editor = useEditor()
  const seq = activeOf(useProject()!)
  const [shape, setShape] = useState<string>(seq.width > seq.height ? '1080x1920' : '1920x1080')
  const [name, setName] = useState(`${seq.name} ${seq.width > seq.height ? '9:16' : '16:9'}`)
  const [copy, setCopy] = useState(true)
  const [fill, setFill] = useState(true)
  const go = async () => {
    const [width, height] = shape.split('x').map(Number) as [number, number]
    const d = await editor.edit('New sequence', { type: 'sequence.add', name: name.trim(), width, height, rate: seq.rate, ...(copy && { copyOf: seq.id, fill }), as: 'new' }, { type: 'sequence.activate', sequenceId: '$new' })
    if (d) onClose()
  }
  return (
    <Modal title={l('New sequence', 'Nowa sekwencja')} onClose={onClose}>
      <form onSubmit={(e) => (e.preventDefault(), void go())}>
        <Field label={l('Name', 'Nazwa')}>{(id) => <input id={id} autoFocus value={name} onChange={(e) => setName(e.target.value)} />}</Field>
        <ShapeField value={shape} onChange={setShape} />
        <Check on={copy} onChange={setCopy}>{l(`Start with a copy of “${seq.name}”`, `Zacznij od kopii „${seq.name}”`)}</Check>
        {copy && <Check on={fill} onChange={setFill}>{l('Fill the new frame, crop the sides', 'Wypełnij nowy kadr, przytnij boki')}</Check>}
        <footer>
          <Button kind="plain" onClick={onClose}>{l('Cancel', 'Anuluj')}</Button>
          <Button kind="solid" type="submit" disabled={!name.trim()}>{l('Create', 'Utwórz')}</Button>
        </footer>
      </form>
    </Modal>
  )
}

const FORMATS = [[16, 9], [9, 16], [1, 1], [4, 5], [21, 9], [4, 3]] as const
const HEIGHTS = [540, 720, 1080, 1440, 2160]
const CODECS = [
  ['h264', 'H.264, MP4', 'H.264, MP4'],
  ['hevc', 'HEVC, half the size', 'HEVC, o połowę mniejszy'],
  ['hevc10', 'HEVC 10-bit', 'HEVC 10-bit'],
  ['hevcAlpha', 'HEVC, transparent', 'HEVC, przezroczysty'],
  ['proRes422', 'ProRes 422, for further editing', 'ProRes 422, do dalszego montażu'],
  ['proRes4444', 'ProRes 4444, transparent', 'ProRes 4444, przezroczysty'],
] as const

/** Last choices, so a second export does not start from zero. */
let last = { shape: '', fit: 'cover', height: '', rate: '', codec: 'h264', quality: 'standard', mbit: 20 }

function ExportDialog({ onClose }: { onClose: () => void }) {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const range = useUi((u) => u.range)
  const [name, setName] = useState(p.sequences.length > 1 ? `${p.title} ${seq.name}` : p.title)
  const [part, setPart] = useState(!!range)
  const [target, setTarget] = useState('')
  const [o, setO] = useState(last)
  const [plan, setPlan] = useState<ExportPlan | null>(null)
  const [problem, setProblem] = useState('')
  const set = (patch: Partial<typeof last>) => setO({ ...o, ...patch })
  const own = Math.min(seq.width, seq.height)
  const pro = o.codec.startsWith('proRes')
  const args = {
    name: name.replace(/[\\/:*?"<>|]/g, '-').trim(),
    codec: o.codec,
    ...(!pro && o.quality !== 'custom' && { quality: o.quality }),
    ...(!pro && o.quality === 'custom' && { bitrate: o.mbit }),
    ...(o.height && { resolution: Number(o.height) }),
    ...(o.shape && { shape: o.shape, fit: o.fit }),
    ...(o.rate && { fps: Number(o.rate) }),
    ...(part && range && { start: range[0], end: range[1] }),
    ...(target && { path: target, overwrite: true }),
  }
  const asked = JSON.stringify(args)
  useEffect(() => {
    let live = true
    const timer = setTimeout(() => {
      editor.client.call('export_plan', JSON.parse(asked)).then(
        (r) => live && (setPlan(r), setProblem('')),
        (e) => live && (setPlan(null), setProblem(e.message)),
      )
    }, 120)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [editor, asked])
  const go = async () => {
    last = o
    const ok = await editor.run(editor.client.call('export_start', args))
    if (!ok) return
    editor.ui.set({ right: 'exports' })
    onClose()
  }
  const rates = [...new Set(RATES.map(rateName))].filter((r) => r !== rateName(seq.rate))
  const full = plan?.free != null && plan.free < plan.needed
  return (
    <Modal title={l('Export', 'Eksport')} onClose={onClose}>
      <form onSubmit={(e) => (e.preventDefault(), void go())}>
        {!target && <Field label={l('File name', 'Nazwa pliku')}>{(id) => <input id={id} autoFocus value={name} onChange={(e) => setName(e.target.value)} />}</Field>}
        <div className="grid2">
          <Choice label={l('Shape', 'Format')} value={o.shape} options={[['', `${l('As in the project', 'Jak w projekcie')} (${seq.width}×${seq.height})`] as const, ...FORMATS.filter(([a, b]) => Math.abs(a / b - seq.width / seq.height) > 0.01).map(([a, b]) => [`${a}:${b}`, `${a}:${b}`] as const)]} onChange={(shape) => set({ shape })} />
          <Choice label={l('Resolution', 'Rozdzielczość')} value={o.height} options={[['', `${own}p, ${l('as in the project', 'jak w projekcie')}`] as const, ...HEIGHTS.filter((h) => h !== own).map((h) => [String(h), h === 2160 ? '4K (2160p)' : `${h}p`] as const)]} onChange={(height) => set({ height })} />
          <Choice label={l('Frames per second', 'Klatki na sekundę')} value={o.rate} options={[['', `${rateName(seq.rate)}, ${l('as in the project', 'jak w projekcie')}`] as const, ...rates.map((r) => [r, r] as const)]} onChange={(rate) => set({ rate })} />
          <Choice label={l('Format of the file', 'Rodzaj pliku')} value={o.codec} options={CODECS.map(([v, en, pl]) => [v, l(en, pl)] as const)} onChange={(codec) => set({ codec })} />
          {!pro && (
            <Choice
              label={l('Quality', 'Jakość')}
              value={o.quality}
              options={[['draft', l('Draft, small file', 'Szkic, mały plik')], ['standard', l('Standard', 'Standardowa')], ['high', l('High, large file', 'Wysoka, duży plik')], ['custom', l('My own bitrate', 'Własny bitrate')]]}
              onChange={(quality) => set({ quality })}
            />
          )}
          {!pro && o.quality === 'custom' && <NumberField label={l('Megabits per second', 'Megabity na sekundę')} digits={1} min={0.1} max={800} value={o.mbit} onCommit={(mbit) => set({ mbit })} />}
        </div>
        {o.shape && (
          <div className="segments" role="group" aria-label={l('Fit', 'Dopasowanie')}>
            <button type="button" aria-pressed={o.fit === 'cover'} onClick={() => set({ fit: 'cover' })}>{l('Fill the frame, cut the edges', 'Wypełnij kadr, przytnij boki')}</button>
            <button type="button" aria-pressed={o.fit === 'contain'} onClick={() => set({ fit: 'contain' })}>{l('Whole picture', 'Cały obraz')}</button>
          </div>
        )}
        {range && <Check on={part} onChange={setPart}>{l(`Only the marked range, ${timecode(seq.rate, range[1] - range[0])}`, `Tylko zaznaczony zakres, ${timecode(seq.rate, range[1] - range[0])}`)}</Check>}
        <div className="outlook" role="status">
          {plan ? (
            <>
              <b>{`${plan.width}×${plan.height} · ${Number(plan.fps.toFixed(3))} ${l('fps', 'kl./s')} · ${timecode({ num: Math.ceil(plan.fps), den: 1 }, plan.seconds * 705_600_000)}`}</b>
              <span className={full ? 'bad' : 'dim'}>{l(`About ${space(plan.bytes)}, ${space(plan.free ?? 0)} free on the disk`, `Około ${space(plan.bytes)}, na dysku wolne ${space(plan.free ?? 0)}`)}</span>
              <span className="dim path">{plan.file}</span>
            </>
          ) : (
            <span className="bad">{problem || ' '}</span>
          )}
        </div>
        {editor.platform.saveFile && <Button kind="plain" onClick={() => editor.platform.saveFile!(l('Export to', 'Eksportuj do'), `${name}.${pro ? 'mov' : 'mp4'}`).then((t) => t && setTarget(t))}>{l('Choose another place', 'Wybierz inne miejsce')}</Button>}
        <footer>
          <Button kind="plain" onClick={onClose}>{l('Cancel', 'Anuluj')}</Button>
          <Button kind="solid" type="submit" disabled={!name.trim() || !durationOf(seq) || !!problem || full}>{l('Export', 'Eksportuj')}</Button>
        </footer>
      </form>
    </Modal>
  )
}

/** One folder for everything, what it takes, and how the window behaves. */
function SettingsDialog({ folder, onClose }: { folder?: string; onClose: () => void }) {
  const editor = useEditor()
  const [info, setInfo] = useState<AppInfo | null>(null)
  const [usage, setUsage] = useState<Usage | null>(null)
  const [next, setNext] = useState(folder ?? null)
  const [bring, setBring] = useState(true)
  const [part, setPart] = useState<number | null>(null)
  const project = useShared((s) => !!s.project)
  const outside = useShared((s) => s.project?.assets.filter((a) => /^([/\\]|\w:)/.test(a.path)).length ?? 0)
  const load = async () => {
    setInfo(await editor.run(editor.client.call('app_info')))
    setUsage(await editor.usage())
  }
  useEffect(() => {
    void load()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  const choose = async () => {
    const path = await editor.askFolder(l('Folder for everything', 'Folder na wszystko'))
    // A typed path takes the place of this dialog, which then starts anew with the answer.
    editor.ui.set({ dialog: { kind: 'settings', folder: path ?? next ?? undefined } })
    if (path) setNext(path)
  }
  const move = async () => {
    setPart(0)
    // The engine counts the bytes it copies. On the same disk the move takes no time.
    const poll = setInterval(() => void editor.client.call('app_info').then((i: AppInfo) => i.moving[1] > 1 && setPart(i.moving[0] / i.moving[1]), () => {}), 400)
    const ok = await editor.settleIn(next!, bring)
    clearInterval(poll)
    setPart(null)
    if (!ok) return
    setNext(null)
    editor.toast(l('Everything is kept in the new folder', 'Wszystko jest już w nowym folderze'))
    void load()
  }
  const set = async (patch: Partial<Pick<AppInfo, 'cacheLimit' | 'copyMedia'>>) => {
    const done = await editor.run(editor.client.call('settings_set', patch))
    if (done && info) setInfo({ ...info, ...done })
  }
  const clear = async () => {
    const r = await editor.run(editor.client.call('storage_clear'))
    if (r) editor.toast(l(`Freed ${space(r.freed)}`, `Zwolniono ${space(r.freed)}`))
    void load()
  }
  const collect = async () => {
    const r = await editor.run(editor.client.call('media_collect'))
    if (r) editor.toast(l(`Copied files: ${r.copied}`, `Skopiowane pliki: ${r.copied}`))
    void load()
  }
  const path = usage && usage.state !== 'unset' ? usage.path : ''
  const taken = (usage?.projects ?? 0) + (usage?.cache ?? 0) + (usage?.settings ?? 0)
  return (
    <Modal title={l('Settings', 'Ustawienia')} onClose={onClose}>
      <h3>{l('Folder for everything', 'Folder na wszystko')}</h3>
      <p>{l('Projects, exports, settings and cache are kept here and nowhere else.', 'Projekty, eksporty, ustawienia i pamięć podręczna leżą tutaj i nigdzie indziej.')}</p>
      <div className="place">
        <span className="path">{next ?? path}</span>
        {part === null && <Button onClick={choose}>{l('Change', 'Zmień')}</Button>}
      </div>
      {next && (
        <>
          <Check on={bring} disabled={part !== null} onChange={setBring}>{l(`Move my projects there (${space(usage?.projects ?? 0)})`, `Przenieś tam moje projekty (${space(usage?.projects ?? 0)})`)}</Check>
          {part !== null && <progress value={part || undefined} max={1} aria-label={l('Moving', 'Przenoszenie')} />}
          <div className="row">
            <span className="grow" />
            <Button kind="plain" disabled={part !== null} onClick={() => setNext(null)}>{l('Cancel', 'Anuluj')}</Button>
            <Button kind="solid" disabled={part !== null} onClick={move}>{part === null ? l('Use this folder', 'Użyj tego folderu') : l('Moving', 'Przenoszę')}</Button>
          </div>
        </>
      )}
      {usage?.projects !== undefined && (
        <dl className="usage">
          <dt>{l('Projects', 'Projekty')}</dt>
          <dd>{space(usage.projects)}</dd>
          <dt>{l('Cache', 'Pamięć podręczna')}</dt>
          <dd>
            {space(usage.cache ?? 0)}
            <Button kind="plain" disabled={!usage.cache} onClick={clear}>{l('Empty', 'Opróżnij')}</Button>
          </dd>
          <dt>{l('Together', 'Razem')}</dt>
          <dd>{space(taken)}</dd>
          <dt>{l('Free on this disk', 'Wolne na tym dysku')}</dt>
          <dd>{space(usage.free ?? 0)}</dd>
        </dl>
      )}
      {info && (
        <>
          <div className="grid2">
            <Choice label={l('Largest cache', 'Największa pamięć podręczna')} value={String(info.cacheLimit)} options={[...new Set([256, 512, 1024, 2048, 5120, 10240, info.cacheLimit])].sort((a, b) => a - b).map((m) => [String(m), m < 1024 ? `${m} MB` : `${Number((m / 1024).toFixed(1))} GB`] as const)} onChange={(v) => void set({ cacheLimit: Number(v) })} />
            <Choice<Lang> label={l('Language', 'Język')} value={language.value.lang} options={[['en', 'English'], ['pl', 'Polski']]} onChange={(v) => editor.speak(v)} />
          </div>
          <Check on={info.copyMedia} onChange={(copyMedia) => void set({ copyMedia })}>{l('Copy imported files into the project. Without this the project points at the originals and takes no extra space.', 'Kopiuj importowane pliki do projektu. Bez tego projekt wskazuje na oryginały i nie zajmuje dodatkowego miejsca.')}</Check>
          {project && !!outside && <Button onClick={collect}>{l(`Copy ${outside} outside files into this project`, `Skopiuj do projektu pliki spoza niego (${outside})`)}</Button>}
        </>
      )}
      <footer>
        {info && <small className="dim grow">{`TakeFoundry ${info.version}`}</small>}
        <Button kind="solid" onClick={onClose}>{l('Done', 'Gotowe')}</Button>
      </footer>
    </Modal>
  )
}

function AgentsDialog({ onClose }: { onClose: () => void }) {
  const editor = useEditor()
  const [grant, setGrant] = useState<{ roots: string[]; review: boolean } | null>(null)
  const [command, setCommand] = useState('takefoundry mcp')
  const set = (patch: { review?: boolean; allow?: string; forbid?: string }) => {
    if (patch.review !== undefined) setGrant((g) => g && { ...g, review: patch.review! })
    return editor.run(editor.client.call('access_set', patch)).then((g) => g && setGrant(g))
  }
  useEffect(() => {
    void set({})
    void editor.run(editor.client.call('app_info')).then((i) => i?.agentCommand && setCommand(i.agentCommand))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  const allow = async () => {
    const path = await editor.askFolder(l('Folder agents may read', 'Folder, który agenci mogą czytać'))
    if (path) {
      editor.ui.set({ dialog: { kind: 'agents' } })
      await set({ allow: path })
    }
  }
  return (
    <Modal title={l('Agents', 'Agenci')} onClose={onClose}>
      <p>{l('An assistant that supports MCP can edit this project while it is open. It uses the same operations as you and every change can be undone.', 'Asystent obsługujący MCP może montować ten projekt, gdy jest otwarty. Używa tych samych operacji co Ty, a każdą zmianę można cofnąć.')}</p>
      <Field label={l('Command for your assistant', 'Polecenie dla asystenta')}>
        {(id) => (
          <span className="row">
            <input id={id} readOnly value={command} onFocus={(e) => e.target.select()} />
            <Button onClick={() => navigator.clipboard.writeText(command).then(() => editor.toast(l('Copied', 'Skopiowano')))}>{l('Copy', 'Kopiuj')}</Button>
          </span>
        )}
      </Field>
      {grant && (
        <>
          <Check on={grant.review} onChange={(review) => void set({ review })}>{l('Show me every change before it is applied', 'Pokazuj mi każdą zmianę przed zastosowaniem')}</Check>
          <h3>{l('Folders agents may import from', 'Foldery, z których agenci mogą importować')}</h3>
          <ul className="roots">
            <li>{l('The project folder', 'Folder projektu')}</li>
            {grant.roots.map((r) => (
              <li key={r}>
                <span title={r}>{r}</span>
                <Button kind="plain" onClick={() => set({ forbid: r })}>{l('Remove', 'Usuń')}</Button>
              </li>
            ))}
          </ul>
          <Button onClick={allow}>{l('Allow a folder', 'Dodaj folder')}</Button>
        </>
      )}
      <footer>
        <Button kind="solid" onClick={onClose}>{l('Done', 'Gotowe')}</Button>
      </footer>
    </Modal>
  )
}

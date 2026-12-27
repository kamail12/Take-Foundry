// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, type Job, type Making } from '@takefoundry/editor-client'
import { times } from '../changes.ts'
import { useEditor, useShared } from '../context.ts'
import { explain, l, space } from '../language.ts'
import { Button } from '../ui/controls.tsx'

export function ExportsPanel() {
  const editor = useEditor()
  const jobs = useShared((s) => s.jobs)
  const making = useShared((s) => s.making)
  return (
    <div className="panel" role="tabpanel">
      <Button className="wide" onClick={() => editor.ui.set({ dialog: { kind: 'export' } })}>
        {l('New export', 'Nowy eksport')} <kbd>⌘E</kbd>
      </Button>
      <ul className="exports">
        {making.toReversed().map((m) => (
          <MakingRow key={m.id} film={m} />
        ))}
        {jobs.toReversed().map((j) => (
          <ExportRow key={j.id} job={j} />
        ))}
      </ul>
      {!jobs.length && !making.length && <p className="empty">{l('Finished films land in the exports folder of the project.', 'Gotowe filmy trafiają do folderu exports w projekcie.')}</p>}
    </div>
  )
}

/** A scene drawn by code, on the way to becoming a clip. */
function MakingRow({ film: m }: { film: Making }) {
  const editor = useEditor()
  const part = m.progress ? m.progress.frames / Math.max(1, m.progress.of) : 0
  const busy = m.state === 'queued' || m.state === 'running'
  const at = m.error?.details?.at
  return (
    <li className={`export ${m.state}`}>
      <b title={m.name}>{l(`Scene “${m.name}”`, `Scena „${m.name}”`)}</b>
      {busy && <progress value={part} max={1} aria-label={l('Scene progress', 'Postęp sceny')} />}
      {m.state === 'queued' && <small>{l('Waiting', 'Czeka')}</small>}
      {m.state === 'running' && <small>{m.progress ? l(`Frame ${m.progress.frames} of ${m.progress.of}`, `Klatka ${m.progress.frames} z ${m.progress.of}`) : l('Starting', 'Startuje')}</small>}
      {m.state === 'done' && <small>{l('Drawn by code, ready in the media', 'Narysowana kodem, gotowa w materiałach')}</small>}
      {m.state === 'cancelled' && <small>{l('Cancelled, no file was left', 'Anulowano, nie został żaden plik')}</small>}
      {m.error && m.state === 'failed' && <small className="bad">{at ? `${at}: ` : ''}{explain(m.error)}</small>}
      {busy && (
        <div className="row">
          <Button onClick={() => editor.run(editor.client.call('scene_cancel', { id: m.id }))}>{l('Cancel', 'Anuluj')}</Button>
        </div>
      )}
    </li>
  )
}

const nameOf = (file: string) => file.split(/[\\/]/).at(-1)
const megabytes = (bytes: number) => `${Number((bytes / 1e6).toFixed(2))} MB`
/** What the engine tells assistants, in the person's language. */
const looks = (verdict: string) => ({
  'looks like the original': l('Looks like the original', 'Wygląda jak oryginał'),
  'small losses, in fine detail and fast movement': l('Small losses in fine detail', 'Drobne straty w szczegółach'),
  'the grain is gone, the rest is close to the original': l('The grain is gone, the rest is close to the original', 'Zniknęło ziarno, reszta jest bliska oryginału'),
  'visible losses': l('Visible losses', 'Widoczne straty'),
  'poor picture': l('Poor picture', 'Słaby obraz'),
})[verdict] ?? verdict
const speedOf = (r: NonNullable<Job['report']>) => Number((r.seconds / Math.max(0.01, r.elapsed)).toFixed(1))

function ExportRow({ job: j }: { job: Job }) {
  const editor = useEditor()
  const rate = useShared((s) => s.project && activeOf(s.project).rate)
  const part = j.progress ? j.progress.frames / Math.max(1, j.progress.of) : 0
  const busy = j.state === 'queued' || j.state === 'running'
  const r = j.report
  return (
    <li className={`export ${j.state}`}>
      <b title={j.file}>{nameOf(j.file)}</b>
      {rate && !j.from && <small>{times(`${j.range[0]}–${j.range[1]}`, rate)}</small>}
      {j.from && <small title={j.from}>{l(`Made from ${nameOf(j.from)}`, `Z pliku ${nameOf(j.from)}`)}</small>}
      {j.limit && !r && <small>{l(`To fit ${megabytes(j.limit)}`, `Ma się zmieścić w ${megabytes(j.limit)}`)}</small>}
      {busy && <progress value={part} max={1} aria-label={l('Export progress', 'Postęp eksportu')} />}
      {j.state === 'queued' && <small>{l('Waiting', 'Czeka')}</small>}
      {j.state === 'running' && <small>{`${Math.round(part * 100)}%`}</small>}
      {j.state === 'cancelled' && <small>{l('Cancelled, no file was left', 'Anulowano, nie został żaden plik')}</small>}
      {j.error && <small className="bad">{explain(j.error)}</small>}
      {r && (
        <small>
          {`${r.width}×${r.height} · ${Number(r.fps.toFixed(2))} ${l('fps', 'kl./s')} · ${r.codec} · ${r.seconds.toFixed(1)} s · ${space(r.bytes)}`}
          <br />
          {l(`Rendered in ${r.elapsed.toFixed(1)} s, ${speedOf(r)} times faster than it plays`, `Render: ${r.elapsed.toFixed(1)} s, ${speedOf(r)}× szybciej niż trwa film`)}
        </small>
      )}
      {r?.likeness && j.limit && (
        <small className={r.likeness.verdict === 'poor picture' ? 'bad' : undefined}>{`Limit ${megabytes(j.limit)}. ${looks(r.likeness.verdict)}`}</small>
      )}
      {!!r?.levels.over && <small className="bad">{l(`Sound is too loud in ${r.levels.over} samples. Lower the mix.`, `Dźwięk przesterowany w ${r.levels.over} próbkach. Ścisz miks.`)}</small>}
      <div className="row">
        {busy && <Button onClick={() => editor.run(editor.client.call('export_cancel', { id: j.id }))}>{l('Cancel', 'Anuluj')}</Button>}
        {j.state === 'done' && editor.platform.reveal && <Button onClick={() => editor.run(editor.platform.reveal!(j.file))}>{l('Show the file', 'Pokaż plik')}</Button>}
      </div>
    </li>
  )
}

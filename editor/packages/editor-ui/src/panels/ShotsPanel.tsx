// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, assetOf, clock } from '@takefoundry/editor-client'
import { useEditor, useProject, useUi } from '../context.ts'
import { count, l } from '../language.ts'
import { Button, IconButton } from '../ui/controls.tsx'
import { Thumb, notesOf } from './MediaPanel.tsx'

/** Shots and takes that came from the first generation of TakeFoundry. */
export function ShotsPanel() {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const reviewing = useUi((u) => !!u.proposalId)
  const shots = p.shots ?? []
  const approved = shots.filter((s) => s.approved).length
  const onTimeline = (assetId?: string | null) => seq.tracks.flatMap((t) => t.clips).find((c) => c.content.type === 'media' && c.content.assetId === assetId)
  const assemble = (only: boolean) =>
    editor.run(editor.client.call('sequence_assemble', { name: only ? l('Approved cut', 'Zatwierdzony montaż') : l('Newest takes', 'Najnowsze wersje'), approved: only })).then((d) => d && editor.fit())
  const refresh = async () => {
    const d = await editor.run(editor.client.call('legacy_refresh'))
    if (d) editor.toast(l(`New takes: ${d.takes}, new notes: ${d.notes}`, `Nowe wersje: ${d.takes}, nowe uwagi: ${d.notes}`))
  }
  return (
    <div className="panel" role="tabpanel">
      <div className="panel-tools">
        <span className="dim">{l(`${approved} of ${shots.length} approved`, `Zatwierdzone: ${approved} z ${shots.length}`)}</span>
        <IconButton icon="redo" label={l('Bring in new takes and notes', 'Dociągnij nowe wersje i uwagi')} onClick={refresh} />
      </div>
      <ol className="shots">
        {shots.map((s) => {
          const notes = notesOf(p, s.id)
          return (
            <li key={s.id} className="shot">
              <header>
                <b>{s.title}</b>
                <small>{[p.scenes?.find((x) => x.id === s.sceneId)?.title, notes && count(notes, ['open note', 'open notes'], ['otwarta uwaga', 'otwarte uwagi', 'otwartych uwag'])].filter(Boolean).join(' · ')}</small>
              </header>
              {s.plan && <p>{s.plan}</p>}
              <ul>
                {s.takes.toReversed().map((t) => {
                  const a = assetOf(p, t.pictureAsset)
                  const placed = onTimeline(t.pictureAsset)
                  return (
                    <li key={t.number} className={`take${s.approved === t.number ? ' approved' : ''}`}>
                      <button type="button" className="take-main" disabled={!a} title={t.reason} onClick={() => (placed ? (editor.select(editor.linked([placed.id])), editor.seek(placed.start, true)) : a && void editor.insert(a.id))}>
                        {a ? <Thumb asset={a} at={0.5} /> : <span className="thumb" />}
                        <span className="media-text">
                          <b>{l(`Take ${t.number}`, `Wersja ${t.number}`)}</b>
                          <small>{a ? `${clock(t.duration)}${placed ? l(' · on the timeline', ' · na osi czasu') : ''}` : l('No picture', 'Brak obrazu')}</small>
                        </span>
                      </button>
                      <IconButton
                        icon="check"
                        on={s.approved === t.number}
                        disabled={!a || reviewing}
                        label={s.approved === t.number ? l('Withdraw approval', 'Cofnij zatwierdzenie') : l('Approve this take', 'Zatwierdź tę wersję')}
                        onClick={() => editor.run(editor.client.call('shot_approve', { shotId: s.id, take: s.approved === t.number ? null : t.number }))}
                      />
                    </li>
                  )
                })}
              </ul>
            </li>
          )
        })}
      </ol>
      <div className="panel-foot">
        <Button disabled={!shots.length || reviewing} onClick={() => assemble(false)}>
          {l('Cut from newest takes', 'Złóż z najnowszych')}
        </Button>
        <Button disabled={approved < shots.length || !shots.length || reviewing} onClick={() => assemble(true)}>
          {l('Cut from approved', 'Złóż z zatwierdzonych')}
        </Button>
      </div>
    </div>
  )
}

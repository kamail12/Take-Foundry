// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { activeOf, assetIdOf, assetOf, clipEnd, clock, type Clip, type Transcript } from '@takefoundry/editor-client'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useEditor, useProject, useUi } from '../context.ts'
import { l } from '../language.ts'
import { Button } from '../ui/controls.tsx'

type Spoken = { start: number; end: number; text: string }
type Part = { clip: Clip; words: Spoken[] }
const LINE = 14

/** Speech in timeline order. Clicking a word goes there, marking words marks time. */
export function TranscriptPanel() {
  const editor = useEditor()
  const p = useProject()!
  const seq = activeOf(p)
  const range = useUi((u) => u.range)
  const [texts, setTexts] = useState<Record<string, Transcript['words']>>({})
  const from = useRef<number | null>(null)
  const root = useRef<HTMLDivElement>(null)
  const known = (p.transcripts ?? []).map((t) => `${t.assetId}:${t.words}`).join()

  useEffect(() => {
    let live = true
    void Promise.all((p.transcripts ?? []).map(async (t) => [t.assetId, (await editor.client.call('transcript_words', { assetId: t.assetId })).words] as const))
      .then((all) => live && setTexts(Object.fromEntries(all)))
      .catch(editor.fail)
    return () => void (live = false)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [known, p.id])

  const parts = useMemo(() => {
    const seen = new Set<string>()
    const out: Part[] = []
    // Sound first: the picture of the same recording would repeat every word.
    for (const t of [...seq.tracks].sort((a, b) => a.kind.localeCompare(b.kind)))
      for (const clip of t.clips) {
        const words = texts[assetIdOf(clip) ?? '']
        const key = clip.link ?? clip.id
        if (!words || seen.has(key)) continue
        seen.add(key)
        const last = clip.sourceIn + clip.duration
        const inside = words.filter((w) => (w.start + w.end) / 2 >= clip.sourceIn && (w.start + w.end) / 2 < last)
        if (inside.length) out.push({ clip, words: inside.map((w) => ({ text: w.text, start: Math.max(clip.start, w.start - clip.sourceIn + clip.start), end: Math.min(clipEnd(clip), w.end - clip.sourceIn + clip.start) })) })
      }
    return out.sort((a, b) => a.clip.start - b.clip.start)
  }, [seq, texts])
  const flat = useMemo(() => parts.flatMap((x) => x.words), [parts])

  // The spoken word is marked straight in the page: playback should not redraw thousands of words.
  useEffect(() => {
    let marked: Element | null = null
    const mark = () => {
      const t = editor.ui.value.playhead
      const i = flat.findIndex((w) => w.start <= t && t < w.end)
      const next = i < 0 ? null : (root.current?.querySelector(`[data-word="${i}"]`) ?? null)
      if (next === marked) return
      marked?.classList.remove('spoken')
      next?.classList.add('spoken')
      if (editor.ui.value.playing) next?.scrollIntoView({ block: 'nearest' })
      marked = next
    }
    mark()
    const off = editor.ui.subscribe(mark)
    return () => {
      off()
      marked?.classList.remove('spoken')
    }
  }, [editor, flat])

  const importText = async () => {
    const id = editor.ui.value.clipIds.map((c) => seq.tracks.flatMap((t) => t.clips).find((x) => x.id === c)).map((c) => c && assetIdOf(c)).find((x) => assetOf(p, x)?.audio) ?? p.assets.find((a) => a.audio)?.id
    if (!id) return editor.toast(l('Import a recording first', 'Najpierw zaimportuj nagranie'))
    const [path] = await editor.askFiles(l(`Transcript of ${assetOf(p, id)!.name} (JSON, SRT or VTT)`, `Transkrypcja pliku ${assetOf(p, id)!.name} (JSON, SRT lub VTT)`), ['json', 'srt', 'vtt'])
    if (path) await editor.run(editor.client.call('transcript_import', { assetId: id, path }))
  }
  const importCaptions = async () => {
    const [path] = await editor.askFiles(l('Subtitles (SRT or VTT)', 'Napisy (SRT lub VTT)'), ['srt', 'vtt'])
    if (path) await editor.run(editor.client.call('caption_import', { path, expectedRevision: p.revision }))
  }
  const exportCaptions = async (format: 'srt' | 'vtt') => {
    const d = await editor.run(editor.client.call('caption_export', { format }))
    if (d) editor.toast(l(`Saved ${d.file}`, `Zapisano ${d.file}`))
  }
  const pickWord = (w: Spoken, extend: boolean) => {
    if (!extend || from.current === null) {
      from.current = w.start
      editor.ui.set({ range: null })
      return editor.seek(w.start, true)
    }
    const a = flat.find((x) => x.start === from.current) ?? w
    editor.ui.set({ range: [Math.min(a.start, w.start), Math.max(a.end, w.end)] })
  }

  let n = 0
  return (
    <div className="panel" role="tabpanel">
      <div className="panel-tools wrap">
        <Button kind="plain" onClick={importText}>{l('Import transcript', 'Importuj transkrypcję')}</Button>
        <Button kind="plain" onClick={importCaptions}>{l('Import captions', 'Importuj napisy')}</Button>
      </div>
      {parts.length ? (
        <>
          <p className="tip">{l('Click a word to go there. Shift-click another one to mark everything between.', 'Kliknij słowo, żeby tam przejść. Kliknij kolejne z Shiftem, żeby zaznaczyć wszystko pomiędzy.')}</p>
          <div className="transcript" ref={root}>
            {parts.map(({ clip, words }) => (
              <section key={clip.id}>
                <h4>{`${clock(clip.start)} · ${assetOf(p, assetIdOf(clip))?.name ?? ''}`}</h4>
                {Array.from({ length: Math.ceil(words.length / LINE) }, (_, k) => (
                  <p key={k}>
                    {words.slice(k * LINE, k * LINE + LINE).map((w) => {
                      const i = n++
                      return (
                        <button key={i} type="button" tabIndex={i ? -1 : 0} data-word={i} className={range && w.start < range[1] && w.end > range[0] ? 'marked' : undefined} onClick={(e) => pickWord(w, e.shiftKey)}>
                          {w.text}
                        </button>
                      )
                    })}
                  </p>
                ))}
              </section>
            ))}
          </div>
        </>
      ) : (
        <p className="empty">{l('No speech on the timeline yet. Import a transcript with word times to edit by text and make captions.', 'Na osi czasu nie ma jeszcze mowy. Zaimportuj transkrypcję z czasami słów, żeby montować po tekście i tworzyć napisy.')}</p>
      )}
      <div className="panel-foot">
        <Button disabled={!parts.length} onClick={() => editor.edit('Captions from speech', { type: 'caption.generate', ...(range && { start: range[0], end: range[1] }) })}>
          {range ? l('Captions for the range', 'Napisy dla zakresu') : l('Captions from speech', 'Napisy z mowy')}
        </Button>
        <Button disabled={!seq.captions.length} onClick={() => exportCaptions('srt')}>SRT</Button>
        <Button disabled={!seq.captions.length} onClick={() => exportCaptions('vtt')}>VTT</Button>
      </div>
    </div>
  )
}

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { STILL, TICKS, WHOLE, activeOf, assetIdOf, assetOf, durationOf, findClip, frameAt, parseTime, timecode, type Clip, type Op, type Property, type Sequence, type TextStyle, type Track, type Transform } from '@takefoundry/editor-client'
import { useEffect, useId, useState } from 'react'
import { nameOf } from '../changes.ts'
import { useEditor, useProject, useUi } from '../context.ts'
import { count, l } from '../language.ts'
import { Button, Field, NumberField, Range, Section, TextArea } from '../ui/controls.tsx'
import { ColorInput, Dial, LookForms, MixForms, MovementForm, ShapeForm, SpeedForm, TransitionForm, useValues } from './MotionForms.tsx'

const pct = (v: number) => `${Math.round(v * 100)}%`
const db = (v: number) => `${v > 0 ? '+' : ''}${Number(v.toFixed(1))} dB`

export function Inspector() {
  const p = useProject()!
  const seq = activeOf(p)
  const clipIds = useUi((u) => u.clipIds)
  const captionId = useUi((u) => u.captionId)
  const reviewing = useUi((u) => !!u.proposalId)
  const chosen = clipIds.flatMap((id) => findClip(seq, id) ?? [])
  const video = chosen.filter((c) => c.track.kind === 'video')
  const audio = chosen.filter((c) => c.track.kind === 'audio')
  const caption = seq.captions.find((c) => c.id === captionId)
  return (
    <fieldset className="panel inspector" role="tabpanel" disabled={reviewing}>
      {caption ? (
        <>
          <CaptionForm key={caption.id} id={caption.id} seq={seq} />
          <CaptionLook seq={seq} />
        </>
      ) : video.length > 1 || audio.length > 1 ? (
        <Many video={video.map((c) => c.clip)} audio={audio.map((c) => c.clip)} />
      ) : chosen.length ? (
        <>
          <ClipHead {...(video[0] ?? audio[0])!} seq={seq} />
          {video[0]?.clip.content.type === 'text' && <TitleForm clip={video[0].clip} />}
          {video[0]?.clip.content.type === 'solid' && <ShapeForm clip={video[0].clip} />}
          {video[0] && <PictureForm clip={video[0].clip} track={video[0].track} seq={seq} />}
          {audio[0] && <SoundForm clip={audio[0].clip} track={audio[0].track} seq={seq} />}
        </>
      ) : (
        <>
          <SequenceForm seq={seq} />
          <Mix seq={seq} />
          {!!seq.captions.length && <CaptionLook seq={seq} />}
        </>
      )}
    </fieldset>
  )
}

/** A moment typed as timecode, seconds or frames. */
export function TimeField({ label, value, seq, onCommit, disabled }: { label: string; value: number; seq: Sequence; onCommit: (t: number) => void; disabled?: boolean }) {
  const shown = timecode(seq.rate, value + 10)
  const [text, setText] = useState(shown)
  useEffect(() => setText(shown), [shown])
  const send = () => {
    if (text === shown) return
    const t = parseTime(text, seq.rate)
    if (t === null) setText(shown)
    else onCommit(t)
  }
  return (
    <Field label={label}>
      {(id) => <input id={id} className="tc" value={text} disabled={disabled} onChange={(e) => setText(e.target.value)} onFocus={(e) => e.target.select()} onBlur={send} onKeyDown={(e) => (e.key === 'Enter' ? e.currentTarget.blur() : e.key === 'Escape' && setText(shown))} />}
    </Field>
  )
}

function ClipHead({ clip, track, seq }: { clip: Clip; track: Track; seq: Sequence }) {
  const editor = useEditor()
  const p = useProject()!
  const asset = assetOf(p, assetIdOf(clip))
  const ripple = useUi((u) => (u.ripple ? 'all' : 'none')) as 'all' | 'none'
  const shot = p.shots?.find((s) => s.takes.some((t) => t.pictureAsset === asset?.id || t.audioAsset === asset?.id))
  const take = shot?.takes.find((t) => t.pictureAsset === asset?.id || t.audioAsset === asset?.id)
  return (
    <Section title={nameOf(p, clip)}>
      <p className="dim">
        {`${track.name} · ${clip.id}`}
        {asset && ` · ${l('source', 'źródło')} ${(clip.sourceIn / TICKS).toFixed(2)} s`}
      </p>
      <div className="grid2">
        <TimeField label={l('Start', 'Początek')} value={clip.start} seq={seq} disabled={!!track.locked} onCommit={(start) => editor.edit('Move', { type: 'clip.move', clipIds: [clip.id], start })} />
        <TimeField label={l('Length', 'Długość')} value={clip.duration} seq={seq} disabled={!!track.locked} onCommit={(d) => editor.edit('Trim', { type: 'clip.trim', clipId: clip.id, end: clip.start + d, ripple })} />
      </div>
      {shot && take && (
        <Field label={l(`Take of “${shot.title}”`, `Wersja ujęcia „${shot.title}”`)}>
          {(id) => (
            <select id={id} value={take.number} onChange={(e) => editor.edit('Change take', { type: 'clip.take', clipId: clip.id, take: Number(e.target.value) })}>
              {shot.takes.filter((t) => t.pictureAsset).map((t) => (
                <option key={t.number} value={t.number}>
                  {t.number}
                  {shot.approved === t.number ? l(' (approved)', ' (zatwierdzona)') : ''}
                </option>
              ))}
            </select>
          )}
        </Field>
      )}
    </Section>
  )
}

const FADE = 5
function Fades({ clip }: { clip: Clip }) {
  const editor = useEditor()
  const set = (patch: Partial<Extract<Op, { type: 'clip.set' }>>) => editor.edit('Fade', { type: 'clip.set', clipIds: [clip.id], ...patch })
  const s = (t = 0) => t / TICKS
  const max = Math.max(0.1, Math.min(FADE, s(clip.duration)))
  return (
    <>
      <Range label={l('Fade in', 'Wejście')} value={s(clip.fadeIn)} min={0} max={max} step={0.05} format={(v) => `${v.toFixed(2)} s`} onCommit={(v) => set({ fadeIn: `${v}s` })} />
      <Range label={l('Fade out', 'Wyjście')} value={s(clip.fadeOut)} min={0} max={max} step={0.05} format={(v) => `${v.toFixed(2)} s`} onCommit={(v) => set({ fadeOut: `${v}s` })} />
    </>
  )
}

function PictureForm({ clip, track, seq }: { clip: Clip; track: Track; seq: Sequence }) {
  const { editor, value, set, key, change } = useValues(clip)
  const p = useProject()!
  const kind = clip.content.type
  const fit = clip.transform?.fit ?? 'contain'
  const num = (p: Property, label: string, unit: string, k: number, digits: number, min?: number, max?: number) => <NumberField label={label} unit={unit} digits={digits} min={min} max={max} value={value(p) * k} motion={key(p)} onCommit={(v) => set(p, v / k)} />
  const side = (p: Property, label: string) => num(p, label, '%', 100, 1, 0, 95)
  const film = assetOf(p, assetIdOf(clip))?.kind === 'video'
  const placed = !!clip.transform || !!clip.crop
  return (
    <>
      <Section title={kind === 'adjust' ? l('Camera', 'Kamera') : l('Picture', 'Obraz')} action={placed && <Button kind="plain" onClick={() => change('Reset', { transform: { ...STILL, tiltX: 0, tiltY: 0, fit }, crop: WHOLE })}>{l('Reset', 'Wyzeruj')}</Button>}>
        {kind === 'adjust' && <p className="dim">{l('Moves and grades everything below this clip.', 'Porusza i koloruje wszystko, co leży pod tym klipem.')}</p>}
        {kind === 'media' && (
          <div className="segments" role="group" aria-label={l('Fit', 'Dopasowanie')}>
            {(['contain', 'cover'] as Transform['fit'][]).map((f) => (
              <button key={f} type="button" aria-pressed={fit === f} onClick={() => change('Fit', { transform: { fit: f } })}>{f === 'contain' ? l('Whole picture', 'Cały obraz') : l('Fill the frame', 'Wypełnij kadr')}</button>
            ))}
          </div>
        )}
        <div className="grid2">
          {num('x', 'X', 'px', seq.width, 0)}
          {num('y', 'Y', 'px', seq.height, 0)}
          {num('scale', l('Scale', 'Skala'), '%', 100, 1, 2, 5000)}
          {num('rotation', l('Rotation', 'Obrót'), '°', 1, 1, -3600, 3600)}
          {num('tiltX', l('Tilt back', 'Pochylenie w tył'), '°', 1, 1, -85, 85)}
          {num('tiltY', l('Turn aside', 'Skręt w bok'), '°', 1, 1, -85, 85)}
        </div>
        <Dial clip={clip} p="opacity" />
        <Fades clip={clip} />
      </Section>
      <MovementForm clip={clip} />
      <TransitionForm clip={clip} track={track} />
      {film && <SpeedForm clip={clip} />}
      <LookForms clip={clip} />
      <MixForms clip={clip} />
      {kind === 'media' && (
        <Section title={l('Crop', 'Kadrowanie')}>
          <div className="grid2">
            {side('cropLeft', l('Left', 'Lewa'))}
            {side('cropRight', l('Right', 'Prawa'))}
            {side('cropTop', l('Top', 'Góra'))}
            {side('cropBottom', l('Bottom', 'Dół'))}
          </div>
        </Section>
      )}
      <div className="row">
        <Button onClick={() => editor.copyLook()}>{l('Copy look', 'Kopiuj wygląd')}</Button>
        <PasteLook clip={clip} />
      </div>
    </>
  )
}

function PasteLook({ clip }: { clip: Clip }) {
  const editor = useEditor()
  const ready = useUi((u) => !!u.copied && u.copied !== clip.id)
  return <Button disabled={!ready} onClick={() => editor.pasteLook()}>{l('Paste look', 'Wklej wygląd')}</Button>
}

function SoundForm({ clip, track, seq }: { clip: Clip; track: Track; seq: Sequence }) {
  return (
    <>
      <Section title={l('Sound', 'Dźwięk')}>
        <Dial clip={clip} p="gainDb" min={-40} max={12} step={0.5} format={db} />
        <Dial clip={clip} p="pan" min={-1} format={(v) => (Math.abs(v) < 0.005 ? l('centre', 'środek') : `${v < 0 ? 'L' : 'P'} ${Math.round(Math.abs(v) * 100)}`.replace('P', l('R', 'P')))} />
        <Fades clip={clip} />
        <TrackLevel track={track} seq={seq} />
      </Section>
      <TransitionForm clip={clip} track={track} />
    </>
  )
}

function TrackLevel({ track, seq }: { track: Track; seq: Sequence }) {
  const editor = useEditor()
  const others = seq.tracks.filter((t) => t.kind === 'audio' && t.id !== track.id)
  const by = track.duck?.by[0] ?? ''
  const id = useId()
  return (
    <div className="levels">
      <Range label={l(`Track “${track.name}”`, `Ścieżka „${track.name}”`)} value={track.gainDb ?? 0} min={-40} max={12} step={0.5} format={db} onCommit={(gainDb) => editor.edit('Track level', { type: 'track.set', trackId: track.id, gainDb })} />
      {!!others.length && (
        <div className={`duck${track.duck ? ' on' : ''}`}>
          <label htmlFor={id}>{l('Quieter under', 'Ciszej pod')}</label>
          <select id={id} value={by} onChange={(e) => editor.edit('Ducking', { type: 'audio.duck', trackId: track.id, by: e.target.value ? [e.target.value] : [], amountDb: e.target.value ? track.duck?.amountDb ?? -12 : 0 })}>
            <option value="">{l('nothing', 'niczym')}</option>
            {others.map((t) => (
              <option key={t.id} value={t.id}>{t.name}</option>
            ))}
          </select>
          {track.duck && <NumberField label={l('By', 'O ile')} unit="dB" digits={1} min={-60} max={0} value={track.duck.amountDb} onCommit={(amountDb) => editor.edit('Ducking', { type: 'audio.duck', trackId: track.id, by: track.duck!.by, amountDb })} />}
        </div>
      )}
    </div>
  )
}

const Mix = ({ seq }: { seq: Sequence }) => (
  <Section title={l('Mix', 'Miks')}>
    {seq.tracks.filter((t) => t.kind === 'audio').map((t) => <TrackLevel key={t.id} track={t} seq={seq} />)}
  </Section>
)

const FONTS = ['IBM Plex Sans', 'Barlow Condensed']
function StyleFields({ style, onSet, caption }: { style: TextStyle; onSet: (s: Partial<TextStyle>) => void; caption?: boolean }) {
  const color = (label: string, key: 'color' | 'background' | 'outline', none: boolean) => (
    <Field label={label}>
      {(id) => (
        <span className="color">
          <ColorInput id={id} value={style[key] || '#000000'} off={!style[key]} onCommit={(v) => onSet({ [key]: v + (key === 'background' ? 'CC' : '') })} />
          {none && <button type="button" className="quiet" aria-pressed={!style[key]} onClick={() => onSet({ [key]: style[key] ? '' : key === 'background' ? '#000000CC' : '#000000' })}>{style[key] ? l('Remove', 'Usuń') : l('None', 'Brak')}</button>}
        </span>
      )}
    </Field>
  )
  return (
    <>
      <Field label={l('Font', 'Krój')}>
        {(id) => (
          <select id={id} value={style.font} onChange={(e) => onSet({ font: e.target.value })}>
            {[...new Set([...FONTS, style.font])].map((f) => <option key={f}>{f}</option>)}
          </select>
        )}
      </Field>
      <Range label={l('Size', 'Wielkość')} value={style.size} min={0.02} max={0.3} step={0.005} format={(v) => `${(v * 100).toFixed(1)}%`} onCommit={(size) => onSet({ size })} />
      {caption && <Range label={l('Height on screen', 'Wysokość na ekranie')} value={style.y} min={0.05} max={0.95} step={0.01} format={pct} onCommit={(y) => onSet({ y })} />}
      <div className="segments" role="group" aria-label={l('Style', 'Styl')}>
        <button type="button" aria-pressed={style.bold} onClick={() => onSet({ bold: !style.bold })}><b>B</b></button>
        <button type="button" aria-pressed={style.italic} onClick={() => onSet({ italic: !style.italic })}><i>I</i></button>
        {(['left', 'center', 'right'] as const).map((a) => (
          <button key={a} type="button" aria-pressed={style.align === a} onClick={() => onSet({ align: a })}>{{ left: l('Left', 'Lewo'), center: l('Centre', 'Środek'), right: l('Right', 'Prawo') }[a]}</button>
        ))}
      </div>
      {color(l('Colour', 'Kolor'), 'color', false)}
      {color(l('Outline', 'Obrys'), 'outline', true)}
      {color(l('Box', 'Tło'), 'background', true)}
    </>
  )
}

function TitleForm({ clip }: { clip: Clip }) {
  const editor = useEditor()
  if (clip.content.type !== 'text') return null
  const set = (patch: { text?: string; style?: Partial<TextStyle> }) => editor.edit('Title', { type: 'clip.set', clipIds: [clip.id], ...patch })
  return (
    <Section title={l('Text', 'Tekst')}>
      <TextArea label={l('Text', 'Treść')} value={clip.content.text} onCommit={(text) => set({ text })} />
      <StyleFields style={clip.content.style} onSet={(style) => set({ style })} />
    </Section>
  )
}

function CaptionForm({ id, seq }: { id: string; seq: Sequence }) {
  const editor = useEditor()
  const c = seq.captions.find((x) => x.id === id)!
  return (
    <Section title={l('Caption', 'Napis')} action={<Button kind="plain" onClick={() => editor.remove()}>{l('Delete', 'Usuń')}</Button>}>
      <TextArea label={l('Text', 'Treść')} rows={3} value={c.text} onCommit={(text) => editor.edit('Edit caption', { type: 'caption.update', id, text })} />
      <div className="grid2">
        <TimeField label={l('Start', 'Początek')} value={c.start} seq={seq} onCommit={(start) => editor.edit('Move caption', { type: 'caption.update', id, start })} />
        <TimeField label={l('End', 'Koniec')} value={c.end} seq={seq} onCommit={(end) => editor.edit('Move caption', { type: 'caption.update', id, end })} />
      </div>
    </Section>
  )
}

function CaptionLook({ seq }: { seq: Sequence }) {
  const editor = useEditor()
  return (
    <Section title={l('Look of all captions', 'Wygląd wszystkich napisów')}>
      <StyleFields caption style={seq.captionStyle} onSet={(style) => editor.edit('Caption style', { type: 'caption.style', style })} />
    </Section>
  )
}

function Many({ video, audio }: { video: Clip[]; audio: Clip[] }) {
  const editor = useEditor()
  const ids = (list: Clip[]) => list.map((c) => c.id)
  const all = [...video, ...audio]
  const same = <T,>(list: T[], rest: T) => (list.every((x) => x === list[0]) ? list[0]! : rest)
  const linked = all.some((c) => c.link)
  const copied = useUi((u) => u.copied)
  return (
    <Section title={count(all.length, ['clip', 'clips'], ['klip', 'klipy', 'klipów'])}>
      {!!video.length && <Range label={l('Opacity', 'Krycie')} value={same(video.map((c) => c.opacity ?? 1), 1)} min={0} max={1} step={0.01} format={pct} onCommit={(opacity) => editor.edit('Opacity', { type: 'clip.set', clipIds: ids(video), opacity })} />}
      {!!audio.length && <Range label={l('Level', 'Głośność')} value={same(audio.map((c) => c.gainDb ?? 0), 0)} min={-40} max={12} step={0.5} format={db} onCommit={(gainDb) => editor.edit('Level', { type: 'clip.set', clipIds: ids(audio), gainDb })} />}
      <Button onClick={() => editor.edit(linked ? 'Unlink' : 'Link', { type: 'clip.link', clipIds: ids(all), linked: !linked })}>{linked ? l('Unlink picture and sound', 'Rozłącz obraz i dźwięk') : l('Link clips', 'Połącz klipy')}</Button>
      {video.length > 1 && <Button disabled={!copied} onClick={() => editor.pasteLook()}>{l('Paste look', 'Wklej wygląd')}</Button>}
      <Button onClick={() => editor.remove()}>{l('Delete', 'Usuń')}</Button>
    </Section>
  )
}

function SequenceForm({ seq }: { seq: Sequence }) {
  const editor = useEditor()
  const p = useProject()!
  return (
    <Section title={l('Sequence', 'Sekwencja')} action={<Button kind="plain" onClick={() => editor.ui.set({ dialog: { kind: 'sequence' } })}>{l('New', 'Nowa')}</Button>}>
      <dl>
        <dt>{l('Name', 'Nazwa')}</dt>
        <dd>{seq.name}</dd>
        <dt>{l('Picture', 'Obraz')}</dt>
        <dd>{`${seq.width}×${seq.height}`}</dd>
        <dt>{l('Frame rate', 'Klatki')}</dt>
        <dd>{`${Number((seq.rate.num / seq.rate.den).toFixed(3))} ${l('fps', 'kl./s')}`}</dd>
        <dt>{l('Length', 'Długość')}</dt>
        <dd>{`${timecode(seq.rate, durationOf(seq))} (${count(frameAt(seq.rate, durationOf(seq)), ['frame', 'frames'], ['klatka', 'klatki', 'klatek'])})`}</dd>
        <dt>{l('Revision', 'Wersja projektu')}</dt>
        <dd>{p.revision}</dd>
      </dl>
    </Section>
  )
}

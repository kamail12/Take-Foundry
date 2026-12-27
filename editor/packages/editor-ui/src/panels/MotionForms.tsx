// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { NO_MASK, clipEnd, motionOf, valueAt, type Clip, type Direction, type Mask, type Op, type Preset, type Property, type Track, type TransitionKind } from '@takefoundry/editor-client'
import { useState } from 'react'
import { useEditor, useUi } from '../context.ts'
import { l } from '../language.ts'
import { blendName, blends, curveName, curves, directionName, directions, presetName, propertyName, transitionName, transitions } from '../names.ts'
import { Button, Check, Choice, Field, Fold, NumberField, Range, Section, type KeyState } from '../ui/controls.tsx'

type Form = { clip: Clip }
type Patch = Partial<Extract<Op, { type: 'clip.set' }>>
const pct = (v: number) => `${Math.round(v * 100)}%`
const signed = (v: number) => `${v > 0 ? '+' : ''}${Math.round(v * 100)}`

/** Values of a clip under the playhead and what changing them does. */
export function useValues(clip: Clip) {
  const editor = useEditor()
  const t = useUi((u) => Math.min(Math.max(u.playhead, clip.start), clipEnd(clip)))
  const value = (p: Property) => valueAt(clip, p, t)
  const set = (p: Property, v: number) => void editor.setValues(propertyName(p), clip, { [p]: v })
  const key = (p: Property): KeyState => {
    const m = motionOf(clip, p)
    return { state: !m ? 'none' : m.keys.some((k) => k.at === t - clip.start) ? 'here' : 'moves', toggle: () => void editor.toggleKey(clip, p) }
  }
  return { editor, t, value, set, key, change: (label: string, patch: Patch) => void editor.edit(label, { type: 'clip.set', clipIds: [clip.id], ...patch }) }
}

/** Slider of one property, with its keyframe button. */
export function Dial({ clip, p, min = 0, max = 1, step = 0.01, format = pct }: Form & { p: Property; min?: number; max?: number; step?: number; format?: (v: number) => string }) {
  const { value, set, key } = useValues(clip)
  return <Range label={propertyName(p)} value={value(p)} min={min} max={max} step={step} format={format} motion={key(p)} onCommit={(v) => set(p, v)} />
}

const ARROWS: Record<Direction, string> = { left: '←', right: '→', up: '↑', down: '↓' }
const Way = ({ value, onChange }: { value: Direction; onChange: (d: Direction) => void }) => (
  <div className="segments" role="group" aria-label={l('Direction', 'Kierunek')}>
    {directions.map((d) => (
      <button key={d} type="button" aria-pressed={d === value} aria-label={directionName(d)} title={directionName(d)} onClick={() => onChange(d)}>{ARROWS[d]}</button>
    ))}
  </div>
)

const MOVES: [string, string, Preset[]][] = [
  ['Camera', 'Kamera', ['zoomIn', 'zoomOut', 'pan', 'kenBurns', 'orbit', 'shake', 'pulse']],
  ['Entrance', 'Wejście', ['popIn', 'slideIn', 'spinIn', 'blurIn']],
  ['Exit', 'Zejście', ['popOut', 'slideOut', 'blurOut']],
]

export function MovementForm({ clip }: Form) {
  const { editor, t } = useValues(clip)
  const aiming = useUi((u) => u.aiming)
  const [way, setWay] = useState<Direction>('left')
  const title = clip.content.type === 'text'
  const here = (clip.motion ?? []).filter((m) => m.keys.some((k) => k.at === t - clip.start))
  const ease = here[0]?.keys.find((k) => k.at === t - clip.start)?.ease ?? 'inOut'
  const add = (preset: Preset) => void editor.edit(presetName(preset), { type: 'clip.animate', clipIds: [clip.id], preset, direction: way })
  const clear = () => void editor.edit('Remove movement', ...(clip.motion ?? []).map((m): Op => ({ type: 'clip.keys', clipId: clip.id, property: m.property })))
  return (
    <Section title={l('Movement', 'Ruch')} action={!!clip.motion?.length && <Button kind="plain" onClick={clear}>{l('Remove all', 'Usuń cały')}</Button>}>
      <Way value={way} onChange={setWay} />
      {MOVES.map(([en, pl, list]) => (
        <div key={en} className="moves" role="group" aria-label={l(en, pl)}>
          <span>{l(en, pl)}</span>
          {[...list, ...(title && en === 'Entrance' ? ['typewriter' as const] : [])].map((m) => (
            <button key={m} type="button" onClick={() => add(m)}>{presetName(m)}</button>
          ))}
          {en === 'Camera' && <button type="button" aria-pressed={aiming} onClick={() => editor.ui.set({ aiming: !aiming })}>{presetName('focus')}</button>}
        </div>
      ))}
      {!!here.length && typeof ease === 'string' && (
        <Choice label={l('Way to the next key', 'Droga do następnego klucza')} value={ease} options={curves.map((c) => [c, curveName(c)] as const)} onChange={(c) => void editor.edit('Ease', ...here.map((m): Op => ({ type: 'clip.keys', clipId: clip.id, property: m.property, keys: [{ ...m.keys.find((k) => k.at === t - clip.start)!, ease: c }] })))} />
      )}
    </Section>
  )
}

export function TransitionForm({ clip, track }: Form & { track: Track }) {
  const editor = useEditor()
  if (!track.clips.some((c) => c.id !== clip.id && Math.abs(clipEnd(c) - clip.start) < 2)) return null
  const now = clip.transition
  const [kind, direction, color] = [now?.kind ?? 'dissolve', now?.direction ?? 'left', now?.color ?? '#000000']
  const length = (clip.crossfade ?? 0) / 705_600_000
  const send = (patch: { kind?: TransitionKind; direction?: Direction; color?: string; duration?: string }) => void editor.edit('Transition', { type: 'clip.transition', clipId: clip.id, kind, direction, color, duration: `${length || 0.5}s`, ...patch })
  const sound = track.kind === 'audio'
  return (
    <Section title={l('Transition from the previous clip', 'Przejście z poprzedniego klipu')}>
      {!sound && <Choice<TransitionKind | ''> label={l('Kind', 'Rodzaj')} value={length ? kind : ''} options={[['', l('Straight cut', 'Zwykłe cięcie')], ...transitions.map((k) => [k, transitionName(k)] as const)]} onChange={(k) => send(k ? { kind: k } : { duration: '0f' })} />}
      {(sound || !!length) && <Range label={l('Length', 'Długość')} value={length} min={0} max={2} step={0.1} format={(v) => `${v.toFixed(1)} s`} onCommit={(v) => send({ duration: `${v}s` })} />}
      {!!length && ['wipe', 'slide', 'push', 'whip'].includes(kind) && !sound && <Way value={direction} onChange={(d) => send({ direction: d })} />}
      {!!length && kind === 'dip' && !sound && <Field label={l('Colour', 'Kolor')}>{(id) => <ColorInput id={id} value={color} onCommit={(c) => send({ color: c })} />}</Field>}
    </Section>
  )
}

export function SpeedForm({ clip }: Form) {
  const editor = useEditor()
  const ripple = useUi((u) => (u.ripple ? 'all' : 'none')) as 'all' | 'none'
  const playhead = useUi((u) => u.playhead)
  const speed = clip.speed ?? 1
  if (speed === 0) return null
  const set = (patch: { speed?: number; reverse?: boolean }) => void editor.edit('Speed', { type: 'clip.speed', clipId: clip.id, ripple, ...patch })
  const inside = clip.start <= playhead && playhead < clipEnd(clip)
  return (
    <Fold id="speed" title={l('Speed', 'Tempo')} mark={speed !== 1 || clip.reverse}>
      <NumberField label={l('Speed', 'Tempo')} unit="%" digits={1} step={5} min={5} max={5000} value={speed * 100} onCommit={(v) => set({ speed: v / 100 })} />
      <div className="segments" role="group" aria-label={l('Usual speeds', 'Typowe tempa')}>
        {[0.25, 0.5, 1, 2, 4].map((v) => (
          <button key={v} type="button" aria-pressed={speed === v} onClick={() => set({ speed: v })}>{`${v}×`}</button>
        ))}
      </div>
      <Check on={!!clip.reverse} onChange={(reverse) => set({ reverse })}>{l('Backwards', 'Od tyłu')}</Check>
      <Button disabled={!inside} onClick={() => editor.edit('Freeze frame', { type: 'clip.freeze', clipId: clip.id, at: playhead, duration: '2s' })}>{l('Hold this frame for 2 s', 'Zatrzymaj tę klatkę na 2 s')}</Button>
    </Fold>
  )
}

export function LookForms({ clip }: Form) {
  const { change } = useValues(clip)
  const uses = (list: Property[]) => list.some((p) => motionOf(clip, p) || clip.look?.[p as 'blur'])
  const tones: Property[] = ['contrast', 'highlights', 'shadows', 'temperature', 'tint', 'saturation']
  const effects: Property[] = ['blur', 'sharpen', 'glow', 'vignette', 'grain', 'aberration', 'pixelate', 'radius', 'shadow']
  const reset = (list: Property[]) => <Button kind="plain" onClick={() => change('Reset', { look: Object.fromEntries(list.map((p) => [p, 0])) })}>{l('Reset', 'Wyzeruj')}</Button>
  const colour: Property[] = ['exposure', ...tones, 'hue']
  return (
    <>
      <Fold id="colour" title={l('Colour', 'Kolor')} mark={uses(colour)}>
        <Dial clip={clip} p="exposure" min={-3} max={3} step={0.05} format={(v) => `${v > 0 ? '+' : ''}${v.toFixed(2)}`} />
        {tones.map((p) => <Dial key={p} clip={clip} p={p} min={-1} format={signed} />)}
        <Dial clip={clip} p="hue" min={-180} max={180} step={1} format={(v) => `${Math.round(v)}°`} />
        {uses(colour) && reset(colour)}
      </Fold>
      <Fold id="effects" title={l('Effects', 'Efekty')} mark={uses(effects) || !!clip.motionBlur}>
        {effects.map((p) => <Dial key={p} clip={clip} p={p} />)}
        <Range label={l('Motion blur', 'Rozmycie ruchu')} value={clip.motionBlur ?? 0} min={0} max={1} step={0.05} format={pct} onCommit={(motionBlur) => change('Motion blur', { motionBlur })} />
        {uses(effects) && reset(effects)}
      </Fold>
    </>
  )
}

export function MixForms({ clip }: Form) {
  const { value, set, key, change } = useValues(clip)
  const mask: Mask = { ...NO_MASK, ...clip.mask }
  const part = (p: Property) => <NumberField label={propertyName(p)} unit="%" digits={1} value={value(p) * 100} motion={key(p)} onCommit={(v) => set(p, v / 100)} />
  const green = clip.key?.color ? clip.key : null
  return (
    <>
      <Fold id="mask" title={l('Mask', 'Maska')} mark={mask.shape !== 'none'}>
        <div className="segments" role="group" aria-label={l('Shape', 'Kształt')}>
          {([['none', l('None', 'Brak')], ['rectangle', l('Rectangle', 'Prostokąt')], ['ellipse', l('Ellipse', 'Elipsa')]] as const).map(([shape, name]) => (
            <button key={shape} type="button" aria-pressed={mask.shape === shape} onClick={() => change('Mask', { mask: { shape } })}>{name}</button>
          ))}
        </div>
        {mask.shape !== 'none' && (
          <>
            <div className="grid2">{part('maskX')}{part('maskY')}{part('maskW')}{part('maskH')}</div>
            <Range label={l('Soft edge', 'Miękka krawędź')} value={mask.feather} min={0} max={1} step={0.01} format={pct} onCommit={(feather) => change('Mask', { mask: { feather } })} />
            <Check on={mask.invert} onChange={(invert) => change('Mask', { mask: { invert } })}>{l('Show what is outside', 'Pokaż to, co na zewnątrz')}</Check>
          </>
        )}
      </Fold>
      <Fold id="green" title={l('Green screen', 'Zielone tło')} mark={!!green}>
        <Check on={!!green} onChange={(on) => change('Green screen', { key: { color: on ? '#00B140' : '' } })}>{l('Make one colour transparent', 'Zamień jeden kolor w przezroczystość')}</Check>
        {green && (
          <>
            <Field label={l('Colour', 'Kolor')}>{(id) => <ColorInput id={id} value={green.color} onCommit={(color) => change('Green screen', { key: { color } })} />}</Field>
            {([['tolerance', l('Tolerance', 'Tolerancja')], ['softness', l('Soft edge', 'Miękka krawędź')], ['spill', l('Remove the colour cast', 'Usuń zafarb')]] as const).map(([k, name]) => (
              <Range key={k} label={name} value={green[k]} min={0} max={1} step={0.01} format={pct} onCommit={(v) => change('Green screen', { key: { [k]: v } })} />
            ))}
          </>
        )}
      </Fold>
      <Choice label={l('Mix with the picture below', 'Mieszanie z obrazem pod spodem')} value={clip.blend ?? 'normal'} options={blends.map((b) => [b, blendName(b)] as const)} onChange={(blend) => change('Mix', { blend })} />
    </>
  )
}

export function ShapeForm({ clip }: Form) {
  const { change } = useValues(clip)
  if (clip.content.type !== 'solid') return null
  const { color, to = '', angle = 0, aspect = 0 } = clip.content
  const shapes = [[0, l('Whole frame', 'Cały kadr')], [1, '1:1'], [16 / 9, '16:9'], [3, '3:1'], [0.5, '1:2']] as const
  return (
    <Section title={l('Shape', 'Kształt')}>
      <Field label={l('Colour', 'Kolor')}>{(id) => <ColorInput id={id} value={color} onCommit={(c) => change('Colour', { solid: { color: c } })} />}</Field>
      <Check on={!!to} onChange={(on) => change('Gradient', { solid: { to: on ? '#111111' : '' } })}>{l('Gradient', 'Gradient')}</Check>
      {to && (
        <>
          <Field label={l('Second colour', 'Drugi kolor')}>{(id) => <ColorInput id={id} value={to} onCommit={(c) => change('Colour', { solid: { to: c } })} />}</Field>
          <NumberField label={l('Angle', 'Kąt')} unit="°" digits={0} min={-360} max={360} value={angle} onCommit={(v) => change('Gradient', { solid: { angle: v } })} />
        </>
      )}
      <Choice label={l('Proportions', 'Proporcje')} value={String(shapes.find(([a]) => Math.abs(a - aspect) < 0.01)?.[0] ?? aspect)} options={[...shapes.map(([a, name]) => [String(a), name] as const), ...(shapes.some(([a]) => Math.abs(a - aspect) < 0.01) ? [] : [[String(aspect), aspect.toFixed(2)] as const])]} onChange={(a) => change('Shape', { solid: { aspect: Number(a) } })} />
    </Section>
  )
}

/** The system colour picker sends every shade it passes, only the last one is an edit. */
export function ColorInput({ id, value, off, onCommit }: { id: string; value: string; off?: boolean; onCommit: (v: string) => void }) {
  const hex = value.slice(0, 7).toLowerCase()
  const [live, setLive] = useState<string | null>(null)
  const [timer, setTimer] = useState(0)
  const change = (v: string) => {
    setLive(v)
    clearTimeout(timer)
    setTimer(window.setTimeout(() => (onCommit(v.toUpperCase()), setLive(null)), 350))
  }
  return <input id={id} type="color" className={off ? 'off' : ''} value={live ?? hex} onChange={(e) => change(e.target.value)} />
}


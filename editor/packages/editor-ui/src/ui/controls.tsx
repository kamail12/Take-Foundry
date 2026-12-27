// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes, type KeyboardEvent, type ReactNode } from 'react'
import { Icon, type IconName } from '../icons.tsx'
import { l } from '../language.ts'

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { kind?: 'plain' | 'solid' | 'line' }
export function Button({ kind = 'line', className = '', ...rest }: ButtonProps) {
  return <button type="button" className={`button ${kind} ${className}`} {...rest} />
}

/** Every icon has a name for screen readers and a tooltip with its shortcut. */
export function IconButton({ icon, label, keys, on, small, ...rest }: { icon: IconName; label: string; keys?: string; on?: boolean; small?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" className={`icon-button${small ? ' small' : ''}${on ? ' on' : ''}`} aria-label={label} aria-pressed={on} title={keys ? `${label} (${keys})` : label} {...rest}>
      <Icon name={icon} size={small ? 14 : 16} />
    </button>
  )
}

export function Tabs<T extends string>({ value, onChange, items, label }: { value: T; onChange: (v: T) => void; items: { id: T; name: string; badge?: number }[]; label: string }) {
  const move = (e: KeyboardEvent) => {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
    if (!step) return
    e.preventDefault()
    e.stopPropagation()
    const i = items.findIndex((x) => x.id === value)
    onChange(items[(i + step + items.length) % items.length]!.id)
  }
  return (
    <div className="tabs" role="tablist" aria-label={label} onKeyDown={move}>
      {items.map((x) => (
        <button key={x.id} type="button" role="tab" aria-selected={x.id === value} tabIndex={x.id === value ? 0 : -1} onClick={() => onChange(x.id)}>
          {x.name}
          {!!x.badge && <span className="badge">{x.badge}</span>}
        </button>
      ))}
    </div>
  )
}

/** Diamond next to a property: filled on a key, outlined while the property moves. */
export type KeyState = { state: 'none' | 'moves' | 'here'; toggle: () => void }

export function Field({ label, children, motion }: { label: string; children: (id: string) => ReactNode; motion?: KeyState }) {
  const id = useId()
  return (
    <div className="field">
      <span className="field-head">
        <label htmlFor={id}>{label}</label>
        {motion && (
          <button type="button" className={`key ${motion.state}`} aria-pressed={motion.state === 'here'} aria-label={`${l('Keyframe', 'Klucz')}: ${label}`} title={motion.state === 'here' ? l('Remove the key at the playhead', 'Usuń klucz pod głowicą') : l('Add a key at the playhead', 'Dodaj klucz pod głowicą')} onClick={motion.toggle}>
            <svg width="9" height="9" viewBox="0 0 9 9" aria-hidden="true">
              <path d="M4.5.7 8.3 4.5 4.5 8.3.7 4.5z" />
            </svg>
          </button>
        )}
      </span>
      {children(id)}
    </div>
  )
}

export function Choice<T extends string>({ label, value, options, onChange, motion }: { label: string; value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; motion?: KeyState }) {
  return (
    <Field label={label} motion={motion}>
      {(id) => (
        <select id={id} value={value} onChange={(e) => onChange(e.target.value as T)}>
          {options.map(([v, name]) => (
            <option key={v} value={v}>{name}</option>
          ))}
        </select>
      )}
    </Field>
  )
}

export const Check = ({ on, onChange, children, disabled }: { on: boolean; onChange: (v: boolean) => void; children: ReactNode; disabled?: boolean }) => (
  <label className="check">
    <input type="checkbox" checked={on} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
    <span>{children}</span>
  </label>
)

/** Number that is sent when typing is finished: Enter, leaving the field or an arrow key. */
export function NumberField({ label, value, onCommit, unit = '', step = 1, min = -Infinity, max = Infinity, digits = 2, disabled, motion }: { label: string; value: number; onCommit: (v: number) => void; unit?: string; step?: number; min?: number; max?: number; digits?: number; disabled?: boolean; motion?: KeyState }) {
  const shown = String(Number(value.toFixed(digits)))
  const [text, setText] = useState(shown)
  const typing = useRef(false)
  useEffect(() => {
    if (!typing.current) setText(shown)
  }, [shown])
  const send = (raw: string) => {
    typing.current = false
    const v = Number(raw.replace(',', '.').replace(/[^\d.+-]/g, ''))
    if (raw.trim() === '' || Number.isNaN(v)) return setText(shown)
    const next = Math.min(max, Math.max(min, v))
    setText(String(Number(next.toFixed(digits))))
    if (Math.abs(next - value) > 10 ** -digits / 2) onCommit(next)
  }
  return (
    <Field label={label} motion={motion}>
      {(id) => (
        <span className="number">
          <input
            id={id}
            inputMode="decimal"
            value={text}
            disabled={disabled}
            onChange={(e) => ((typing.current = true), setText(e.target.value))}
            onFocus={(e) => e.target.select()}
            onBlur={(e) => typing.current && send(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') send(e.currentTarget.value)
              if (e.key === 'Escape') ((typing.current = false), setText(shown), e.currentTarget.blur())
              if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
                e.preventDefault()
                send(String(Number(text.replace(',', '.')) + (e.key === 'ArrowUp' ? step : -step) * (e.shiftKey ? 10 : 1)))
              }
            }}
          />
          {unit && <span className="unit">{unit}</span>}
        </span>
      )}
    </Field>
  )
}

/** Slider that moves freely and sends one edit when released. */
export function Range({ label, value, min, max, step, format, onCommit, disabled, motion }: { label: string; value: number; min: number; max: number; step: number; format: (v: number) => string; onCommit: (v: number) => void; disabled?: boolean; motion?: KeyState }) {
  const [live, setLive] = useState<number | null>(null)
  const at = live ?? value
  const send = () => {
    if (live !== null && live !== value) onCommit(live)
    setLive(null)
  }
  return (
    <Field label={label} motion={motion}>
      {(id) => (
        <span className="range">
          <input id={id} type="range" min={min} max={max} step={step} value={at} disabled={disabled} style={{ '--at': `${((at - min) / (max - min)) * 100}%` } as object} onChange={(e) => setLive(Number(e.target.value))} onPointerUp={send} onKeyUp={send} onBlur={send} />
          <output htmlFor={id}>{format(at)}</output>
        </span>
      )}
    </Field>
  )
}

/** Text that is sent when the field is left or with Ctrl/⌘ Enter. */
export function TextArea({ label, value, onCommit, rows = 2 }: { label: string; value: string; onCommit: (v: string) => void; rows?: number }) {
  const [text, setText] = useState(value)
  useEffect(() => setText(value), [value])
  const send = () => {
    if (text.trim() && text !== value) onCommit(text)
    else setText(value)
  }
  return (
    <Field label={label}>
      {(id) => <textarea id={id} rows={rows} value={text} onChange={(e) => setText(e.target.value)} onBlur={send} onKeyDown={(e) => e.key === 'Enter' && (e.metaKey || e.ctrlKey) && e.currentTarget.blur()} />}
    </Field>
  )
}

/** Single line that turns into an input on double click or F2. */
export function Rename({ value, onCommit, label }: { value: string; onCommit: (v: string) => void; label: string }) {
  const [text, setText] = useState<string | null>(null)
  if (text === null)
    return (
      <span className="rename" tabIndex={0} role="button" aria-label={`${label}: ${value}`} title={value} onDoubleClick={() => setText(value)} onKeyDown={(e) => (e.key === 'F2' || e.key === 'Enter') && setText(value)}>
        {value}
      </span>
    )
  const send = () => {
    if (text.trim() && text !== value) onCommit(text.trim())
    setText(null)
  }
  return <input className="rename" aria-label={label} autoFocus value={text} onFocus={(e) => e.target.select()} onChange={(e) => setText(e.target.value)} onBlur={send} onKeyDown={(e) => (e.key === 'Enter' ? send() : e.key === 'Escape' && setText(null))} />
}

const unfolded = new Set<string>()
/** A section that stays closed until needed and remembers it for the session. */
export function Fold({ id, title, children, mark }: { id: string; title: string; children: ReactNode; mark?: boolean }) {
  const [open, setOpen] = useState(unfolded.has(id))
  const toggle = () => {
    if (open) unfolded.delete(id)
    else unfolded.add(id)
    setOpen(!open)
  }
  return (
    <section className="section fold">
      <button type="button" className="fold-head" aria-expanded={open} onClick={toggle}>
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
          <path d="M3.5 2 6.5 5 3.5 8" />
        </svg>
        <h3>{title}</h3>
        {mark && <i className="in-use" title={l('In use', 'W użyciu')} />}
      </button>
      {open && children}
    </section>
  )
}

export function Section({ title, children, action }: { title: string; children: ReactNode; action?: ReactNode }) {
  return (
    <section className="section">
      <header>
        <h3>{title}</h3>
        {action}
      </header>
      {children}
    </section>
  )
}

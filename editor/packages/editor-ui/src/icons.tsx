// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

const PATHS = {
  play: 'M5 3.2v9.6L12.8 8z',
  pause: 'M5 3v10M11 3v10',
  back: 'M10.5 3.5 6 8l4.5 4.5M3.5 3.5v9',
  forward: 'M5.5 3.5 10 8l-4.5 4.5M12.5 3.5v9',
  prev: 'M12 3.5 7.5 8l4.5 4.5M7 3.5 2.5 8 7 12.5',
  next: 'M4 3.5 8.5 8 4 12.5M9 3.5 13.5 8 9 12.5',
  split: 'M8 1.5v13M2 5h3.5v6H2M14 5h-3.5v6H14',
  trimStart: 'M3 2v12M6 5h7.5v6H6',
  trimEnd: 'M13 2v12M10 5H2.5v6H10',
  magnet: 'M3 2.5h3V8a2 2 0 0 0 4 0V2.5h3V8A5 5 0 0 1 3 8zM3 5h3M10 5h3',
  ripple: 'M2 4h5v8H2zM9.5 8H14M11.5 5.5 9 8l2.5 2.5',
  swap: 'M2.5 5.5h9M9 3l2.5 2.5L9 8M13.5 10.5h-9M7 8l-2.5 2.5L7 13',
  trash: 'M3 4.5h10M6.5 4V2.5h3V4M4.5 4.5l.6 9h5.8l.6-9M6.8 7v4M9.2 7v4',
  text: 'M3 4V2.8h10V4M8 2.8v10.4M6 13.2h4',
  caption: 'M1.8 3.5h12.4v9H1.8zM4 9.8h5M10.5 9.8H12',
  note: 'M3.5 14.5v-12h9l-2.2 3.2 2.2 3.3h-9',
  region: 'M2.5 5.5v-3h3M10.5 2.5h3v3M13.5 10.5v3h-3M5.5 13.5h-3v-3',
  plus: 'M8 3v10M3 8h10',
  close: 'M4 4l8 8M12 4l-8 8',
  check: 'M3 8.5 6.5 12 13 4.5',
  undo: 'M6 3 2.8 6.2 6 9.4M3 6.2h6.2a3.6 3.6 0 0 1 0 7.2H6',
  redo: 'M10 3l3.2 3.2L10 9.4M13 6.2H6.8a3.6 3.6 0 0 0 0 7.2H10',
  eye: 'M1.5 8S4 3.8 8 3.8 14.5 8 14.5 8 12 12.2 8 12.2 1.5 8 1.5 8zM8 6.2a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6z',
  eyeOff: 'M2 2l12 12M4 5.3C2.4 6.5 1.5 8 1.5 8S4 12.2 8 12.2c1 0 1.9-.3 2.7-.6M6.8 3.9C7.2 3.8 7.6 3.8 8 3.8c4 0 6.5 4.2 6.5 4.2s-.6 1-1.7 2.1',
  lock: 'M4 7.2h8v6H4zM5.5 7V5a2.5 2.5 0 0 1 5 0v2',
  unlock: 'M4 7.2h8v6H4zM5.5 7V5a2.5 2.5 0 0 1 4.9-.7',
  film: 'M2 3h12v10H2zM5 3v10M11 3v10M2 6.3h3M2 9.7h3M11 6.3h3M11 9.7h3',
  sound: 'M2.5 6v4M5.2 4v8M8 2.5v11M10.8 5v6M13.5 6.7v2.6',
  image: 'M2 3h12v10H2zM2 11l3.5-3.5 3 3L10.5 8.5 14 12M10.8 5.6h.01',
  folder: 'M2 4h4l1.5 1.7H14V13H2z',
  gear: 'M8 5.8a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4zM8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6 5 5M11 11l1.4 1.4M12.4 3.6 11 5M5 11l-1.4 1.4',
  camera: 'M1.8 4.5h8.4v7H1.8zM10.2 7l4-2.2v6.4l-4-2.2',
  shape: 'M2.5 2.5h7v7h-7zM9.8 6.4a3.6 3.6 0 1 1-3.4 3.4',
  disk: 'M2 9.5h12v4H2zM3.4 9.5 5 3h6l1.6 6.5M11 11.5h.8',
  search: 'M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM10.3 10.3 14 14',
  agent: 'M3 5.5h10v7H3zM8 5.5V3M6 8.5v1.3M10 8.5v1.3M1.5 8v2.5M14.5 8v2.5',
  export: 'M8 10V2.5M5 5.3 8 2.3l3 3M3 9.5v4h10v-4',
  keyboard: 'M1.5 4h13v8h-13zM4 6.7h.01M6.7 6.7h.01M9.3 6.7h.01M12 6.7h.01M5 9.5h6',
  fit: 'M2 3v10M14 3v10M4.5 8h7M6.5 6l-2 2 2 2M9.5 6l2 2-2 2',
  link: 'M6.5 9.5l3-3M7.5 4.5l1.3-1.3a2.6 2.6 0 0 1 3.9 3.9L11.5 8.5M8.5 11.5l-1.3 1.3a2.6 2.6 0 0 1-3.9-3.9L4.5 7.5',
  pin: 'M8 1.8a4.2 4.2 0 0 1 4.2 4.2C12.2 9.5 8 14.2 8 14.2S3.8 9.5 3.8 6A4.2 4.2 0 0 1 8 1.8zM8 6h.01',
} as const

export type IconName = keyof typeof PATHS
const FILLED = new Set<IconName>(['play'])

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill={FILLED.has(name) ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth={name === 'pause' ? 2.2 : 1.4} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  )
}

const paths = {
  timeline: 'M2 4h16 M4 8h5v3H4z M12 8h5v3h-5z M3 14h6m3 0h6M10.5 2v15.5',
  queue: 'M2 4h16M2 9h7M2 14h7M12.5 7.5l5.5 4-5.5 4z',
  export: 'M10 12.5V2m-4 4 4-4 4 4M4 10H2.5v7h15v-7H16',
  frames: 'M2 4h16v12H2zM6 4v12m8-12v12',
  versions: 'M7 2.5h8a2 2 0 0 1 2 2v8M3 7h10v10H3z',
  fit: 'M2 4v12M18 4v12M5 10h10m-3-3 3 3-3 3M8 7l-3 3 3 3',
  full: 'M2.5 8V3h5m5 0h5v5M2.5 12v5h5m5 0h5v-5',
  annotation:
    'M3.5 3.5h13A1.5 1.5 0 0 1 18 5v8a1.5 1.5 0 0 1-1.5 1.5H9l-5 3v-3h-.5A1.5 1.5 0 0 1 2 13V5a1.5 1.5 0 0 1 1.5-1.5ZM7.5 9h5M10 6.5v5',
  clip: 'M2 4h16v12H2zM2 7h16M6 4v3M10 4v3M14 4v3',
  step: 'M5 4v12M14 5l-6 5 6 5',
  cut: 'M4 4v12M16 4.5 7 10l9 5.5z',
  play: 'M5 3.2v13.6L16.5 10z',
  pause: 'M5 4h3v12H5zM12 4h3v12h-3z',
}
export function EditorIcon({ name, reverse = false }: { name: keyof typeof paths; reverse?: boolean }) {
  const solid = name === 'cut' || name === 'play' || name === 'pause'
  return (
    <svg
      className="editor-icon"
      width="18"
      height="18"
      viewBox="0 0 20 20"
      fill={solid ? 'currentColor' : 'none'}
      stroke="currentColor"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={paths[name]} transform={reverse ? 'translate(20 0) scale(-1 1)' : undefined} />
    </svg>
  )
}

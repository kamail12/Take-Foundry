export const channels = ['music', 'effects', 'red', 'blue', 'narration'] as const
export type Channel = typeof channels[number]
export type Tracks = Partial<Record<Channel, string>>
export const voices = ['M1', 'M2', 'M3', 'M4', 'M5', 'F1', 'F2', 'F3', 'F4', 'F5'] as const
export function initialMix() {
  const base = { volume: 1, muted: false }
  const speech = { ...base, source: 'supertonic', lang: 'pl', speed: 1.05 }
  return {
    music: { ...base, source: 'strings' },
    effects: { ...base, source: 'sea' },
    red: { ...speech, voice: 'M2', text: 'Dziękuję za wspólną podróż!' },
    blue: { ...speech, voice: 'F1', text: 'Do zobaczenia na morzu!' },
    narration: { ...speech, voice: 'M1', text: '', start: 0 },
  }
}
export type Mix = ReturnType<typeof initialMix>
export type Changes = { [K in Channel]?: Partial<Mix[K]> }

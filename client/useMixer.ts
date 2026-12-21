import { useEffect, useRef, useState, type RefObject } from 'react'
import { channels, type Channel, type Mix, type Tracks } from '../server/mix.ts'

type Post = (name: string, args: object) => Promise<boolean>

export function useMixer(
  video: RefObject<HTMLVideoElement | null>,
  file: string | undefined,
  tracks: Tracks | undefined,
  mix: Mix,
  post: Post,
  setError: (s: string) => void
) {
  const elements = useRef<Partial<Record<Channel, HTMLAudioElement>>>({})
  const [values, setValues] = useState<Partial<Record<Channel, number>>>({})
  const timers = useRef<Partial<Record<Channel, ReturnType<typeof setTimeout>>>>({})
  const active = channels.filter((id) => tracks?.[id])
  const rows = active.map((id) => ({
    id,
    file: tracks![id]!,
    volume: values[id] ?? mix[id].volume,
    muted: mix[id].muted,
  }))

  function level(id: Channel, volume: number) {
    setValues((previous) => ({ ...previous, [id]: volume }))
    clearTimeout(timers.current[id])
    timers.current[id] = setTimeout(async () => {
      await post('update_audio', { [id]: { volume } })
      setValues((previous) => (previous[id] === volume ? { ...previous, [id]: undefined } : previous))
    }, 120)
  }
  useEffect(() => {
    for (const row of rows) {
      const el = elements.current[row.id]
      if (el) el.volume = row.volume
    }
  }, [mix, values, file])
  // Video owns transport. Each full-length WAV follows seeks, stalls and resume.
  useEffect(() => {
    const player = video.current
    if (!player) return
    const sources = active.map((id) => elements.current[id]!)
    const pause = () => sources.forEach((el) => el.pause())
    const sync = () => {
      for (const el of sources) {
        if (el.paused || Math.abs(el.currentTime - player.currentTime) > 0.08)
          el.currentTime = player.currentTime
      }
    }
    const play = () => {
      sync()
      for (const el of sources)
        void el.play().catch((e) => {
          if (e.name !== 'AbortError') setError(String(e))
        })
    }
    player.addEventListener('playing', play)
    player.addEventListener('waiting', pause)
    player.addEventListener('seeking', pause)
    player.addEventListener('pause', pause)
    player.addEventListener('timeupdate', sync)
    return () => {
      pause()
      player.removeEventListener('playing', play)
      player.removeEventListener('waiting', pause)
      player.removeEventListener('seeking', pause)
      player.removeEventListener('pause', pause)
      player.removeEventListener('timeupdate', sync)
    }
  }, [file])
  return {
    rows,
    level,
    bind: (id: Channel, el: HTMLAudioElement | null) => {
      elements.current[id] = el ?? undefined
    },
    toggle: (id: Channel) => post('update_audio', { [id]: { muted: !mix[id].muted } }),
  }
}

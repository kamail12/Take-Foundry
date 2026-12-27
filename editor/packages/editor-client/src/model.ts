// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Annotation, Asset, Clip, Project, Sequence, Track } from './schema.ts'

export const clipEnd = (c: Clip) => c.start + c.duration
export const assetIdOf = (c: Clip) => (c.content.type === 'media' ? c.content.assetId : null)

/** The project as the interface receives it: transcripts by size only, thumbnail sheets added. */
export type Doc = Omit<Project, 'transcripts'> & {
  transcripts?: { assetId: string; language: string; words: number }[]
  sheets: Record<string, Sheet>
}

export type Sheet = { count: number; columns: number; rows: number; width: number; height: number; interval: number }

export const activeOf = (p: Doc): Sequence => p.sequences.find((s) => s.id === p.activeSequence) ?? p.sequences[0]!
export const durationOf = (s: Sequence) =>
  Math.max(0, ...s.tracks.map((t) => (t.clips.length ? clipEnd(t.clips.at(-1)!) : 0)), ...s.captions.map((c) => c.end))
export const assetOf = (p: Doc, id: string | null | undefined): Asset | undefined => p.assets.find((a) => a.id === id)
export function findClip(s: Sequence, id: string): { clip: Clip; track: Track } | null {
  for (const track of s.tracks) {
    const clip = track.clips.find((c) => c.id === id)
    if (clip) return { clip, track }
  }
  return null
}
/** A clip with everything linked to it. */
export function withLinked(s: Sequence, ids: string[]): string[] {
  const links = new Set(ids.map((id) => findClip(s, id)?.clip.link).filter(Boolean))
  const all = s.tracks.flatMap((t) => t.clips).filter((c) => ids.includes(c.id) || (c.link && links.has(c.link)))
  return all.map((c) => c.id)
}
export const isOpen = (n: Annotation) => !n.resolution
export const isDetached = (n: Annotation) => n.placement.link === 'detached'

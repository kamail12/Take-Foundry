// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { Store, type Client } from '@takefoundry/editor-client'

/** Waveforms and thumbnail sheets, fetched once per asset when something needs to draw them. */
export class MediaCache {
  readonly loaded = new Store({ version: 0 })
  private peaks = new Map<string, Uint8Array | null>()
  private sheets = new Map<string, ImageBitmap | null>()
  private client: Client

  constructor(client: Client) {
    this.client = client
  }

  clear() {
    this.peaks.clear()
    this.sheets.forEach((b) => b?.close())
    this.sheets.clear()
  }

  private get<T>(map: Map<string, T | null>, id: string, load: () => Promise<T>): T | null {
    // Preparation in the engine comes first, asking earlier would only wait in line.
    if (this.client.shared.value.media[id]?.state !== 'ready') return null
    if (!map.has(id)) {
      map.set(id, null)
      load()
        .then((v) => {
          map.set(id, v)
          this.loaded.set({ version: this.loaded.value.version + 1 })
        })
        .catch(() => {})
    }
    return map.get(id) ?? null
  }

  /** Loudest sample per 10 ms, 0 to 255. */
  waveform = (id: string) => this.get(this.peaks, id, async () => new Uint8Array(await this.client.blob('peaks', { asset: id })))
  sheet = (id: string) => this.get(this.sheets, id, async () => createImageBitmap(new Blob([await this.client.blob('thumbs', { asset: id })], { type: 'image/jpeg' })))
}

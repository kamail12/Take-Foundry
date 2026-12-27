// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { open, save } from '@tauri-apps/plugin-dialog'
import { EngineError, type Transport } from '@takefoundry/editor-client'
import type { Platform } from '@takefoundry/editor-ui'

const refuse = (e: unknown): never => {
  throw new EngineError(typeof e === 'object' && e ? e : { message: String(e) })
}

/** Talks to the engine inside the same process. Pictures and sound travel as raw bytes. */
export const tauriTransport: Transport = {
  call: (name, args = {}) => invoke('call', { name, args }).catch(refuse),
  blob: (kind, query) => invoke<ArrayBuffer>('blob', { kind, query: Object.fromEntries(Object.entries(query).map(([k, v]) => [k, String(v)])) }).catch(refuse),
}

export const tauriPlatform: Platform = {
  overlayTitle: navigator.userAgent.includes('Mac'),
  onMenu(f) {
    const off = listen<string>('menu', (e) => f(e.payload))
    return () => void off.then((stop) => stop())
  },
  async pickFiles({ title, extensions }) {
    const files = await open({ title, multiple: true, ...(extensions && { filters: [{ name: title, extensions }] }) })
    return files ?? []
  },
  pickFolder: (title) => open({ title, directory: true }),
  saveFile: (title, name) => save({ title, defaultPath: name, filters: [{ name: name.split('.').at(-1)!.toUpperCase(), extensions: [name.split('.').at(-1)!] }] }),
  reveal: (path) => invoke<void>('reveal', { path }).catch(refuse),
  onDrop(f) {
    const off = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === 'drop') f(e.payload.paths)
    })
    return () => void off.then((stop) => stop())
  },
}

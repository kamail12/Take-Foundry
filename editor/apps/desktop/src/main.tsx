// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { httpTransport } from '@takefoundry/editor-client'
import { TakeFoundryEditor, language, type Editor } from '@takefoundry/editor-ui'
import { createRoot } from 'react-dom/client'

declare global {
  interface Window {
    /** For measurements and end-to-end tests. */
    takefoundry?: Editor
  }
}

document.documentElement.lang = language.value.lang
const root = createRoot(document.getElementById('root')!)
const ready = (e: Editor) => void (window.takefoundry = e)

if ('__TAURI_INTERNALS__' in window) {
  const { tauriTransport, tauriPlatform } = await import('./tauri.ts')
  root.render(<TakeFoundryEditor transport={tauriTransport} platform={tauriPlatform} onReady={ready} />)
} else {
  // Served by `takefoundry serve`: the key arrives in the address and leaves it at once.
  const token = new URLSearchParams(location.hash.slice(1)).get('token') ?? sessionStorage.getItem('tf-token') ?? ''
  sessionStorage.setItem('tf-token', token)
  history.replaceState(null, '', location.pathname)
  root.render(<TakeFoundryEditor transport={httpTransport('', token)} onReady={ready} />)
}

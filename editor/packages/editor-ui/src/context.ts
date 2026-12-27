// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Shared } from '@takefoundry/editor-client'
import { createContext, useContext, useSyncExternalStore } from 'react'
import type { Editor, Ui } from './editor.ts'

export const EditorContext = createContext<Editor>(null!)
export const useEditor = () => useContext(EditorContext)

/** Selectors must return stored values or primitives, never fresh objects. */
export function useUi<T>(f: (u: Ui) => T): T {
  const { ui } = useEditor()
  return useSyncExternalStore(ui.subscribe, () => f(ui.value))
}
export function useShared<T>(f: (s: Shared) => T): T {
  const { shared } = useEditor().client
  return useSyncExternalStore(shared.subscribe, () => f(shared.value))
}
/** The project on screen: the current one or the proposal under review. */
export function useProject() {
  const proposal = useUi((u) => u.proposal)
  const project = useShared((s) => s.project)
  return proposal ?? project
}

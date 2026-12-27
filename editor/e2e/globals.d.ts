// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import type { Editor } from '@takefoundry/editor-ui'

declare global {
  interface Window {
    takefoundry?: Editor
  }
}

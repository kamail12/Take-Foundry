// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: 'e2e',
  globalSetup: './e2e/media.ts',
  timeout: 60_000,
  expect: { timeout: 15_000 },
  workers: 3,
  reporter: [['list']],
  use: { viewport: { width: 1440, height: 900 }, locale: 'en-US', actionTimeout: 10_000, trace: 'retain-on-failure' },
  // WebKit draws the window on macOS and Linux, Chromium on Windows.
  projects: [{ name: 'webkit', use: { browserName: 'webkit' } }, { name: 'chromium', use: { browserName: 'chromium' } }],
})

// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

export const MEDIA = join(tmpdir(), 'takefoundry-e2e-media-2')

/** Synthetic footage: every frame differs, the left half is red in one file and blue in the other. */
export default function setup() {
  mkdirSync(MEDIA, { recursive: true })
  const make = (name: string, ...args: string[]) => {
    const out = join(MEDIA, name)
    if (!existsSync(out)) execFileSync('cargo', ['run', '-q', '-p', 'tf-media', '--example', 'footage', '--', out, ...args], { cwd: resolve(import.meta.dirname, '..'), stdio: 'inherit' })
  }
  make('red.mp4', '1280x720', '30', '10', '440', 'C02020')
  make('blue.mp4', '1280x720', '30', '8', '660', '2040C0')
  make('music.wav', '220', '30')
  make('logo.png', '200x100', '20C060')
  const words = 'we start here and this part is far too long so cut it now please thank you'.split(' ').map((text, i) => ({ text, start: 0.5 + i * 0.5, end: 0.9 + i * 0.5 }))
  writeFileSync(join(MEDIA, 'words.json'), JSON.stringify({ words }))
}

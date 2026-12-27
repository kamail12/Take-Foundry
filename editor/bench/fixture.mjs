// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Builds the benchmark footage in FOLDER with the encoder of the editor and a voice of macOS. Nothing is
// downloaded. Usage: node bench/fixture.mjs FOLDER [MINUTES]
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const [folder, minutes] = [resolve(process.argv[2]), Number(process.argv[3] ?? 2.5)]
const here = import.meta.dirname
mkdirSync(folder, { recursive: true })
const at = (name) => join(folder, name)
const seconds = String(Math.round(minutes * 60))
execFileSync('cargo', ['build', '--release', '-q', '-p', 'tf-media', '--example', 'footage'], { cwd: join(here, '..'), stdio: 'inherit' })
const footage = (...args) => execFileSync(join(here, '../target/release/examples/footage'), args, { stdio: 'inherit' })
if (!existsSync(at('narration.json'))) {
  execFileSync('swift', [join(here, 'narrate.swift'), join(here, 'narration.txt'), at('narration.wav'), at('narration.json')], { stdio: 'inherit' })
}
footage(at('gameplay.mp4'), '1920x1080', '60', seconds)
footage(at('screen.mp4'), '1512x982', '30', String(Math.min(60, Number(seconds))), '330')
footage(at('music.wav'), '110', String(Number(seconds) + 10))
footage(at('badge.png'), '720x180', 'D92D20')
writeFileSync(at('about.json'), JSON.stringify({ seconds: Number(seconds) }))

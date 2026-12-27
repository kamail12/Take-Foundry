// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Keeps the computer busy: all processor cores, the graphics chip, or both.
import { execFile, spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { availableParallelism } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { connect } from './mcp.mjs'

/** Four hundred boxes with shadows under a moving camera. */
export const BALL = `import * as THREE from 'three'
export default ({ canvas, width, height, params }) => {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true })
  renderer.setSize(width, height, false)
  renderer.shadowMap.enabled = true
  const scene = new THREE.Scene()
  scene.background = new THREE.Color('#120808')
  const camera = new THREE.PerspectiveCamera(45, width / height, 0.1, 100)
  const light = new THREE.DirectionalLight('#fff', 3)
  light.position.set(3, 6, 4)
  light.castShadow = true
  scene.add(light, new THREE.HemisphereLight('#ff8080', '#200', 1))
  const box = new THREE.BoxGeometry()
  for (let i = 0; i < 400; i++) {
    const m = new THREE.Mesh(box, new THREE.MeshStandardMaterial({ color: i % 3 ? '#8a1010' : '#eee' }))
    m.position.set((i % 20) - 10, Math.sin(i * 7) + 1, Math.floor(i / 20) - 10)
    m.castShadow = m.receiveShadow = true
    scene.add(m)
  }
  return (t) => {
    camera.position.set(Math.sin(t / 2) * 14, 7, Math.cos(t / 2) * 14)
    camera.lookAt(0, 0, 0)
    renderer.render(scene, camera)
    return camera
  }
}`

/** `--load`, `--load=processor` or `--load=graphics` among the arguments. */
export const kindOf = (args) => { const a = args.find((x) => x.startsWith('--load')); return a && (a.split('=')[1] ?? 'both') }

/** Starts the load and returns what ends it. */
export async function load(bin, folder, kind) {
  const others = []
  if (kind !== 'graphics') {
    // Ends by itself after five minutes, whatever happens to this script.
    for (let i = 0; i < availableParallelism(); i++) others.push(spawn(process.execPath, ['-e', 'const end = Date.now() + 3e5; let x = 1; while (Date.now() < end) for (let i = 0; i < 1e7; i++) x = Math.sqrt(x + i)'], { stdio: 'ignore' }))
  }
  process.on('exit', () => others.forEach((c) => c.kill()))
  let gpu
  if (kind !== 'processor') {
    // Another assistant draws a long scene the whole time.
    const busy = join(folder, 'busy')
    if (!existsSync(join(busy, 'project.json'))) await promisify(execFile)(bin, ['new', busy, '--size', '2560x1440', '--fps', '60'])
    gpu = await connect(bin, ['--project', busy])
    await gpu.tool('scene_write', { scene: 'busy', files: { 'scene.js': BALL } })
    await gpu.tool('scene_render', { scene: 'busy', seconds: 600, wait: 0, params: { run: Date.now() } })
  }
  await new Promise((r) => setTimeout(r, 4000))
  return async () => {
    others.forEach((c) => c.kill())
    if (!gpu) return
    for (const x of (await gpu.tool('scene_status')).making) await gpu.tool('scene_cancel', { id: x.id }).catch(() => {})
    await gpu.close()
  }
}

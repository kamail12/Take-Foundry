// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Copies the parts of Three.js that code scenes may import into crates/tf-scene/vendor/three.
//   npm pack three && tar xzf three-*.tgz && node scripts/three.mjs package
// Leaves out what needs WebGPU, input devices or a network, and whatever depends on it.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'

const from = resolve(process.argv[2] ?? 'package')
const jsm = join(from, 'examples/jsm')
const to = resolve(import.meta.dirname, '../crates/tf-scene/vendor/three')
const folders = ['animation', 'curves', 'effects', 'environments', 'geometries', 'lights', 'lines', 'materials', 'math', 'modifiers', 'objects', 'postprocessing', 'shaders', 'utils']
const loaders = ['BVHLoader', 'ColladaLoader', 'EXRLoader', 'FBXLoader', 'FontLoader', 'GLTFLoader', 'HDRLoader', 'LUTCubeLoader', 'MTLLoader', 'OBJLoader', 'PCDLoader', 'PLYLoader', 'RGBELoader', 'STLLoader', 'SVGLoader', 'TTFLoader', 'UltraHDRLoader']

const files = (dir) => readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile() && e.name.endsWith('.js')).map((e) => join(e.parentPath, e.name))
const wanted = [...folders.flatMap((f) => files(join(jsm, f))), ...loaders.map((l) => join(jsm, 'loaders', `${l}.js`)).filter(existsSync)]

/** Everything a file imports, or null when part of it is not available in scenes. */
const seen = new Map()
function closure(file) {
  if (seen.has(file)) return seen.get(file)
  const all = new Set([file])
  seen.set(file, all)
  const names = [...readFileSync(file, 'utf8').matchAll(/^(?:import|export)\b[^;']*?(?:from\s*)?'([^']+)'/gm)].map((m) => m[1])
  for (const name of names) {
    if (name === 'three') continue
    const next = name.startsWith('.') ? resolve(dirname(file), name) : name.startsWith('three/addons/') ? join(jsm, name.slice(13)) : null
    const inner = next && existsSync(next) ? closure(next) : null
    if (!inner) {
      seen.set(file, null)
      return null
    }
    inner.forEach((f) => all.add(f))
  }
  return all
}

const keep = new Set(wanted.flatMap((f) => [...(closure(f) ?? [])]))
rmSync(to, { recursive: true, force: true })
mkdirSync(to, { recursive: true })
for (const f of ['build/three.module.js', 'build/three.core.js', 'LICENSE']) cpSync(join(from, f), join(to, f.split('/').pop()))
for (const f of keep) cpSync(f, join(to, 'addons', relative(jsm, f)))
writeFileSync(join(to, 'VERSION'), `${JSON.parse(readFileSync(join(from, 'package.json'), 'utf8')).version}\n`)
console.log(`${keep.size} addons; left out: ${wanted.filter((f) => !closure(f)).map((f) => relative(jsm, f)).join(', ')}`)

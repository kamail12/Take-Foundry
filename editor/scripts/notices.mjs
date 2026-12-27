// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Collects licences of everything that ends up in the app: crates, npm packages, fonts.
// Writes THIRD_PARTY_NOTICES.md (committed) and, with --texts FILE, every licence text (bundled).
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const root = join(import.meta.dirname, '..')
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'] })
const isLicence = (f) => /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f) && !/\.(rs|html)$/i.test(f)
const textsIn = (dir) => readdirSync(dir, { withFileTypes: true }).filter((f) => f.isFile() && isLicence(f.name)).map((f) => readFileSync(join(dir, f.name), 'utf8').trim())

/** Crates reachable from the window through normal dependencies, on every system it is built for. */
function crates() {
  const found = new Map()
  for (const target of ['aarch64-apple-darwin', 'x86_64-apple-darwin', 'x86_64-pc-windows-msvc']) {
    const d = JSON.parse(run('cargo', ['metadata', '--format-version', '1', '--filter-platform', target]))
    const packages = new Map(d.packages.map((p) => [p.id, p]))
    const nodes = new Map(d.resolve.nodes.map((n) => [n.id, n]))
    const todo = d.packages.filter((p) => p.name === 'takefoundry-editor').map((p) => p.id)
    const seen = new Set()
    while (todo.length) {
      const id = todo.pop()
      if (seen.has(id)) continue
      seen.add(id)
      for (const dep of nodes.get(id).deps) if (dep.dep_kinds.some((k) => k.kind === null)) todo.push(dep.pkg)
    }
    for (const id of seen) {
      const p = packages.get(id)
      if (p.source) found.set(`${p.name} ${p.version}`, { name: p.name, version: p.version, licence: p.license ?? 'see its files', url: p.repository ?? `https://crates.io/crates/${p.name}`, dir: dirname(p.manifest_path) })
    }
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
}

function npm() {
  const found = new Map()
  const visit = (name) => {
    const dir = join(root, 'node_modules', name)
    if (found.has(name) || !existsSync(dir)) return
    const p = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))
    if (!p.name.startsWith('@takefoundry/')) found.set(name, { name, version: p.version, licence: p.license, url: `https://www.npmjs.com/package/${name}`, dir })
    Object.keys(p.dependencies ?? {}).forEach(visit)
  }
  Object.keys(JSON.parse(readFileSync(join(root, 'apps/desktop/package.json'), 'utf8')).dependencies).forEach(visit)
  return [...found.values()].filter((p) => p.version).sort((a, b) => a.name.localeCompare(b.name))
}

const rust = crates()
const js = npm()
const forbidden = [...rust, ...js].filter((p) => /GPL/.test(p.licence) && !/ OR /.test(p.licence))
if (forbidden.length) throw new Error(`Copyleft licences need a decision first: ${forbidden.map((p) => p.name).join(', ')}`)

/** Code that scenes may import. It is copied by scripts/three.mjs and embedded in the program. */
const vendor = join(root, 'crates/tf-scene/vendor/three')
const three = readFileSync(join(vendor, 'VERSION'), 'utf8').trim()
const head = (file, from, to) => {
  const s = readFileSync(join(vendor, 'addons', file), 'utf8')
  const [a, b] = [s.indexOf(from), s.indexOf(to)]
  if (a < 0 || b < a) throw new Error(`The licence in ${file} has moved`)
  return s.slice(a, b).split('\n').map((l) => l.replace(/^(\s*(\/\/|\*)\s?)+/, '')).join('\n').trim()
}
const scenes = [
  { name: 'Three.js', version: three, licence: 'MIT', url: 'https://threejs.org', by: 'Copyright © 2010-2026 three.js authors', text: () => readFileSync(join(vendor, 'LICENSE'), 'utf8') },
  { name: 'fflate', licence: 'MIT', url: 'https://github.com/101arrowz/fflate', by: 'Copyright © Arjun Barrett', text: () => readFileSync(join(root, 'crates/tf-scene/licences/fflate.txt'), 'utf8') },
  { name: 'meshoptimizer', licence: 'MIT', url: 'https://github.com/zeux/meshoptimizer', by: 'Copyright © 2016-2026 Arseny Kapoulkine', text: () => readFileSync(join(root, 'crates/tf-scene/licences/meshoptimizer.txt'), 'utf8') },
  { name: 'potpack', licence: 'ISC', url: 'https://github.com/mapbox/potpack', by: 'Copyright © 2018 Mapbox', text: () => head('libs/potpack.module.js', ' * ISC License', ' */') },
  { name: 'TinyEXR and OpenEXR, parts in the EXR loader', licence: 'BSD-3-Clause', url: 'https://github.com/syoyo/tinyexr', by: 'Copyright © 2014-2017 Syoyo Fujita, © 2002 Industrial Light & Magic', text: () => head('loaders/EXRLoader.js', '// Copyright (c) 2014', '// // End of OpenEXR license') },
]

const table = (list) => ['| Package | Version | Licence |', '| --- | --- | --- |', ...list.map((p) => `| [${p.name}](${p.url}) | ${p.version} | ${p.licence} |`)].join('\n')
const mpl = rust.filter((p) => /MPL/.test(p.licence))
const body = `# Third-party notices

Take Foundry is licensed under the Apache License 2.0, see \`LICENSE\` and \`NOTICE\` in the repository.
This file lists the third-party software and fonts that ship inside the editor. The full licence
texts are installed with the app, in \`licenses/THIRD_PARTY_LICENSES.txt\`.

The lists are generated from the lock files with \`npm run notices\`.

## Fonts

| Font | Copyright | Licence |
| --- | --- | --- |
| IBM Plex Sans | Copyright © 2017 IBM Corp. with Reserved Font Name "Plex" | SIL Open Font License 1.1 |
| Barlow Condensed | Copyright 2017 The Barlow Project Authors (https://github.com/jpt/barlow) | SIL Open Font License 1.1 |

The licence texts lie next to the font files.

## Independent JPEG Group

This software is based in part on the work of the Independent JPEG Group.

## Mozilla Public License 2.0

These packages are used unchanged. Their source is available at the linked addresses:
${mpl.map((p) => `[${p.name}](${p.url}) ${p.version}`).join(', ')}.

## Rust packages

Where a package offers a choice of licences that includes Apache-2.0 or MIT, that one is used.

${table(rust)}

## Libraries for scenes from code

Three.js ships unchanged as source files, together with the libraries its add-ons bring along.

| Library | Copyright | Licence |
| --- | --- | --- |
${scenes.map((s) => `| [${s.name}](${s.url})${s.version ? ` ${s.version}` : ''} | ${s.by} | ${s.licence} |`).join('\n')}

## JavaScript packages

${table(js)}
`
writeFileSync(join(root, 'THIRD_PARTY_NOTICES.md'), body)

const at = process.argv.indexOf('--texts')
if (at > 0) {
  const out = join(root, process.argv[at + 1])
  const fonts = [
    ['IBM Plex Sans', 'packages/editor-ui/src/assets/ibmplexsans-OFL.txt'],
    ['Barlow Condensed', 'packages/editor-ui/src/assets/barlowcondensed-OFL.txt'],
  ].map(([name, file]) => ({ who: name, text: readFileSync(join(root, file), 'utf8').trim() }))
  const texts = new Map()
  const without = []
  for (const p of [...rust, ...js]) {
    const own = textsIn(p.dir)
    if (!own.length) without.push(`${p.name} ${p.version}: ${p.licence}, ${p.url}`)
    for (const t of own) texts.set(t, [...(texts.get(t) ?? []), `${p.name} ${p.version}`])
  }
  for (const f of fonts) texts.set(f.text, [f.who])
  for (const s of scenes) texts.set(s.text().trim(), [s.name])
  const line = '='.repeat(80)
  mkdirSync(dirname(out), { recursive: true })
  writeFileSync(out, [...texts].map(([text, who]) => `${line}\n${[...new Set(who)].join('\n')}\n${line}\n\n${text}\n`).join('\n') + `\n${line}\nPackages published without a licence file\n${line}\n\n${without.join('\n')}\n`)
  console.log(`${texts.size} licence texts, ${without.length} packages publish none`)
}
console.log(`${rust.length} crates, ${js.length} npm packages`)

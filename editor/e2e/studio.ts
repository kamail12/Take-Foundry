// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

import { test as base, expect, type Page } from '@playwright/test'
import { spawn, execFileSync, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { mkdtempSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { MEDIA } from './media.ts'

const ROOT = resolve(import.meta.dirname, '..')
const BIN = process.env.TAKEFOUNDRY_BIN ?? join(ROOT, 'target/debug/takefoundry')
const T = 705_600_000

/** A real assistant's connection: the MCP server on standard input and output. */
class Agent {
  private child: ChildProcessWithoutNullStreams
  private answers = new Map<number, (v: any) => void>()
  private next = 0
  constructor(home: string) {
    this.child = spawn(BIN, ['mcp'], { env: { ...process.env, TAKEFOUNDRY_HOME: home } })
    createInterface({ input: this.child.stdout }).on('line', (l) => {
      const v = JSON.parse(l)
      this.answers.get(v.id)?.(v.result)
    })
  }
  private ask(method: string, params: object): Promise<any> {
    const id = ++this.next
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
    return new Promise((r) => this.answers.set(id, r))
  }
  async start() {
    await this.ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e', version: '1' } })
    return this
  }
  async tool(name: string, args: object = {}) {
    const r = await this.ask('tools/call', { name, arguments: args })
    const value = JSON.parse(r.content[0].text)
    if (r.isError) throw new Error(JSON.stringify(value))
    return value
  }
  stop() {
    this.child.kill()
  }
}

export class Studio {
  page: Page
  dir: string
  private home: string
  private server?: ChildProcessWithoutNullStreams
  private agents: Agent[] = []
  /** Where the engine keeps things. A test may let the person choose instead. */
  env: Record<string, string | undefined>
  constructor(page: Page) {
    this.page = page
    this.home = mkdtempSync(join(tmpdir(), 'tf-e2e-'))
    this.dir = join(this.home, 'Film')
    this.env = { ...process.env, TAKEFOUNDRY_HOME: this.home }
  }
  /** Like the first start: nobody has chosen a folder yet. */
  unsettled() {
    this.env = { ...process.env, TAKEFOUNDRY_HOME: undefined, TAKEFOUNDRY_POINTER: join(this.home, 'location.txt') }
    return realpathSync(this.home)
  }
  cli(...args: string[]) {
    return JSON.parse(execFileSync(BIN, args, { env: this.env, encoding: 'utf8' }) || 'null')
  }
  /** A project with red (10 s) and blue (8 s) after each other, with sound. */
  prepare(files = ['red.mp4', 'blue.mp4'], place = files) {
    this.cli('new', this.dir, '--title', 'Film', '--size', '1280x720', '--fps', '30')
    const added = this.cli('add', this.dir, ...files.map((f) => join(MEDIA, f)))
    const ids: string[] = added.assets
    if (place.length) this.cli('edit_batch', JSON.stringify({ label: 'Setup', ops: place.map((f) => ({ type: 'clip.insert', assetId: ids[files.indexOf(f)] })), expectedRevision: added.revision }), '--project', this.dir)
    return ids
  }
  async open(folder: string | null = this.dir) {
    this.server = spawn(BIN, ['serve', ...(folder ? [folder] : []), '--ui', join(ROOT, 'apps/desktop/dist')], { env: this.env })
    const url = await new Promise<string>((done, fail) => {
      createInterface({ input: this.server!.stdout }).once('line', done)
      this.server!.stderr.once('data', (d) => fail(new Error(String(d))))
    })
    await this.page.goto(url)
    // An empty list of media says nothing: the project itself may not have arrived yet.
    const ready = () => {
      const { project, media } = window.takefoundry?.client.shared.value ?? {}
      return !!project && !!media && project.assets.every((a) => media[a.id]?.state === 'ready')
    }
    if (folder) await expect.poll(() => this.page.evaluate(ready), { timeout: 45_000 }).toBe(true)
  }
  async close() {
    const gone = new Promise((r) => (this.server ? this.server.once('exit', r) : r(0)))
    this.server?.kill()
    await gone
    this.server = undefined
  }
  async agent() {
    const a = await new Agent(this.home).start()
    this.agents.push(a)
    return a
  }
  async end() {
    this.agents.forEach((a) => a.stop())
    await this.close()
    rmSync(this.home, { recursive: true, force: true })
  }

  state = <R>(f: (e: NonNullable<Window['takefoundry']>) => R): Promise<R> => this.page.evaluate(`(${f})(window.takefoundry)`) as Promise<R>
  /** Frame under the playhead. */
  frame = () => this.page.evaluate((t) => Math.round((window.takefoundry!.ui.value.playhead * 30) / t), T)
  /** Clips as [track name, start frame, length in frames, first source frame]. */
  clips = () =>
    this.page.evaluate((t) => {
      const f = (x: number) => Math.round((x * 30) / t)
      const p = window.takefoundry!.project
      if (!p) return []
      return p.sequences.find((s) => s.id === p.activeSequence)!.tracks.flatMap((k) => k.clips.map((c) => [k.name, f(c.start), f(c.duration), f(c.sourceIn)] as const))
    }, T)
  async goto(frame: number) {
    await this.page.evaluate(([f, t]) => window.takefoundry!.seek((f! * t!) / 30), [frame, T])
    await expect(this.page.getByTestId('preview')).toHaveAttribute('data-frame', String(frame))
  }
  /** Colour of the preview at a point given in fractions. */
  color = (x: number, y: number) =>
    this.page.getByTestId('preview').evaluate((c: HTMLCanvasElement, [x, y]) => [...c.getContext('2d')!.getImageData(Math.floor(c.width * x!), Math.floor(c.height * y!), 1, 1).data.slice(0, 3)], [x, y])
  async drag(from: { x: number; y: number }, dx: number, dy = 0, keys: { modifiers?: string[] } = {}) {
    const { mouse, keyboard } = this.page
    await mouse.move(from.x, from.y)
    await mouse.down()
    for (const k of keys.modifiers ?? []) await keyboard.down(k)
    await mouse.move(from.x + dx / 2, from.y + dy / 2, { steps: 3 })
    await mouse.move(from.x + dx, from.y + dy, { steps: 3 })
    await mouse.up()
    for (const k of keys.modifiers ?? []) await keyboard.up(k)
  }
  async clipBox(n: number) {
    return (await this.page.locator('[data-clip]').nth(n).boundingBox())!
  }
  /** Pixels per second on the timeline. */
  zoom = () => this.state((e) => e.ui.value.zoom)
}

export const test = base.extend<{ studio: Studio }>({
  studio: async ({ page }, use) => {
    const errors: string[] = []
    page.on('pageerror', (e) => errors.push(e.message))
    const s = new Studio(page)
    await use(s)
    await s.end()
    expect(errors).toEqual([])
  },
})
export { expect, MEDIA }

import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js'
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { Studio } from '../server/studio.ts'
import { newProject } from '../server/project.ts'
import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js'

test('real stdio tools share UI feedback and queue without arbitrary paths or approval', async (t) => {
  const { listen } = await import('../server/http.ts')
  const dir = mkdtempSync(join(tmpdir(), 'studio-'))
  const film = newProject()
  film.shots[1].duration = 0.5
  const { server, url, port } = await listen(new Studio(dir, film), 0)
  const client = new Client({ name: 'review', version: '1' })
  t.after(async () => {
    await client.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: ['server/mcp.ts'],
      env: { STUDIO_PORT: String(port) },
    })
  )
  const call = (name: string, args = {}) =>
    client.callTool({ name, arguments: args }).then((r) => CallToolResultSchema.parse(r))
  assert.equal(client.getServerVersion()?.name, 'take-foundry')
  const names = (await client.listTools()).tools.map((t) => t.name)
  assert.ok(names.includes('get_audio') && names.includes('update_audio') && !names.includes('approve'))
  assert.ok((await call('update_audio', { effects: { source: '/tmp/test' } })).isError)
  await call('update_audio', { effects: { muted: true } })
  const audio = (await call('get_audio')).structuredContent as any
  assert.equal(audio.mix.effects.muted, true)
  assert.ok((await call('queue_export')).isError)
  assert.ok((await call('update_shot', { shotId: 'wave', roll: 17, path: '../bad' })).isError)
  assert.ok((await call('queue_preview', { shotId: '../bad' })).isError)
  const job = (await call('queue_preview', { shotId: 'wave' })).structuredContent!
  const info = async () => (await call('get_render_status', { jobId: job.id })).structuredContent!
  while (['queued', 'running'].includes(String((await info()).status))) await wait(100)
  assert.equal((await info()).status, 'done')
  const frames = await call('get_review_frames', { shotId: 'wave', version: 1 })
  assert.equal(frames.content.filter((c) => c.type === 'image').length, 5)
  const note = await fetch(url + '/api/note', {
    method: 'POST',
    headers: { 'content-type': 'application/json', origin: url },
    body: JSON.stringify({ shotId: 'wave', version: 1, localFrame: 6, text: 'Fala zasłania okna' }),
  })
  assert.equal(note.status, 200)
  const list = (await call('list_shots')).structuredContent!
  assert.equal((list.notes as { seconds: number }[])[0].seconds, 3.25)
  assert.equal((await call('update_shot', { shotId: 'wave', roll: 22 })).structuredContent?.number, 2)
  assert.equal((await (await fetch(url + '/api/state')).json()).project.shots[1].versions.length, 2)
  assert.deepEqual((await call('list_shots', { notes: 'current' })).structuredContent?.notes, [])
  assert.deepEqual((await call('list_shots')).structuredContent?.notes, list.notes)
  assert.ok((await call('update_shot', { shotId: 'approach', camera: '../bad' })).isError)
  const tracked = await call('update_shot', { shotId: 'approach', camera: 'continuous' })
  assert.equal(tracked.structuredContent?.camera, 'continuous')
  const again = await call('update_shot', { shotId: 'approach', reason: 'New take' })
  assert.equal(again.structuredContent?.camera, 'continuous')
})

test('MCP renders a duration override with a second vessel and keeps the original duration available', async (t) => {
  const { listen } = await import('../server/http.ts')
  const dir = mkdtempSync(join(tmpdir(), 'two-ships-'))
  const { server, port } = await listen(new Studio(dir), 0)
  const client = new Client({ name: 'review', version: '1' })
  t.after(async () => {
    await client.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: ['server/mcp.ts'],
      env: { STUDIO_PORT: String(port) },
    })
  )
  const call = async (name: string, args = {}) =>
    CallToolResultSchema.parse(await client.callTool({ name, arguments: args }))
  assert.ok((await call('update_shot', { shotId: 'wave', duration: 500 })).isError)
  const changed = await call('update_shot', { shotId: 'wave', duration: 1, escort: true })
  assert.equal(changed.structuredContent?.number, 2)
  const list = (await call('list_shots')).structuredContent!
  const wave = (list.shots as ReturnType<typeof newProject>['shots'])[1]
  assert.equal(wave.duration, 1)
  assert.deepEqual(
    wave.versions.map((v) => v.duration),
    [4, 1]
  )
  const job = (await call('queue_preview', { shotId: 'wave' })).structuredContent!
  let info = job
  while (['queued', 'running'].includes(String(info.status))) {
    await wait(100)
    info = (await call('get_render_status', { jobId: job.id })).structuredContent!
  }
  assert.equal(info.status, 'done', String(info.error))
  const result = (await call('get_review_frames', { shotId: 'wave' })).structuredContent!
  assert.equal((result.frames as { index: number }[]).at(-1)?.index, 23)
  assert.ok((await call('update_shot', { shotId: 'approach', convoy: true })).isError)
  for (const shotId of ['wave', 'exit']) {
    const revision = await call('update_shot', { shotId, convoy: true })
    assert.equal(revision.structuredContent?.convoy, true)
  }
  const append = (shotId: string) => call('update_shot', { shotId, append: true })
  assert.ok((await append('unknown')).isError)
  assert.equal((await append('pier')).structuredContent?.number, 1)
  assert.ok((await append('pier')).isError)
  const updated = (await call('list_shots')).structuredContent!
  const shots = updated.shots as ReturnType<typeof newProject>['shots']
  assert.deepEqual(
    shots.map((s) => s.versions.length),
    [1, 3, 2, 1]
  )
  assert.equal(shots[3].sceneId, 'harbor')
  assert.equal(shots[3].duration, 5)
  assert.equal(shots[3].approved, undefined)
})

test('only the UI edits note text and MCP reads it with the original frame and version', async (t) => {
  const { listen } = await import('../server/http.ts')
  const dir = mkdtempSync(join(tmpdir(), 'edit-review-'))
  const studio = new Studio(dir)
  const { server, url, port } = await listen(studio, 0)
  const client = new Client({ name: 'review', version: '1' })
  t.after(async () => {
    await client.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: ['server/mcp.ts'],
      env: { STUDIO_PORT: String(port) },
    })
  )
  const original = structuredClone(studio.note('wave', 1, 4, 'Popraw'))
  const edit = (patch = {}, origin = true) =>
    fetch(url + '/api/edit_note', {
      method: 'POST',
      headers: { 'content-type': 'application/json', ...(origin ? { origin: url } : {}) },
      body: JSON.stringify({ id: original.id, original: 'Popraw', text: 'Dodaj statek', ...patch }),
    })
  assert.equal((await edit({}, false)).status, 400)
  assert.equal((await edit({ localFrame: 12 })).status, 400)
  assert.equal((await edit({ text: ' ' })).status, 400)
  assert.equal((await edit()).status, 200)
  const data = CallToolResultSchema.parse(await client.callTool({ name: 'list_shots', arguments: {} }))
    .structuredContent!
  assert.deepEqual(data.notes, [{ ...original, text: 'Dodaj statek' }])
})

test('MCP shortens and extends every continuous shot without revising its neighbors', async (t) => {
  const { listen } = await import('../server/http.ts')
  const dir = mkdtempSync(join(tmpdir(), 'retime-'))
  const studio = new Studio(dir)
  const { server, port } = await listen(studio, 0)
  const client = new Client({ name: 'retime', version: '1' })
  t.after(async () => {
    await client.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  await client.connect(
    new StdioClientTransport({
      command: process.execPath,
      args: ['server/mcp.ts'],
      env: { STUDIO_PORT: String(port) },
    })
  )
  const update = async (args: Record<string, unknown>) =>
    CallToolResultSchema.parse(await client.callTool({ name: 'update_shot', arguments: args }))
  for (const shotId of ['pier', 'farewell']) await update({ shotId, append: true })
  const lengths = [7, 2, 1, 10, 12]
  assert.equal(studio.project.shots.length, 5)
  for (const [i, shot] of studio.project.shots.entries()) {
    const before = structuredClone(studio.project.shots)
    const result = await update({ shotId: shot.id, duration: lengths[i] })
    assert.equal(result.structuredContent?.duration, lengths[i], JSON.stringify(result.content))
    assert.equal(result.structuredContent?.camera, 'continuous')
    assert.deepEqual(shot.versions[0], before[i].versions[0])
    assert.equal(shot.versions.length, 2)
    for (const [j, other] of studio.project.shots.entries()) if (i !== j) assert.deepEqual(other, before[j])
  }
  for (const duration of [0, 21, 1.5]) assert.ok((await update({ shotId: 'exit', duration })).isError)
  assert.ok((await update({ shotId: 'exit', escort: true })).isError)
  const job = CallToolResultSchema.parse(
    await client.callTool({ name: 'queue_preview', arguments: { shotId: 'exit' } })
  )
  const preview = studio.job(String(job.structuredContent?.id))
  while (['queued', 'running'].includes(preview.status)) await wait(100)
  assert.equal(preview.status, 'done', preview.error)
  assert.equal(studio.project.shots[2].versions[1].clip?.frames.at(-1)?.index, 23)
})

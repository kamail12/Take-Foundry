import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js'
import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js'
import { setTimeout as wait } from 'node:timers/promises'
import assert from 'node:assert/strict'
import type { State, Job } from '../server/studio.ts'
import type { Project } from '../server/project.ts'

const client = new Client({ name: 'workprint', version: '1' })
await client.connect(
  new StdioClientTransport({
    command: process.execPath,
    args: ['server/mcp.ts'],
    env: { STUDIO_PORT: process.env.STUDIO_PORT ?? '4317' },
  })
)
async function call<T>(name: string, args = {}) {
  const res = CallToolResultSchema.parse(await client.callTool({ name, arguments: args }))
  if (res.isError) throw Error(JSON.stringify(res.content))
  if (name === 'get_review_frames') assert.equal(res.content.filter((c) => c.type === 'image').length, 5)
  return res.structuredContent as T
}
async function render(shotId?: string) {
  const name = process.argv[2] === 'export' ? 'queue_export' : 'queue_preview'
  let job = await call<Job>(name, { shotId })
  console.log(name, job.id, job.selection)
  while (job.status === 'running' || job.status === 'queued') {
    await wait(500)
    job = await call<Job>('get_render_status', { jobId: job.id })
  }
  assert.equal(job.status, 'done', job.error)
  console.log(job.files)
  if (shotId) await call('get_review_frames', { shotId })
}
try {
  const before = await call<Project & Pick<State, 'jobs'>>('list_shots')
  if (process.argv[2] === 'export') {
    await render()
  } else if (process.argv[2] === 'revise') {
    assert.equal(before.shots[1].versions.length, 1, 'Próba już poprawiona')
    assert.ok(
      before.jobs.some((j) => j.kind === 'draft' && j.status === 'done'),
      'Najpierw obejrzyj pierwszy montaż'
    )
    await call('update_shot', {
      shotId: 'wave',
      roll: 25,
      zoom: 0.95,
      reason: 'Mocniejszy przechył i więcej miejsca nad masztem',
    })
    await render('wave')
    const after = await call<Project>('list_shots')
    for (const i of [0, 2]) assert.deepEqual(before.shots[i], after.shots[i])
    assert.equal(after.shots[1].versions.length, 2)
    assert.notEqual(after.shots[1].approved, 2)
    await render()
  } else {
    for (const id of ['wave', 'approach', 'exit']) await render(id)
    await render()
  }
} finally {
  await client.close()
}

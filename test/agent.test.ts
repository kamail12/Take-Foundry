import { test, type TestContext } from 'node:test'
import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js'
import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js'
import { listen } from '../server/http.ts'
import { Studio } from '../server/studio.ts'

const run = promisify(execFile)

async function workspace(t: TestContext) {
  const dir = mkdtempSync(join(tmpdir(), 'take foundry agent '))
  const studio = new Studio(dir)
  const { server, port } = await listen(studio, 0)
  t.after(() => {
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  const agent = async (...args: string[]) => {
    const { stdout } = await run(process.execPath, [resolve('scripts/agent.ts'), ...args], {
      cwd: dir,
      env: { ...process.env, STUDIO_PORT: String(port) },
    })
    return stdout
  }
  return { agent, dir, studio, port }
}

test('generated stdio settings reach the selected studio from another working directory', async (t) => {
  const { agent, dir, studio, port } = await workspace(t)
  const config = JSON.parse(await agent('config'))
  const entry = config.mcpServers.take_foundry
  assert.equal(entry.command, process.execPath)
  assert.deepEqual(entry.args, [resolve('server/mcp.ts')])
  assert.deepEqual(entry.env, { STUDIO_PORT: String(port) })
  const note = studio.note('wave', 1, 21, 'The hull dips')
  const client = new Client({ name: 'portable', version: '1' })
  t.after(() => client.close())
  await client.connect(new StdioClientTransport({ ...entry, cwd: dir }))
  const result = await client.callTool({ name: 'list_shots', arguments: {} })
  assert.deepEqual(CallToolResultSchema.parse(result).structuredContent?.notes, [note])
})

test('Cursor setup creates a project entry and never overwrites existing configuration', async (t) => {
  const { agent, dir } = await workspace(t)
  const file = join(dir, '.cursor', 'mcp.json')
  await agent('cursor')
  assert.deepEqual(JSON.parse(readFileSync(file, 'utf8')), JSON.parse(await agent('config')))
  await agent('cursor')
  const existing = '{"mcpServers":{"other":{"command":"local"}}}'
  writeFileSync(file, existing)
  await assert.rejects(agent('cursor'), /merge/i)
  assert.equal(readFileSync(file, 'utf8'), existing)
})

test('shell agents use real MCP calls and cannot approve or supply file paths', async (t) => {
  const { agent, studio } = await workspace(t)
  const note = studio.note('wave', 1, 4, 'Check wake')
  assert.deepEqual(JSON.parse(await agent('call', 'list_shots')).notes, [note])
  const take = JSON.parse(await agent('call', 'update_shot', '{"shotId":"wave","roll":19}'))
  assert.equal(take.number, 2)
  assert.equal(studio.project.shots[1].versions.at(-1)?.roll, 19)
  await assert.rejects(agent('call', 'approve', '{"shotId":"wave","version":1}'))
  await assert.rejects(agent('call', 'update_shot', '{"shotId":"wave","path":"bad"}'))
  await assert.rejects(agent('call', 'list_shots', '[]'), /JSON object/i)
  assert.equal(studio.project.shots[1].versions.length, 2)
})

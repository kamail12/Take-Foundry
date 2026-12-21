import { test, type TestContext } from 'node:test'
import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import {
  realpathSync,
  cpSync,
  mkdtempSync,
  rmSync,
  symlinkSync,
  writeFileSync,
  readFileSync,
  mkdirSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js'
import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js'
import { Studio } from '../server/studio.ts'
import { listen } from '../server/http.ts'

const run = promisify(execFile)

function checkout(t: TestContext) {
  const dir = mkdtempSync(join(tmpdir(), 'foundry setup '))
  for (const name of ['server', 'scripts', 'film']) cpSync(name, join(dir, name), { recursive: true })
  for (const name of ['node_modules', 'dist']) symlinkSync(resolve(name), join(dir, name), 'junction')
  cpSync('package.json', join(dir, 'package.json'))
  const invoke = async (...args: string[]) =>
    (await run(process.execPath, args, { cwd: dir, timeout: 25000 })).stdout
  const control = async (action: string, port = 0) =>
    JSON.parse(await invoke('scripts/studio.ts', action, String(port)))
  t.after(async () => {
    await control('stop').catch(() => {})
    rmSync(dir, { recursive: true, force: true })
  })
  return { dir, invoke, control }
}

test('background studio survives its launcher, ignores foreign ports and recovers on native MCP reconnect', async (t) => {
  const { dir, control, invoke } = checkout(t)
  const project = new Studio(join(dir, '.studio'))
  project.note('wave', 1, 5, 'Stay on this checkout')
  const other = await listen(new Studio(join(dir, 'other')), 0)
  t.after(() => {
    other.server.close()
  })
  const [a, b] = await Promise.all([control('up', other.port), control('up', other.port)])
  assert.equal(a.pid, b.pid)
  assert.notEqual(a.port, other.port)
  assert.equal((await control('status')).pid, a.pid)
  assert.deepEqual(
    JSON.parse(await invoke('scripts/agent.ts', 'call', 'list_shots')).notes,
    project.project.notes
  )
  const read = async () => {
    const client = new Client({ name: 'fresh-session', version: '1' })
    try {
      await client.connect(
        new StdioClientTransport({
          command: process.execPath,
          args: [join(dir, 'server/managed.ts')],
          cwd: tmpdir(),
          env: { STUDIO_PORT: String(other.port) },
        })
      )
      const result = CallToolResultSchema.parse(
        await client.callTool({ name: 'list_shots', arguments: { notes: 'all' } })
      )
      assert.deepEqual(result.structuredContent?.notes, project.project.notes)
    } finally {
      await client.close()
    }
  }
  await read()
  assert.equal((await control('status')).pid, a.pid)
  assert.ok(a.pid > 1 && a.pid !== process.pid)
  process.kill(a.pid, 'SIGKILL')
  await new Promise((resolve) => setTimeout(resolve, 300))
  await read()
  const restarted = await control('status')
  assert.notEqual(restarted.pid, a.pid)
  assert.equal(restarted.port, a.port)
  assert.equal((await control('stop')).running, false)
  assert.equal((await control('status')).running, false)
  assert.equal((await fetch(other.url + '/api/state')).status, 200)
  assert.equal((await control('up')).running, true)
})

for (const [target, cli] of [
  ['codex', 'codex'],
  ['antigravity', 'agy'],
]) {
  test(
    target + ' registers the right checkout, survives repeat setup and preserves other entries',
    async (t) => {
      try {
        await run(cli, ['--version'])
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
        t.skip(cli + ' CLI is optional')
        return
      }
      const { dir } = checkout(t)
      const home = join(dir, 'private profile')
      const env = {
        ...process.env,
        HOME: home,
        USERPROFILE: home,
        CODEX_HOME: join(home, '.codex'),
        XDG_CONFIG_HOME: join(home, '.config'),
      }
      mkdirSync(env.CODEX_HOME, { recursive: true })
      const add = (name: string) =>
        run(
          cli,
          ['mcp', 'add', name, ...(target === 'codex' ? ['--'] : []), process.execPath, 'another.ts'],
          { env, cwd: dir }
        )
      const register = (cwd: string) => run(process.execPath, ['scripts/register.ts', target], { env, cwd })
      const list = async () => (await run(cli, ['mcp', 'list'], { env, cwd: dir })).stdout
      await add('other')
      await register(dir)
      const first = await list()
      assert.match(first, /take_foundry/)
      assert.match(first, /managed\.ts/)
      assert.match(first, /other/)
      await register(dir)
      assert.equal(await list(), first)
      const second = checkout(t)
      await assert.rejects(register(second.dir), /different|conflict/i)
      assert.equal(await list(), first)
    }
  )
}

test('the setup command produces reusable settings and configures only the requested client', async (t) => {
  const { dir, invoke } = checkout(t)
  const json = JSON.parse(await invoke('scripts/register.ts', 'generic'))
  assert.equal(json.mcpServers.take_foundry.args[0], realpathSync(join(dir, 'server/managed.ts')))
  await invoke('scripts/register.ts', 'cursor')
  assert.deepEqual(JSON.parse(readFileSync(join(dir, '.cursor/mcp.json'), 'utf8')), json)
  await assert.rejects(invoke('scripts/register.ts', 'unsupported'), /Usage/)
})

test('interactive handoff queues just the native check for the original client', async (t) => {
  const { invoke, control, dir } = checkout(t)
  new Studio(join(dir, '.studio'))
  const { url } = await control('up')
  for (const [client, command] of [
    ['codex', 'codex'],
    ['antigravity', 'agy'],
  ]) {
    const handoff = JSON.parse(await invoke('scripts/verify.ts', client, '--print'))
    assert.equal(handoff.command, command)
    const prompt = handoff.args.at(-1)
    assert.ok(prompt.includes(url))
    assert.match(prompt, /native.*list_shots/)
    assert.match(prompt, /take_foundry/)
    assert.match(prompt, /MCP unverified/)
    assert.ok(!handoff.args.join(' ').includes('dangerously'))
    assert.ok(!prompt.includes('scripts/agent.ts call'))
  }
  await assert.rejects(invoke('scripts/verify.ts', 'unsupported', '--print'), /Usage/)
})

test('setup rejects unknown clients before changing the workspace', async (t) => {
  const { invoke } = checkout(t)
  await assert.rejects(invoke('scripts/setup.ts', 'not-a-client'), /Usage: npm run setup/)
})

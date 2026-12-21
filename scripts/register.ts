import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { bridgeSettings, configureCursor } from './settings.ts'

const name = 'take_foundry'
const bridge = bridgeSettings(true)
const { command, args, env } = bridge

function codexEntry() {
  const raw = execFileSync('codex', ['mcp', 'list', '--json'], { encoding: 'utf8' })
  const found = JSON.parse(raw).find((s: { name: string }) => s.name === name)
  if (found) return { ...found.transport, disabled: !found.enabled }
}

function antigravityEntry() {
  const file = join(homedir(), '.gemini', 'config', 'mcp_config.json')
  const raw = existsSync(file) ? readFileSync(file, 'utf8').trim() : ''
  const found = raw ? JSON.parse(raw).mcpServers?.[name] : undefined
  // Check the CLI too: a plugin or another supported config location may own this name.
  const list = execFileSync('agy', ['mcp', 'list'], { encoding: 'utf8' })
  if (!found && /\btake_foundry\b/.test(list))
    throw Error('Conflicting Antigravity registration. Review agy mcp list.')
  return found
}

function register(target: string) {
  const config = JSON.stringify({ mcpServers: { [name]: bridge } }, null, 2) + '\n'
  if (target === 'generic') return process.stdout.write(config)
  if (target === 'cursor') return configureCursor(config)
  if (target !== 'codex' && target !== 'antigravity')
    throw Error('Usage: node scripts/register.ts codex|antigravity|cursor|generic')
  const read = target === 'codex' ? codexEntry : antigravityEntry
  let entry = read()
  if (!entry) {
    const port = 'STUDIO_PORT=' + env.STUDIO_PORT
    const cli = target === 'codex' ? 'codex' : 'agy'
    const options =
      target === 'codex' ? [name, '--env', port, '--'] : ['--type', 'stdio', '--env', port, name]
    execFileSync(cli, ['mcp', 'add', ...options, command, ...args], { stdio: 'inherit' })
    entry = read()
  }
  if (
    !entry ||
    entry.disabled ||
    entry.command !== command ||
    entry.args?.length !== 1 ||
    entry.args[0] !== args[0] ||
    entry.env?.STUDIO_PORT !== env.STUDIO_PORT
  )
    throw Error(
      'Conflicting or disabled take_foundry entry. Check the client settings. No existing entry was replaced.'
    )
  console.log('Registered take_foundry. Native verification pending.')
}
register(process.argv[2])

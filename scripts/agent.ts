import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js'
import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js'

const bridge = {
  command: process.execPath,
  args: [join(import.meta.dirname, '..', 'server', 'mcp.ts')],
  env: { STUDIO_PORT: process.env.STUDIO_PORT ?? '4317' },
}
const config = JSON.stringify({ mcpServers: { take_foundry: bridge } }, null, 2) + '\n'

function configureCursor() {
  const file = join('.cursor', 'mcp.json')
  mkdirSync('.cursor', { recursive: true })
  try {
    writeFileSync(file, config, { flag: 'wx' })
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
    if (readFileSync(file, 'utf8') !== config)
      throw Error(
        'Existing .cursor/mcp.json preserved. Merge the take_foundry entry from node scripts/agent.ts config.'
      )
  }
  console.log('Ready: ' + file)
}

async function call(name: string, raw = '{}') {
  const args = JSON.parse(raw)
  if (!args || typeof args !== 'object' || Array.isArray(args)) throw Error('Expected a JSON object.')
  const client = new Client({ name: 'take-foundry-cli', version: '1' })
  try {
    await client.connect(new StdioClientTransport(bridge))
    const result = CallToolResultSchema.parse(await client.callTool({ name, arguments: args }))
    if (result.isError) {
      const first = result.content[0]
      throw Error(first?.type === 'text' ? first.text : 'Tool call failed.')
    }
    // Review frame metadata includes the filenames. Avoid dumping image bytes into the shell.
    console.log(JSON.stringify(result.structuredContent))
  } finally {
    await client.close()
  }
}

try {
  const [action, tool, args, ...extra] = process.argv.slice(2)
  if (action === 'config' && !tool) process.stdout.write(config)
  else if (action === 'cursor' && !tool) configureCursor()
  else if (action === 'call' && tool && !extra.length) await call(tool, args)
  else throw Error('Usage: node scripts/agent.ts config | cursor | call TOOL [JSON]')
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error))
  process.exitCode = 1
}

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

export function bridgeSettings(managed = existsSync(join('.studio', 'runtime.json'))) {
  return {
    command: process.execPath,
    args: [join(import.meta.dirname, '..', 'server', managed ? 'managed.ts' : 'mcp.ts')],
    env: { STUDIO_PORT: process.env.STUDIO_PORT ?? '4317' },
  }
}

export function configureCursor(config: string) {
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

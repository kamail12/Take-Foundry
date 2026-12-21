import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { ensureStudio, status } from '../server/runtime.ts'

const target = process.argv[2]
if (!['codex', 'antigravity', 'cursor', 'generic', 'terminal'].includes(target))
  throw Error('Usage: npm run setup -- codex|antigravity|cursor|generic|terminal')

function node(...args: string[]) {
  execFileSync(process.execPath, args, { stdio: 'inherit' })
}

const npm = process.env.npm_execpath
if (!npm || Number(process.versions.node.split('.')[0]) < 24)
  throw Error('Use npm run setup with Node.js 24 or newer.')
const encoders = execFileSync('ffmpeg', ['-hide_banner', '-encoders'], { encoding: 'utf8' })
if (!/\blibx264\b/.test(encoders) || !/\baac\b/.test(encoders)) throw Error('FFmpeg needs libx264 and AAC.')
execFileSync('ffprobe', ['-version'], { stdio: 'ignore' })

if (!(await status())) {
  if (!existsSync('node_modules/.package-lock.json'))
    node(npm, 'ci', '--no-fund', '--no-audit', '--fetch-retries=1')
  node('node_modules/playwright/cli.js', 'install', 'chromium', '--only-shell')
  node(npm, 'run', 'build')
}
const live = await ensureStudio(undefined, true)
console.log('Studio ready at ' + live.url)
if (target !== 'terminal') {
  node('scripts/register.ts', target)
  console.log('Use native take_foundry.list_shots with {"notes":"all"} to verify the connection.')
}

import { spawn } from 'node:child_process'
import {
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { join, resolve } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'

const root = resolve(import.meta.dirname, '..')
export const workspace = join(root, '.studio')
const record = join(workspace, 'runtime.json')
const lock = join(workspace, 'owner')
export const paused = join(workspace, 'paused')
type Instance = { pid: number; port: number; id: string }

function readInstance(): Instance | undefined {
  if (existsSync(record)) return JSON.parse(readFileSync(record, 'utf8'))
}

function ownerAlive() {
  let pid
  try {
    pid = Number(readFileSync(lock, 'utf8'))
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return false
    throw error
  }
  if (!Number.isSafeInteger(pid) || pid <= 0) return true
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    return (error as NodeJS.ErrnoException).code !== 'ESRCH'
  }
}

// Only the process holding this checkout's lock may open or recover the project.
export function claimWorkspace() {
  mkdirSync(workspace, { recursive: true })
  try {
    writeFileSync(lock, String(process.pid), { flag: 'wx' })
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
    if (ownerAlive()) throw Error('This checkout already has a studio. Run npm run studio:status.')
    rmSync(lock, { force: true })
    writeFileSync(lock, String(process.pid), { flag: 'wx' })
  }
  process.on('exit', () => rmSync(lock, { force: true }))
  rmSync(paused, { force: true })
}

export function publish(instance: Instance) {
  writeFileSync(record + '.tmp', JSON.stringify(instance))
  renameSync(record + '.tmp', record)
}

export async function status() {
  const instance = readInstance()
  if (!instance || !ownerAlive()) return
  const { port, id, pid } = instance
  if (!Number.isInteger(port) || port < 1 || port > 65535 || !id) return
  const url = 'http://127.0.0.1:' + port
  try {
    const response = await fetch(url + '/api/instance', {
      redirect: 'error',
      signal: AbortSignal.timeout(800),
    })
    if (response.ok && (await response.text()) === id) return { running: true, pid, port, url }
  } catch {
    /* The process may still be starting. */
  }
}

export async function ensureStudio(preferred = Number(process.env.STUDIO_PORT ?? 4317), explicit = false) {
  if (!Number.isInteger(preferred) || preferred < 0 || preferred > 65535) throw Error('Invalid studio port')
  if (explicit) rmSync(paused, { force: true })
  if (existsSync(paused)) throw Error('Studio paused. Run npm run studio:up.')
  const live = await status()
  if (live) return live
  if (!existsSync(join(root, 'dist', 'scene', 'sea.js')) || !existsSync(join(root, 'dist', 'index.html')))
    throw Error('Build Take Foundry with npm run build first.')
  mkdirSync(workspace, { recursive: true })
  if (!ownerAlive()) {
    const fd = openSync(join(workspace, 'server.log'), 'a')
    try {
      const child = spawn(process.execPath, ['server/start.ts', '--background'], {
        cwd: root,
        detached: true,
        stdio: ['ignore', fd, fd],
        env: { ...process.env, STUDIO_PORT: String(readInstance()?.port ?? preferred) },
      })
      child.unref()
    } finally {
      closeSync(fd)
    }
  }
  for (let i = 0; i < 150; i++) {
    await wait(100)
    const ready = await status()
    if (ready) return ready
  }
  throw Error('Studio startup timed out. Check .studio/server.log.')
}

export async function stopStudio() {
  const live = await status()
  if (!live) return
  const response = await fetch(live.url + '/api/state', { redirect: 'error' })
  const state = await response.json()
  if (state.jobs.some((j: { status: string }) => ['queued', 'running'].includes(j.status)))
    throw Error('Finish or cancel renders before stopping.')
  writeFileSync(paused, '')
  for (let i = 0; i < 50; i++) {
    await wait(100)
    if (!ownerAlive()) return
  }
  throw Error('Studio did not stop. Check .studio/server.log.')
}

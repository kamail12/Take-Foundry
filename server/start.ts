import { existsSync } from 'node:fs'
import { listen } from './http.ts'
import { Studio } from './studio.ts'
import { claimWorkspace, paused, publish, workspace } from './runtime.ts'

claimWorkspace()
const studio = Studio.open(workspace, process.argv.includes('--plan') ? 'plan' : 'template')
const id = crypto.randomUUID()
const { url, port, server } = await listen(studio, Number(process.env.STUDIO_PORT ?? 4317), id).catch(
  (error) => {
    if (error.code === 'EADDRINUSE' && process.argv.includes('--background')) return listen(studio, 0, id)
    throw error
  }
)
publish({ pid: process.pid, port, id })
console.log('Take Foundry · ' + url)
setInterval(() => {
  if (existsSync(paused) && !studio.jobs.some((j) => ['running', 'queued'].includes(j.status))) server.close()
}, 250).unref()

import { ensureStudio, status, stopStudio } from '../server/runtime.ts'

const [, , action, port] = process.argv
if (action === 'stop') await stopStudio()
else if (action === 'up') await ensureStudio(port === undefined ? undefined : Number(port), true)
else if (action !== 'status') throw Error('Expected up, status or stop')
console.log(JSON.stringify((await status()) ?? { running: false }))

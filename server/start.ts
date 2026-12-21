import { listen } from './http.ts'
import { Studio } from './studio.ts'
import { resolve } from 'node:path'

const studio = Studio.open(resolve('.studio'), process.argv.includes('--plan') ? 'plan' : 'template')
const { url } = await listen(studio, Number(process.env.STUDIO_PORT ?? 4317))
console.log('Take Foundry · ' + url)

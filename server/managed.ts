import { ensureStudio } from './runtime.ts'

// Keep stdout exclusively for the MCP transport.
const studio = await ensureStudio()
process.env.STUDIO_PORT = String(studio.port)
await import('./mcp.ts')

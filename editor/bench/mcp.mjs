// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Minimal MCP client that counts what an assistant would send and receive.
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'

export async function connect(bin, args = [], env = {}) {
  const child = spawn(bin, ['mcp', ...args], { env: { ...process.env, ...env }, stdio: ['pipe', 'pipe', 'inherit'] })
  const waiting = new Map()
  createInterface({ input: child.stdout }).on('line', (l) => {
    const v = JSON.parse(l)
    waiting.get(v.id)?.(v)
  })
  let id = 0
  const log = []
  const ask = (method, params) =>
    new Promise((done) => {
      const n = ++id
      waiting.set(n, (v) => done(v.result ?? { isError: true, content: [{ text: JSON.stringify(v.error) }] }))
      child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: n, method, params })}\n`)
    })
  await ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'bench', version: '1' } })
  child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`)
  return {
    log,
    async tool(name, args = {}) {
      const start = performance.now()
      const r = await ask('tools/call', { name, arguments: args })
      const text = r.content.find((c) => c.type === 'text')?.text ?? r.content[0].text
      const image = r.content.find((c) => c.type === 'image')
      log.push({ tool: name, ms: Math.round((performance.now() - start) * 10) / 10, sent: JSON.stringify(args).length, received: text.length, imageBytes: image ? Math.round((image.data.length * 3) / 4) : 0, error: !!r.isError })
      const value = JSON.parse(text)
      if (r.isError) throw Object.assign(new Error(`${name}: ${text}`), { value })
      return image ? { ...value, image } : value
    },
    close: () => new Promise((r) => (child.once('exit', r), child.stdin.end())),
  }
}

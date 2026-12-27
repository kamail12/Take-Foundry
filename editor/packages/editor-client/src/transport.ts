// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

/** What the editor needs from whatever hosts the engine: Tauri, a local server or another shell. */
export interface Transport {
  call(name: string, args?: object): Promise<any>
  blob(kind: string, query: Record<string, string | number>): Promise<ArrayBuffer>
}

/** A refusal from the engine. `code` is stable. */
export class EngineError extends Error {
  code: string
  details: any
  constructor(e: { code?: string; message?: string; details?: unknown }) {
    super(e.message ?? 'Unknown error')
    this.code = e.code ?? 'unknown'
    this.details = e.details
  }
}

export function httpTransport(base: string, token: string): Transport {
  const headers = { Authorization: `Bearer ${token}` }
  const lost = () => new EngineError({ code: 'unreachable', message: 'The engine does not answer' })
  return {
    async call(name, args = {}) {
      const r = await fetch(`${base}/api/${name}`, { method: 'POST', headers, body: JSON.stringify(args) }).catch(() => Promise.reject(lost()))
      const body = await r.json()
      if (body.error) throw new EngineError(body.error)
      return body.result
    },
    async blob(kind, query) {
      const q = new URLSearchParams(Object.entries(query).map(([k, v]) => [k, String(v)]))
      const r = await fetch(`${base}/blob/${kind}?${q}`, { headers }).catch(() => Promise.reject(lost()))
      if (!r.ok) throw new EngineError((await r.json()).error ?? {})
      return r.arrayBuffer()
    },
  }
}

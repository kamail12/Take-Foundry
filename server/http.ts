import { createServer, type IncomingMessage, type ServerResponse } from 'node:http'
import { createReadStream, statSync } from 'node:fs'
import { join, extname } from 'node:path'
import { once } from 'node:events'
import { thumbnailSheet } from './media.ts'
import { dispatch } from './tools.ts'
import type { Studio } from './studio.ts'

const types: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css',
  '.js': 'text/javascript',
  '.png': 'image/png',
  '.woff2': 'font/woff2',
  '.jpg': 'image/jpeg',
  '.mp4': 'video/mp4',
  '.wav': 'audio/wav',
}
function stream(req: IncomingMessage, res: ServerResponse, file: string) {
  const { size } = statSync(file)
  let start = 0,
    end = size - 1
  res.setHeader('content-type', types[extname(file)])
  res.setHeader('accept-ranges', 'bytes')
  if (req.headers.range) {
    const range = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range)
    if (range) {
      start = Number(range[1])
      if (range[2]) end = Math.min(end, Number(range[2]))
    }
    if (!range || start > end) {
      res.writeHead(416)
      res.end()
      return
    }
    res.statusCode = 206
    res.setHeader('content-range', 'bytes ' + start + '-' + end + '/' + size)
  }
  res.setHeader('content-length', end - start + 1)
  const data = createReadStream(file, { start, end })
  res.on('close', () => data.destroy())
  data.on('error', () => res.destroy()).pipe(res)
}

export async function listen(studio: Studio, requested = 4317, instance?: string) {
  const sheets = new Map<string, Promise<Buffer>>()
  const server = createServer(async (req, res) => {
    const path = req.url ?? ''
    res.setHeader('cache-control', 'no-store')
    res.setHeader(
      'content-security-policy',
      "default-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'"
    )
    res.setHeader('cross-origin-resource-policy', 'same-origin')
    res.setHeader('content-type', 'application/json; charset=utf-8')
    try {
      if (req.headers.host !== host || (req.headers.origin && req.headers.origin !== url)) {
        res.writeHead(403)
        res.end()
        return
      }
      if (req.method === 'GET') {
        const match = /^\/timeline\/([\w-]+)\.jpg$/.exec(path)
        if (match) {
          const name = match[1] + '.mp4'
          const clip = studio.project.shots
            .flatMap((s) => s.versions)
            .find((v) => v.clip?.video === name)?.clip
          if (!clip) {
            res.writeHead(404)
            res.end()
            return
          }
          let sheet = sheets.get(name)
          if (!sheet) {
            if (sheets.size >= 8) sheets.delete(sheets.keys().next().value!)
            sheet = thumbnailSheet(studio.dir, clip).catch((error) => {
              sheets.delete(name)
              throw error
            })
            sheets.set(name, sheet)
          }
          const data = await sheet
          res.setHeader('content-type', 'image/jpeg')
          return res.end(data)
        }
        if (instance && path === '/api/instance') return res.end(instance)
        if (path === '/api/state')
          return res.end(JSON.stringify({ project: studio.project, jobs: studio.jobs, cue: studio.cue }))
        if (path === '/' || /^\/assets\/[\w.-]+\.(js|css|png|woff2)$/.test(path))
          return stream(req, res, join('dist', path === '/' ? 'index.html' : path))
        if (
          /^\/media\/[\w-]+\.(mp4|wav|jpg)$/.test(path) &&
          studio.jobs.some((j) => j.files.includes(path.slice(7)))
        )
          return stream(req, res, join(studio.dir, path.slice(7)))
      }
      if (
        req.method === 'POST' &&
        path.startsWith('/api/') &&
        req.headers['content-type'] === 'application/json'
      ) {
        const name = path.slice(5)
        if (['approve', 'note', 'edit_note'].includes(name) && req.headers.origin !== url)
          throw Error('Wymagany interfejs studia')
        let body = ''
        req.setEncoding('utf8')
        for await (const part of req) {
          body += part
          if (body.length > 10000) throw Error('Zbyt długie żądanie')
        }
        return res.end(JSON.stringify(dispatch(studio, name, JSON.parse(body))))
      }
      res.writeHead(404)
      res.end()
    } catch (error) {
      res.statusCode = 400
      res.end(JSON.stringify({ error: error instanceof Error ? error.message : 'Błąd żądania' }))
    }
  })
  server.listen(requested, '127.0.0.1')
  await once(server, 'listening')
  const port = (server.address() as { port: number }).port
  const host = '127.0.0.1:' + port,
    url = 'http://' + host
  return { server, port, url }
}

import { chromium } from 'playwright'
import { join } from 'node:path'
import { writeFile } from 'node:fs/promises'
import type { Settings } from './project.ts'

type Request = { shotId: string; settings: Settings; fps: number; indices: number[]; dir: string }
export interface Renderer {
  render(request: Request, signal: AbortSignal, onFrame: (file: string) => void): Promise<void>
}
export const three: Renderer = {
  async render({ dir, indices, shotId, settings, fps }, signal, onFrame) {
    const browser = await chromium.launch({ args: ['--enable-unsafe-swiftshader'] })
    const close = () => void browser.close()
    signal.addEventListener('abort', close, { once: true })
    try {
      signal.throwIfAborted()
      const page = await browser.newPage()
      let failure = ''
      page.on('console', (m) => {
        if (m.type() === 'error') failure = m.text()
      })
      await page.addScriptTag({ path: 'dist/scene/sea.js' })
      for (const frame of indices) {
        signal.throwIfAborted()
        const data = await page.evaluate((opts) => window.drawFrame(opts), { shotId, frame, settings, fps })
        if (failure) throw Error(failure)
        const file = join(dir, frame + '.jpg')
        await writeFile(file, Buffer.from(data.split(',')[1], 'base64'))
        onFrame(file)
      }
    } finally {
      signal.removeEventListener('abort', close)
      await browser.close()
    }
  },
}

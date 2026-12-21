import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js'
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js'
import { tools } from './tools.ts'

const url = 'http://127.0.0.1:' + Number(process.env.STUDIO_PORT ?? 4317)
const server = new McpServer({ name: 'take-foundry', version: '0.1.0' })
for (const [name, [description, inputSchema]] of Object.entries(tools)) {
  server.registerTool(name, { description, inputSchema }, async (args: unknown) => {
    try {
      const response = await fetch(url + '/api/' + name, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(args),
        redirect: 'error',
      })
      const result = await response.json()
      if (!response.ok) throw Error(result.error)
      const images =
        name === 'get_review_frames'
          ? await Promise.all(
              result.frames.map(async ({ file }: { file: string }) => {
                const img = await fetch(url + '/media/' + encodeURIComponent(file), { redirect: 'error' })
                if (!img.ok) throw Error('Brak klatki')
                return {
                  type: 'image' as const,
                  mimeType: 'image/jpeg',
                  data: Buffer.from(await img.arrayBuffer()).toString('base64'),
                }
              })
            )
          : []
      return {
        content: [{ type: 'text' as const, text: JSON.stringify(result) }, ...images],
        structuredContent: result,
      }
    } catch (error) {
      return { content: [{ type: 'text' as const, text: String(error) }], isError: true }
    }
  })
}
await server.connect(new StdioServerTransport())

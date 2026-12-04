import { mkdtemp, readdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { request as httpRequest } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createServer, type ViteDevServer } from 'vite'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { REVIEW_API, type ReviewDraft } from './contract'
import { localReviewPlugin } from './server'

vi.mock('node:fs/promises', async (importOriginal) => {
  const original = await importOriginal<typeof import('node:fs/promises')>()
  return { ...original, rename: vi.fn(original.rename), writeFile: vi.fn(original.writeFile) }
})

const image = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aX1sAAAAASUVORK5CYII='
const draft: ReviewDraft = {
  storyId: 'ui-controls--desktop-light',
  storyTitle: 'UI',
  storyName: 'Desktop',
  comment: 'Make it clear',
  anchor: { selector: 'button', tag: 'BUTTON', text: 'Save', rect: { x: -10, y: 20, width: 80, height: 40 } },
  viewport: { width: 1280, height: 800, devicePixelRatio: 1 },
  theme: 'light',
  frame: 'desktop',
  screenshot: `data:image/png;base64,${image}`,
}

let directory: string
let server: ViteDevServer
let origin: string
async function start() {
  server = await createServer({
    configFile: false,
    root: directory,
    plugins: [localReviewPlugin(directory)],
    server: { host: '127.0.0.1', port: 0, watch: null },
  })
  await server.listen()
  const address = server.httpServer?.address()
  if (!address || typeof address === 'string') throw new Error('No test listener')
  origin = `http://127.0.0.1:${address.port}`
}
function request(path = '', method = 'GET', data?: unknown, headers: Record<string, string> = {}) {
  return fetch(`${origin}${REVIEW_API}${path}`, {
    method,
    headers: { Origin: origin, 'Content-Type': 'application/json', ...headers },
    body: data === undefined ? undefined : JSON.stringify(data),
  })
}

beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), 'arxhub-review-'))
  await start()
})
afterEach(async () => {
  await server?.close()
  await rm(directory, { recursive: true, force: true })
  vi.mocked(rename).mockClear()
  vi.mocked(writeFile).mockClear()
})

describe('local UI review middleware', () => {
  it('persists comments, PNGs and statuses across server restarts', async () => {
    expect(await (await request()).json()).toEqual([])
    const response = await request('', 'POST', draft)
    expect(response.status).toBe(201)
    const comment = await response.json()
    expect(comment).toMatchObject({ comment: draft.comment, status: 'open', screenshot: `screenshots/${comment.id}.png` })
    expect(await readFile(join(directory, comment.screenshot))).toEqual(Buffer.from(image, 'base64'))
    const screenshot = await request(`/${comment.id}/screenshot`)
    expect(screenshot.headers.get('content-type')).toBe('image/png')
    expect(Buffer.from(await screenshot.arrayBuffer())).toEqual(Buffer.from(image, 'base64'))
    for (const status of ['fixed', 'closed', 'open']) {
      expect(await (await request(`/${comment.id}`, 'PATCH', { status })).json()).toMatchObject({ status })
    }
    await server.close()
    await start()
    expect(await (await request()).json()).toEqual([expect.objectContaining({ id: comment.id, status: 'open' })])
  })

  it('serializes simultaneous creates without losing comments', async () => {
    const responses = await Promise.all(Array.from({ length: 8 }, (_, i) => request('', 'POST', { ...draft, comment: `Comment ${i}` })))
    expect(responses.map((response) => response.status)).toEqual(Array(8).fill(201))
    const comments = await (await request()).json()
    expect(comments).toHaveLength(8)
    expect(new Set(comments.map((entry: { id: string }) => entry.id)).size).toBe(8)
  })

  it('rejects foreign origins, hosts, missing mutation origins and non-JSON requests', async () => {
    expect((await request('', 'POST', draft, { Origin: 'https://foreign.test' })).status).toBe(403)
    const foreignHostStatus = await new Promise<number | undefined>((resolve, reject) => {
      const incoming = httpRequest(`${origin}${REVIEW_API}`, { headers: { Host: 'foreign.test' } }, (response) => {
        response.resume()
        resolve(response.statusCode)
      })
      incoming.on('error', reject)
      incoming.end()
    })
    expect(foreignHostStatus).toBe(403)
    expect((await request('', 'POST', draft, { Origin: '' })).status).toBe(403)
    expect((await request('', 'POST', draft, { 'Content-Type': 'text/plain' })).status).toBe(415)
  })

  it('rejects invalid shape, PNG, status, IDs, JSON and oversized payloads', async () => {
    for (const invalid of [
      { ...draft, extra: true },
      { ...draft, comment: '' },
      { ...draft, screenshot: 'data:image/png;base64,YQ==' },
      { ...draft, viewport: { ...draft.viewport, width: -1 } },
    ]) {
      expect((await request('', 'POST', invalid)).status).toBe(400)
    }
    expect((await request('/../../outside/screenshot')).status).toBe(404)
    expect((await request('/00000000-0000-4000-8000-000000000000', 'PATCH', { status: 'invalid' })).status).toBe(400)
    expect((await request('/00000000-0000-4000-8000-000000000000', 'PATCH', { status: 'fixed' })).status).toBe(404)
    const invalidJson = await fetch(`${origin}${REVIEW_API}`, {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'application/json' },
      body: '{',
    })
    expect(invalidJson.status).toBe(400)
    expect((await request('', 'POST', { ...draft, comment: 'x'.repeat(16 * 1024 * 1024) })).status).toBe(413)
    expect(await (await request()).json()).toEqual([])
  })

  it('refuses malformed existing stores without overwriting them', async () => {
    for (const existing of ['{broken', '[{"id":"not-a-comment"}]']) {
      await writeFile(join(directory, 'comments.json'), existing)
      expect((await request()).status).toBe(500)
      expect((await request('', 'POST', draft)).status).toBe(500)
      expect(await readFile(join(directory, 'comments.json'), 'utf8')).toBe(existing)
    }
  })

  it('removes a screenshot left partially written by a filesystem failure', async () => {
    const original = await vi.importActual<typeof import('node:fs/promises')>('node:fs/promises')
    vi.mocked(writeFile).mockImplementationOnce(async (file) => {
      await original.writeFile(file, 'partial PNG')
      throw new Error('disk full')
    })
    expect((await request('', 'POST', draft)).status).toBe(500)
    expect(await readdir(join(directory, 'screenshots'))).toEqual([])
    expect(await (await request()).json()).toEqual([])
  })

  it('rolls back a new screenshot when atomic persistence fails and recovers its queue', async () => {
    vi.mocked(rename).mockRejectedValueOnce(new Error('disk failure'))
    expect((await request('', 'POST', draft)).status).toBe(500)
    expect(await readdir(join(directory, 'screenshots'))).toEqual([])
    expect((await readdir(directory)).filter((name) => name !== '.vite')).toEqual(['screenshots'])
    expect((await request('', 'POST', draft)).status).toBe(201)
    const before = await readFile(join(directory, 'comments.json'), 'utf8')
    const [comment] = JSON.parse(before)
    vi.mocked(rename).mockRejectedValueOnce(new Error('disk failure'))
    expect((await request(`/${comment.id}`, 'PATCH', { status: 'fixed' })).status).toBe(500)
    expect(await readFile(join(directory, 'comments.json'), 'utf8')).toBe(before)
  })
})

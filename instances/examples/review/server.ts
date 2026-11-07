import { randomUUID } from 'node:crypto'
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import type { IncomingMessage, ServerResponse } from 'node:http'
import { resolve } from 'node:path'
import type { Plugin } from 'vite'
import { REVIEW_API, type ReviewComment, type ReviewDraft, type ReviewStatus } from './contract.ts'

const MAX_BODY = 16 * 1024 * 1024
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/
const STATUSES: ReviewStatus[] = ['open', 'fixed', 'closed']
const LOOPBACK = new Set(['127.0.0.1', '::1', '::ffff:127.0.0.1'])

class RequestError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message)
  }
}

function check(condition: unknown): asserts condition {
  if (!condition) throw new RequestError(400, 'Invalid review data')
}

function object(value: unknown, keys: string[]): asserts value is Record<string, unknown> {
  check(value !== null && typeof value === 'object' && !Array.isArray(value))
  check(Object.keys(value).length === keys.length && keys.every((key) => Object.hasOwn(value, key)))
}

function text(value: unknown, max: number, required = true): asserts value is string {
  check(typeof value === 'string' && value.length <= max && (!required || value.trim().length > 0))
}

function number(value: unknown, max: number, min = 0): asserts value is number {
  check(typeof value === 'number' && Number.isFinite(value) && value >= min && value <= max)
}

function metadata(data: Record<string, unknown>): void {
  text(data.storyId, 256)
  check(/^[a-zA-Z0-9_-]+$/.test(data.storyId))
  text(data.storyTitle, 1000)
  text(data.storyName, 1000)
  text(data.comment, 10000)
  text(data.theme, 100)
  text(data.frame, 100)
  object(data.anchor, ['selector', 'tag', 'text', 'rect'])
  text(data.anchor.selector, 4000)
  text(data.anchor.tag, 100)
  text(data.anchor.text, 2000, false)
  object(data.anchor.rect, ['x', 'y', 'width', 'height'])
  for (const axis of ['x', 'y']) number(data.anchor.rect[axis], 1_000_000, -1_000_000)
  for (const axis of ['width', 'height']) number(data.anchor.rect[axis], 1_000_000)
  object(data.viewport, ['width', 'height', 'devicePixelRatio'])
  number(data.viewport.width, 32768, 1)
  number(data.viewport.height, 32768, 1)
  number(data.viewport.devicePixelRatio, 16, 0.1)
}

const DRAFT_KEYS = ['storyId', 'storyTitle', 'storyName', 'comment', 'anchor', 'viewport', 'theme', 'frame', 'screenshot']

function png(value: unknown): Buffer {
  text(value, MAX_BODY)
  check(/^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(value))
  const encoded = value.slice('data:image/png;base64,'.length)
  const bytes = Buffer.from(encoded, 'base64')
  check(bytes.toString('base64') === encoded && bytes.length <= 10 * 1024 * 1024 && bytes.length >= 45)
  check(bytes.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])))
  check(bytes.readUInt32BE(8) === 13 && bytes.toString('ascii', 12, 16) === 'IHDR')
  check(bytes.readUInt32BE(16) > 0 && bytes.readUInt32BE(16) <= 32768)
  check(bytes.readUInt32BE(20) > 0 && bytes.readUInt32BE(20) <= 32768)
  check(bytes.subarray(-12).equals(Buffer.from([0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130])))
  return bytes
}

function trusted(request: IncomingMessage): void {
  let host: URL
  try {
    host = new URL(`http://${request.headers.host}`)
  } catch {
    throw new RequestError(403, 'Local review access only')
  }
  if (
    !['localhost', '127.0.0.1', '[::1]'].includes(host.hostname) ||
    host.host !== request.headers.host ||
    !LOOPBACK.has(request.socket.remoteAddress ?? '') ||
    request.headers['sec-fetch-site'] === 'cross-site'
  )
    throw new RequestError(403, 'Local review access only')
  const origin = request.headers.origin
  if ((request.method !== 'GET' && !origin) || (origin && origin !== host.origin)) {
    throw new RequestError(403, 'Same-origin request required')
  }
}

async function body(request: IncomingMessage): Promise<unknown> {
  if (request.headers['content-type']?.split(';')[0].trim() !== 'application/json') {
    throw new RequestError(415, 'JSON request required')
  }
  const chunks: Buffer[] = []
  let length = 0
  for await (const chunk of request.iterator({ destroyOnReturn: false })) {
    length += chunk.length
    if (length > MAX_BODY) throw new RequestError(413, 'Review is too large')
    chunks.push(chunk)
  }
  try {
    return JSON.parse(Buffer.concat(chunks).toString('utf8'))
  } catch {
    throw new RequestError(400, 'Invalid JSON')
  }
}

export function localReviewPlugin(storeDirectory = resolve(import.meta.dirname, '../../../.local/ui-review')): Plugin {
  const storeFile = resolve(storeDirectory, 'comments.json')
  const screenshots = resolve(storeDirectory, 'screenshots')
  let queue = Promise.resolve()

  async function load(): Promise<ReviewComment[]> {
    let value: unknown
    try {
      value = JSON.parse(await readFile(storeFile, 'utf8'))
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return []
      throw error
    }
    try {
      check(Array.isArray(value))
      const ids = new Set<string>()
      for (const entry of value) {
        object(entry, [...DRAFT_KEYS, 'id', 'createdAt', 'updatedAt', 'status'])
        metadata(entry)
        text(entry.id, 36)
        check(UUID.test(entry.id) && !ids.has(entry.id))
        ids.add(entry.id)
        check(STATUSES.includes(entry.status as ReviewStatus))
        for (const key of ['createdAt', 'updatedAt']) {
          const date = entry[key]
          text(date, 24)
          check(new Date(date).toISOString() === date)
        }
        check(entry.screenshot === `screenshots/${entry.id}.png`)
      }
    } catch {
      throw new Error('Review store is malformed; refusing to overwrite it')
    }
    return value as ReviewComment[]
  }

  async function save(comments: ReviewComment[]): Promise<void> {
    const temporary = `${storeFile}.${randomUUID()}.tmp`
    try {
      await writeFile(temporary, `${JSON.stringify(comments, null, 2)}\n`, { flag: 'wx' })
      await rename(temporary, storeFile)
    } finally {
      await rm(temporary, { force: true })
    }
  }

  function serial<T>(work: () => Promise<T>): Promise<T> {
    const result = queue.then(work)
    queue = result.then(
      () => {},
      () => {},
    )
    return result
  }

  async function handle(request: IncomingMessage, response: ServerResponse, path: string): Promise<void> {
    trusted(request)
    response.setHeader('Cache-Control', 'no-store')
    response.setHeader('X-Content-Type-Options', 'nosniff')
    let result: unknown
    if (path === REVIEW_API && request.method === 'GET') result = await load()
    else if (path === REVIEW_API && request.method === 'POST') {
      const data = await body(request)
      object(data, DRAFT_KEYS)
      metadata(data)
      const bytes = png(data.screenshot)
      const draft = data as unknown as ReviewDraft
      result = await serial(async () => {
        const comments = await load()
        const id = randomUUID()
        const now = new Date().toISOString()
        const comment: ReviewComment = { ...draft, id, createdAt: now, updatedAt: now, status: 'open', screenshot: `screenshots/${id}.png` }
        await mkdir(screenshots, { recursive: true })
        const file = resolve(screenshots, `${id}.png`)
        try {
          await writeFile(file, bytes, { flag: 'wx' })
          await save([...comments, comment])
        } catch (error) {
          if ((error as NodeJS.ErrnoException).code !== 'EEXIST') await rm(file, { force: true })
          throw error
        }
        return comment
      })
      response.statusCode = 201
    } else {
      const match = path.slice(REVIEW_API.length).match(/^\/([^/]+)(\/screenshot)?$/)
      if (!match || !UUID.test(match[1])) throw new RequestError(404, 'Review not found')
      const [, id, screenshot] = match
      if (screenshot && request.method === 'GET') {
        if (!(await load()).some((comment) => comment.id === id)) throw new RequestError(404, 'Review not found')
        response.setHeader('Content-Type', 'image/png')
        response.end(await readFile(resolve(screenshots, `${id}.png`)))
        return
      }
      if (screenshot || request.method !== 'PATCH') throw new RequestError(405, 'Method not allowed')
      const data = await body(request)
      object(data, ['status'])
      check(STATUSES.includes(data.status as ReviewStatus))
      result = await serial(async () => {
        const comments = await load()
        const comment = comments.find((entry) => entry.id === id)
        if (!comment) throw new RequestError(404, 'Review not found')
        comment.status = data.status as ReviewStatus
        comment.updatedAt = new Date().toISOString()
        await save(comments)
        return comment
      })
    }
    response.setHeader('Content-Type', 'application/json; charset=utf-8')
    response.end(JSON.stringify(result))
  }

  return {
    name: 'arxhub-local-review',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const path = request.url?.split('?')[0] ?? ''
        if (path !== REVIEW_API && !path.startsWith(`${REVIEW_API}/`)) return next()
        void handle(request, response, path).catch((error: unknown) => {
          request.resume()
          response.statusCode = error instanceof RequestError ? error.status : 500
          response.setHeader('Content-Type', 'application/json; charset=utf-8')
          response.end(JSON.stringify({ error: error instanceof RequestError ? error.message : 'Cannot access local review store' }))
        })
      })
    },
  }
}

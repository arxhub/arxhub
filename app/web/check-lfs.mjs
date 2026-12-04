import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { connect, documents, openSettings, ready, saveAttachmentLimit, selectSettings } from './check-controls.mjs'

const [profileFile, name, sizeText, sourceFile, url = 'http://127.0.0.1:4176/'] = process.argv.slice(2)
const size = Number(sizeText)
const profile = await readFile(profileFile, 'utf8')
const relay = JSON.parse(profile).relay
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const viewport = { width: 1060, height: 740 }
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')

function command(request) {
  if (request.url() !== relay || request.method() !== 'POST') return null
  return request.postDataJSON()?.claim?.command ?? null
}

const chunkRequest = (lfs) => lfs?.GetPageBlob ?? lfs?.Get

async function connectSpace(page) {
  const pulled = page.waitForResponse((response) => command(response.request()) === 'Pull' && response.ok())
  await connect(page, profile)
  await pulled
}

async function setLimit(page, limit) {
  await openSettings(page)
  await selectSettings(page, 'attachments')
  await saveAttachmentLimit(page, limit)
  await documents(page)
}

const cacheCount = (page, prefix) => page.evaluate(async (prefix) => {
  const cache = await caches.open('arxhub-attachments-v1')
  return (await cache.keys()).filter((request) => new URL(request.url).pathname.startsWith(prefix)).length
}, prefix)

try {
  const page = await browser.newPage({ viewport, acceptDownloads: true })
  const requests = []
  page.on('request', (request) => {
    const body = command(request)
    if (body && Object.hasOwn(body, 'Lfs')) requests.push(body.Lfs)
  })
  await page.goto(url)
  await ready(page)
  await setLimit(page, 4 * 1024 ** 3)
  await setLimit(page, size - 1)
  await connectSpace(page)
  for (let i = 0; i < 2; i++) {
    await page.waitForResponse((response) => command(response.request()) === 'Pull' && response.ok())
  }
  assert.equal(requests.length, 0)
  assert.equal(await cacheCount(page, '/.arxhub-attachment/'), 0)
  await page.mouse.click(915, 712) // Attachments
  await ready(page)
  assert.equal(requests.length, 0)

  // With a multi-chunk fixture, fail the second chunk and verify only missing data is requested again.
  if (sourceFile) {
    let remaining = 1
    const failSecond = (route) => {
      if (chunkRequest(command(route.request())?.Lfs) && remaining-- === 0) return route.abort('internetdisconnected')
      return route.continue()
    }
    await page.route(relay, failSecond)
    await page.mouse.click(846, 88)
    await expect.poll(() => requests.filter(chunkRequest).length).toBe(2)
    await expect.poll(() => cacheCount(page, '/.arxhub-chunk/')).toBe(1)
    await page.unroute(relay, failSecond)
    // The failed transport is reported by the next UI poll, which re-enables the button.
    await page.waitForResponse((response) => command(response.request()) === 'Pull' && response.ok())
  }

  const saved = page.waitForEvent('download', { timeout: 20_000 })
  await page.mouse.click(846, 88)
  const download = await saved
  assert.equal(download.suggestedFilename(), name)
  const bytes = await readFile(await download.path())
  assert.equal(bytes.length, size)
  if (sourceFile) {
    assert.equal(hash(bytes), hash(await readFile(sourceFile)))
    const chunks = requests.map(chunkRequest).filter(Boolean)
    assert.equal(chunks.filter((chunk) => chunk.id === chunks[0].id).length, 1)
  }
  assert.equal(await cacheCount(page, '/.arxhub-attachment/'), 1)
  await page.close()

  const auto = await browser.newPage({ viewport })
  await auto.goto(url)
  await ready(auto)
  await setLimit(auto, size)
  await auto.reload()
  await ready(auto)
  const cutNetwork = (route) => command(route.request())?.Lfs
    ? route.abort('internetdisconnected')
    : route.continue()
  await auto.route(relay, cutNetwork)
  const failed = auto.waitForEvent('requestfailed', {
    predicate: (request) => Boolean(command(request)?.Lfs),
    timeout: 20_000,
  })
  await connectSpace(auto)
  await failed
  await auto.unroute(relay, cutNetwork)
  await expect.poll(() => cacheCount(auto, '/.arxhub-attachment/'), { timeout: 20_000 }).toBe(1)
  await auto.close()
  console.log(`Slint LFS: above-limit listing fetched no content, manual copy passed (${bytes.length} bytes), inclusive auto limit recovered after reconnect`)
  if (sourceFile) console.log('SHA-256 matches; resumed download reused the verified encrypted prefix')
} finally {
  await browser.close()
}

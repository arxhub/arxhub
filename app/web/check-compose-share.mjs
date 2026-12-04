import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { connect, copyAt, pixelAt, ready } from './check-controls.mjs'

const [url, ownerPath, peerPath] = process.argv.slice(2)
const output = await mkdtemp(join(tmpdir(), 'arx-shared-image-'))
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const errors = []
const pageFor = async (profilePath, role) => {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, acceptDownloads: true })
  page.on('pageerror', (e) => errors.push(e.message))
  const profile = await readFile(profilePath, 'utf8')
  const relay = JSON.parse(profile).relay
  const tap = async (x, y) => {
    await page.mouse.move(x, y)
    await ready(page)
    await page.mouse.click(x, y, { delay: 40 })
    await ready(page)
  }
  const snap = (label) => page.screenshot({ path: join(output, role + '-' + label + '.png') })
  await page.goto(url)
  await ready(page)
  const pull = page.waitForResponse(
    (r) => r.url() === relay && r.request().method() === 'POST' && r.request().postDataJSON()?.claim?.command === 'Pull' && r.ok(),
    { timeout: 15000 },
  )
  await connect(page, profile)
  await pull
  await ready(page)
  await tap(79, 20)
  await snap('tree')
  await expect
    .poll(
      async () => {
        await tap(152, role === 'owner' ? 206 : 235)
        await snap('note')
        return copyAt(page, 420, 176)
      },
      { timeout: 15000 },
    )
    .toBe('Карта для группы')
  return { page, tap, snap }
}
try {
  const owner = await pageFor(ownerPath, 'owner')
  const data = await readFile(new URL('../../siyuan/fixtures/reference/data/assets/route-20261202090100-map0001.png', import.meta.url))
  const chooser = owner.page.waitForEvent('filechooser', { timeout: 5000 })
  await owner.tap(502, 217)
  await (await chooser).setFiles({ name: 'Схема.png', mimeType: 'image/png', buffer: data })
  const cached = (page) =>
    page.evaluate(async () =>
      (await (await caches.open('arxhub-attachments-v1')).keys()).some((r) => new URL(r.url).pathname.startsWith('/.arxhub-attachment/')),
    )
  await expect.poll(() => cached(owner.page), { timeout: 20000 }).toBe(true)
  await expect.poll(() => pixelAt(owner.page, 360, 245)).toEqual([243, 241, 232])
  await owner.snap('uploaded')
  const peer = await pageFor(peerPath, 'peer')
  assert.equal(await cached(peer.page), false, 'The receiving profile has disabled automatic downloads.')
  const downloaded = peer.page.waitForEvent('download', { timeout: 10000 })
  await peer.tap(510, 236)
  const original = await downloaded
  assert.equal(original.suggestedFilename(), 'Схема.png')
  assert.deepEqual(await readFile(await original.path()), data)
  await expect.poll(() => cached(peer.page), { timeout: 10000 }).toBe(true)
  await expect.poll(() => pixelAt(peer.page, 360, 245), { timeout: 10000 }).toEqual([243, 241, 232])
  await peer.snap('received')
  assert.deepEqual(errors, [])
  console.log('Shared image: uploaded from Compose, cached in a second profile and downloaded byte-for-byte.')
} catch (error) {
  console.error(output, errors)
  throw error
} finally {
  await browser.close()
}

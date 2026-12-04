import assert from 'node:assert/strict'
import { mkdtemp, rm } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const require = createRequire(new URL('../app/web/package.json', import.meta.url))
const { chromium, expect } = require('@playwright/test')
const pageUrl = new URL(process.argv[2] ?? 'http://127.0.0.1:4176/pglite.html')
const profile = await mkdtemp(join(tmpdir(), 'arx-pglite-browser-'))
const externalRequests = []

try {
  for (const [action, expected] of [
    ['Write test data', /Wrote both titles to IndexedDB/],
    ['Check saved data', /Found “Hôtel” after reopening IndexedDB with pg_trgm and unaccent/],
  ]) {
    const context = await chromium.launchPersistentContext(profile, { headless: true })
    try {
      await context.route('**/*', (route) => {
        const url = new URL(route.request().url())
        if (url.origin === pageUrl.origin) return route.continue()
        externalRequests.push(url.href)
        return route.abort()
      })
      const page = await context.newPage()
      await page.goto(pageUrl.href)
      await page.getByRole('button', { name: action }).click()
      await expect(page.getByRole('status')).toHaveText(expected, { timeout: 20_000 })
      console.log(await page.getByRole('status').textContent())
    } finally {
      await context.close()
    }
  }
  assert.deepEqual(externalRequests, [])
  console.log('IndexedDB data survived a Chromium restart. All requests stayed on the static site.')
} finally {
  await rm(profile, { recursive: true, force: true })
}

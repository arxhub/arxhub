import { chromium, expect } from '@playwright/test'
import { readFile } from 'node:fs/promises'
import { connect, copyAt, focused, ready } from './check-controls.mjs'

const [ownerFile, peerFile, url = 'http://127.0.0.1:4176/'] = process.argv.slice(2)
const [owner, peer] = await Promise.all([readFile(ownerFile, 'utf8'), readFile(peerFile, 'utf8')])
const relay = JSON.parse(owner).relay
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const viewport = { width: 1060, height: 740 }
const paragraph = [334, 153]
const cellB2 = [604, 385]
const abort = (route) => route.abort('internetdisconnected')
const serial = (page) =>
  page.evaluate(() => {
    const key = Object.keys(localStorage).find((key) => key.startsWith('arxhub.shared-v1-'))
    return key ? localStorage.getItem(key) : null
  })
const guard = (page) => page.evaluate(() => typeof window.onbeforeunload === 'function')

async function edit(page, x, y, value) {
  await page.mouse.click(x, y)
  await focused(page)
  await page.keyboard.press('End')
  await page.keyboard.insertText(value)
}

try {
  const ownerContext = await browser.newContext({ viewport })
  const anna = await ownerContext.newPage()
  const boris = await browser.newPage({ viewport })
  await Promise.all([anna.goto(url), boris.goto(url)])
  await Promise.all([ready(anna), ready(boris)])
  await connect(anna, owner, true)
  await connect(boris, peer, false)
  await expect.poll(() => serial(anna), { timeout: 20_000 }).not.toBeNull()
  await expect.poll(() => serial(boris)).toBeNull()
  const baseline = await serial(anna)

  await anna.mouse.click(902, 20) // Sheets off
  await anna.mouse.click(...cellB2) // Former B2 hit target
  await expect(anna.locator('input:focus')).toHaveCount(0)
  await anna.mouse.click(902, 20) // Sheets on
  await anna.route(relay, abort)
  await edit(anna, ...paragraph, ' QA-shared')
  await edit(anna, ...cellB2, '7')
  await expect.poll(() => serial(anna)).not.toBe(baseline)
  await expect.poll(() => guard(anna)).toBe(false)
  const pending = await serial(anna)

  const secondTab = await ownerContext.newPage()
  await secondTab.addInitScript(() => {
    const request = navigator.locks.request.bind(navigator.locks)
    navigator.locks.request = (name, options, callback) =>
      request(name, options, (lock) => {
        if (name.startsWith('arxhub.shared-v1-')) window.sharedCacheLockGranted = Boolean(lock)
        return callback(lock)
      })
  })
  let secondTabRelayRequests = 0
  await secondTab.route(relay, (route) => {
    secondTabRelayRequests += 1
    return abort(route)
  })
  await secondTab.goto(url)
  await ready(secondTab)
  await expect.poll(() => serial(secondTab)).toBe(pending)
  await connect(secondTab, owner, true)
  await expect.poll(() => secondTab.evaluate(() => window.sharedCacheLockGranted)).toBe(false)
  await ready(secondTab)
  await expect.poll(() => serial(secondTab)).toBe(pending)
  expect(secondTabRelayRequests).toBe(0)

  await anna.reload()
  await ready(anna)
  await connect(anna, owner, true)
  await expect.poll(() => serial(anna)).toBe(pending)
  await expect.poll(() => copyAt(anna, ...cellB2)).toBe('37')
  await anna.unroute(relay, abort)
  await expect.poll(() => serial(anna), { timeout: 20_000 }).not.toBe(pending)

  await expect.poll(() => copyAt(boris, ...cellB2), { timeout: 20_000 }).toBe('37')
  await boris.route(relay, abort)
  await edit(boris, ...cellB2, '8')
  await expect.poll(() => guard(boris)).toBe(true)
  await edit(anna, ...paragraph, '!')
  await boris.unroute(relay, abort)
  await expect.poll(() => guard(boris), { timeout: 20_000 }).toBe(false)
  await boris.route(relay, abort)
  await boris.mouse.click(1008, 712) // Undo only the peer's own cell edit.
  await expect.poll(() => guard(boris)).toBe(true)
  await boris.unroute(relay, abort)
  await expect.poll(() => guard(boris), { timeout: 20_000 }).toBe(false)
  await expect.poll(() => copyAt(boris, ...cellB2)).toBe('37')
  await expect.poll(() => copyAt(boris, ...paragraph), { timeout: 20_000 }).toMatch(/ QA-shared!$/)
  await boris.mouse.click(1004, 20) // Changes
  await expect.poll(() => copyAt(anna, ...cellB2), { timeout: 20_000 }).toBe('37')
  await anna.close()
  await expect
    .poll(() => secondTab.evaluate(async () => (await navigator.locks.query()).held.some(({ name }) => name.startsWith('arxhub.shared-v1-'))))
    .toBe(false)
  await secondTab.reload()
  await ready(secondTab)
  await connect(secondTab, owner, true)
  await expect.poll(() => secondTab.evaluate(() => window.sharedCacheLockGranted)).toBe(true)
  await expect.poll(() => copyAt(secondTab, ...cellB2)).toBe('37')

  const unsupported = await browser.newPage({ viewport })
  await unsupported.goto(url)
  await ready(unsupported)
  await unsupported.evaluate(() => {
    Object.defineProperty(navigator, 'locks', {
      get() {
        window.missingSharedCacheLockRead = true
        return undefined
      },
    })
  })
  let unsupportedRelayRequests = 0
  await unsupported.route(relay, (route) => {
    unsupportedRelayRequests += 1
    return abort(route)
  })
  await connect(unsupported, owner, true)
  await expect.poll(() => unsupported.evaluate(() => window.missingSharedCacheLockRead)).toBe(true)
  await ready(unsupported)
  expect(unsupportedRelayRequests).toBe(0)
  expect(await serial(unsupported)).toBeNull()
  await unsupported.close()

  await Promise.all([ownerContext.close(), boris.close()])
  console.log(
    'Shared Slint: offline reopen, reconnect, two-tab cache exclusion and handover, unavailable lock refusal, undelivered guard and selective Undo passed',
  )
} finally {
  await browser.close()
}

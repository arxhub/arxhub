import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { documents, openSettings, sheetsPreference, toggleSheetsSetting } from './check-controls.mjs'

const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })

try {
  for (const deviceScaleFactor of [1, 2.75, 3]) {
    const page = await browser.newPage({ ...devices['Pixel 7'], viewport: { width: 390, height: 844 }, deviceScaleFactor })
    const pageErrors = []
    page.on('pageerror', (error) => pageErrors.push(error.message))
    const snapshot = () => page.evaluate(() => JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? 'null'))
    const expectPageFits = () => expect.poll(() => page.evaluate(() => {
      const { scrollWidth, clientWidth, scrollHeight, clientHeight } = document.documentElement
      return [scrollWidth - clientWidth, scrollHeight - clientHeight, window.scrollX, window.scrollY]
    })).toEqual([0, 0, 0, 0])
    const ready = async () => {
      await expect(page.locator('#message')).toHaveCount(0)
      await expect.poll(() => page.locator('canvas').evaluate((canvas) =>
        Math.abs(canvas.width - canvas.clientWidth * devicePixelRatio) <= 1 &&
        Math.abs(canvas.height - canvas.clientHeight * devicePixelRatio) <= 1,
      )).toBe(true)
    }

    await page.goto(url)
    await ready()
    // Visible centers in the Slint canvas at this viewport.
    const openNote = () => page.touchscreen.tap(130, 136)
    const save = () => page.touchscreen.tap(275, 747)
    await openNote()
    await toggleSheetsSetting(page, true)
    await expect.poll(() => sheetsPreference(page)).toBe('false')
    assert.equal(await snapshot(), null)
    await page.reload()
    await ready()
    await openNote()
    assert.equal(await sheetsPreference(page), 'false')
    await toggleSheetsSetting(page, true)
    await expect.poll(() => sheetsPreference(page)).toBe('true')
    await page.touchscreen.tap(75, 105) // First paragraph
    await expect(page.locator('input:focus')).toHaveCount(1)
    await expectPageFits()
    await page.touchscreen.tap(340, 244) // B2
    await expect(page.locator('input:focus')).toHaveCount(1)
    await expectPageFits()
    await page.setViewportSize({ width: 390, height: 500 })
    await ready()
    await expectPageFits()
    await page.setViewportSize({ width: 390, height: 844 })
    await ready()
    await expectPageFits()
    await page.keyboard.press('End')
    await page.keyboard.type('7')
    await openSettings(page, true)
    await documents(page, true) // Return through Documents with the draft
    assert.equal(await snapshot(), null)
    await save()
    await expect.poll(async () => {
      const saved = await snapshot()
      return saved && [saved.sheets_enabled, JSON.parse(saved.workbook).sheets[0].sheet.cells.B2]
    }).toEqual([true, '37'])
    assert.deepEqual(pageErrors, [])
    await page.close()
    console.log(`Touch at DPR ${deviceScaleFactor}: device preference reload, no implicit save, resize, retain and save B2 draft passed`)
  }
} finally {
  await browser.close()
}

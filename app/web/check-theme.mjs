import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import {
  attachmentLimit, copyAt, documents, editAttachmentLimit, finishSettings, focused, openSettings, openUIKit, pixelAt, ready,
  selectSettings, settingsBack, sheetsPreference, toggleSheets,
} from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const light = [255, 255, 255]
const dark = [28, 28, 28]
const slate = [249, 249, 251]
const selected = [222, 247, 249]
const limit = 4 * 1024 ** 3

const capture = async (page, name) => {
  if (screenshots) await page.screenshot({ path: join(screenshots, name + '.png') })
}

const choice = (page) => page.evaluate(() => localStorage.getItem('arxhub.slint-demo.theme'))
const savedParagraph = (page) => page.evaluate(() => {
  const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? 'null')
  return saved && JSON.parse(saved.note).doc.content[0].content[0].text
})

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, colorScheme: 'light' })
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  const expectTheme = (rgb) => expect.poll(() => pixelAt(page, 1000, 650)).toEqual(rgb)
  const expectLayers = async (chrome, document, border, tabSelection) => {
    for (const [x, y, color] of [
      [500, 39, chrome], [500, 40, border], [500, 731, border], [500, 732, chrome],
      [1019, 500, border], [1020, 500, chrome], [39, 16, chrome], [38, 500, chrome], [39, 500, border], [40, 500, chrome],
      [10, 500, chrome], [1048, 500, chrome], [350, 12, chrome], [650, 735, chrome],
      [160, 500, chrome], [600, 52, document], [600, 79, document], [1005, 500, document], [650, 732, chrome], [320, 68, tabSelection], [320, 79, tabSelection], [1000, 650, document],
    ]) await expect.poll(() => pixelAt(page, x, y)).toEqual(color)
  }
  await page.goto(url)
  await ready(page)
  await page.mouse.move(1000, 650) // Sample the resting rail independently of the initial pointer location.
  await expectLayers([246, 246, 246], light, [231, 230, 226], selected)
  await expect.poll(() => pixelAt(page, 5, 52)).toEqual(selected)
  await page.mouse.click(420, 192)
  await page.keyboard.press('Control+a')
  await page.emulateMedia({ colorScheme: 'dark' })
  await expectLayers([40, 40, 40], dark, [55, 55, 55], [8, 44, 54])
  await focused(page)

  await openSettings(page)
  await selectSettings(page, 'appearance')
  // Every preview keeps its own canvas color even when the app follows a dark OS.
  const previewColors = () => Promise.all([374, 434, 594, 754, 914].map(x => pixelAt(page, x, 106)))
  // The colored selection and sidebar are drawn from each preview's own palette.
  const lightRail = () => pixelAt(page, 482, 106)
  await expect.poll(lightRail).toEqual([246, 246, 246])
  await expect.poll(previewColors).toEqual([light, dark, light, dark, slate])
  const swatchColors = (firstX) => Promise.all(
    Array.from({ length: 5 }, (_, i) => pixelAt(page, firstX + 20 * i, 176)),
  )
  const lightSwatches = [light, [246, 246, 246], [33, 32, 28], selected, [8, 101, 121]]
  const darkSwatches = [dark, [40, 40, 40], [238, 238, 236], [8, 44, 54], [76, 204, 230]]
  await expect.poll(() => swatchColors(322)).toEqual(lightSwatches) // System, left halves
  await expect.poll(() => swatchColors(330)).toEqual(darkSwatches) // System, right halves
  await expect.poll(() => swatchColors(486)).toEqual(lightSwatches)
  await expect.poll(() => swatchColors(646)).toEqual(darkSwatches)
  await expect.poll(() => swatchColors(806)).toEqual([slate, [243, 244, 247], [28, 32, 40], [213, 237, 244], [16, 79, 103]])
  await page.mouse.move(550, 130)
  assert.equal(await choice(page), null)
  await expectTheme(dark)
  await page.mouse.click(686, 176) // The swatch is part of the Dark card's hit target.
  await expect.poll(() => choice(page)).toBe('dark')
  await page.keyboard.press('ArrowLeft')
  await expect.poll(() => choice(page)).toBe('light')
  await expect.poll(previewColors).toEqual([light, dark, light, dark, slate])
  await page.keyboard.press('ArrowRight')
  await expect.poll(() => choice(page)).toBe('dark')
  await documents(page)
  await focused(page)
  await page.keyboard.type('Theme selection survived')
  await page.mouse.click(998, 20) // Save all
  await expect.poll(() => savedParagraph(page)).toBe('Theme selection survived')

  await page.emulateMedia({ colorScheme: 'light' })
  await page.reload()
  await ready(page)
  await expectTheme(dark)
  await page.mouse.click(420, 192)
  await page.keyboard.press('Control+a')
  await openSettings(page)
  await selectSettings(page, 'about')
  // The first stem of «Каталог UIKit» sits on the body text guide in both frames.
  await expect.poll(async () => (await pixelAt(page, 310, 136))[0]).toBeGreaterThan(dark[0] + 64)
  await openUIKit(page)
  await settingsBack(page)
  await selectSettings(page, 'appearance')
  await page.mouse.click(864, 130)
  await expect.poll(() => choice(page)).toBe('slate')
  await page.keyboard.press('Escape') // Back from a desktop settings page
  await expectLayers([243, 244, 247], slate, [223, 226, 231], [213, 237, 244])
  await focused(page)
  await page.keyboard.type('Back restored the selection')
  await page.mouse.click(998, 20)
  await expect.poll(() => savedParagraph(page)).toBe('Back restored the selection')
  await openSettings(page)
  await selectSettings(page, 'data')
  const navFill = (x, y) => expect.poll(() => pixelAt(page, x, y))
  // The selected row has distinct hover and press feedback across its padding.
  await navFill(220, 136).toEqual([198, 229, 239])
  await page.mouse.down()
  await navFill(220, 136).toEqual([183, 220, 233])
  await page.mouse.up()
  await page.mouse.move(220, 188) // Hover Plugins while Data remains selected.
  await navFill(220, 188).toEqual([229, 232, 237])
  // The 56 px row sits between 4 px gaps, inset 8 px from the column edges.
  await navFill(160, 108).toEqual([213, 237, 244])
  await navFill(160, 163).toEqual([213, 237, 244])
  await navFill(160, 164).toEqual([243, 244, 247])
  await navFill(47, 136).toEqual([243, 244, 247])
  await navFill(48, 136).toEqual([213, 237, 244])
  // Only the tab strip should paint the selected fill; the vault list starts below it.
  await expect.poll(() => pixelAt(page, 319, 52)).toEqual([213, 237, 244])
  await expect.poll(() => pixelAt(page, 319, 89)).toEqual(slate)
  await page.mouse.click(354, 56)
  await page.mouse.move(900, 600)
  await page.keyboard.press('ArrowRight')
  await navFill(429, 52).toEqual([213, 237, 244])
  await page.keyboard.press('ArrowLeft')
  await navFill(319, 52).toEqual([213, 237, 244])
  await page.keyboard.press('End')
  await page.mouse.click(404, 170) // Manual download
  await page.mouse.move(900, 600)
  await page.keyboard.press('ArrowDown')
  await navFill(924, 210).toEqual([213, 237, 244])
  await page.mouse.click(834, 269) // Bytes
  await page.mouse.move(900, 600)
  await page.keyboard.press('ArrowRight')
  await navFill(869, 266).toEqual([213, 237, 244]) // KiB
  await editAttachmentLimit(page, 'text')
  await selectSettings(page, 'plugins')
  await finishSettings(page, 'save')
  assert.equal(await attachmentLimit(page), null)
  await finishSettings(page, 'discard')
  await selectSettings(page, 'attachments')
  assert.equal(await attachmentLimit(page), null)
  await editAttachmentLimit(page, limit)
  await selectSettings(page, 'plugins')
  await toggleSheets(page)
  await expect.poll(() => sheetsPreference(page)).toBe('false')
  await documents(page)
  await openSettings(page)
  await selectSettings(page, 'plugins')
  assert.equal(await attachmentLimit(page), null)
  await finishSettings(page, 'save')
  await expect.poll(() => attachmentLimit(page)).toBe(String(limit))
  assert.equal(await savedParagraph(page), 'Back restored the selection')
  await page.reload()
  await ready(page)
  assert.equal(await attachmentLimit(page), String(limit))
  assert.deepEqual(errors, [])
  await page.close()

  if (screenshots) {
    const example = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, colorScheme: 'light' })
    await example.goto(url)
    await ready(example)
    await openSettings(example)
    await selectSettings(example, 'appearance')
    await example.mouse.move(0, 739)
    await ready(example)
    await capture(example, 'desktop-settings')
    await example.mouse.move(220, 136)
    await ready(example)
    await capture(example, 'desktop-settings-hover')
    await example.mouse.move(220, 76)
    await ready(example)
    await capture(example, 'desktop-settings-selected-hover')
    await selectSettings(example, 'attachments')
    await example.mouse.move(0, 739)
    await ready(example)
    await capture(example, 'desktop-attachments')
    await selectSettings(example, 'about')
    await example.mouse.move(0, 739)
    await ready(example)
    await capture(example, 'desktop-about')
    await example.close()
  }

  const narrow = await browser.newPage({locale: 'ru-RU',
    ...devices['Pixel 7'], viewport: { width: 320, height: 640 }, deviceScaleFactor: 1, colorScheme: 'dark',
  })
  await narrow.goto(url)
  await ready(narrow)
  await openSettings(narrow, true)
  await ready(narrow)
  await capture(narrow, 'mobile-settings-dark')
  await expect.poll(() => pixelAt(narrow, 5, 560)).toEqual([55, 55, 55]) // Divider at the top of the 80 px navigation row
  await narrow.touchscreen.tap(120, 108)
  await ready(narrow)
  // The vault row label starts at the 16 px page inset.
  await expect.poll(async () => (await pixelAt(narrow, 17, 48))[0]).toBeGreaterThan(80)
  await capture(narrow, 'mobile-data-dark')
  // The last pixel of the first two-line row opens the vault list.
  await narrow.touchscreen.tap(120, 70)
  await ready(narrow)
  await capture(narrow, 'mobile-vaults-dark')
  await settingsBack(narrow, true)
  await settingsBack(narrow, true)
  // The last pixel of the third 72 px row still opens Plugins.
  await narrow.touchscreen.tap(300, 3 * 72 - 1)
  await ready(narrow)
  await toggleSheets(narrow, true)
  await expect.poll(() => sheetsPreference(narrow)).toBe('false')
  await settingsBack(narrow, true)
  await narrow.touchscreen.tap(110, 36)
  await ready(narrow)
  await capture(narrow, 'mobile-theme-cards-320')
  await narrow.touchscreen.tap(235, 196)
  await expect.poll(() => choice(narrow)).toBe('slate')
  await narrow.close()

  const phone = await browser.newPage({locale: 'ru-RU', ...devices['Pixel 7'], viewport: { width: 390, height: 844 }, deviceScaleFactor: 1 })
  const phoneErrors = []
  phone.on('pageerror', (error) => phoneErrors.push(error.message))
  await phone.goto(url)
  await ready(phone)
  await phone.touchscreen.tap(130, 76) // Open the demo note from the tree.
  await expect.poll(() => pixelAt(phone, 80, 812)).toEqual(selected)
  await openSettings(phone, true)
  await expect.poll(() => pixelAt(phone, 248, 812)).toEqual(selected)
  await capture(phone, 'mobile-settings')
  if (screenshots) {
    await selectSettings(phone, 'plugins', true)
    await capture(phone, 'mobile-plugins')
    await settingsBack(phone, true)
  }
  await selectSettings(phone, 'appearance', true)
  await capture(phone, 'mobile-appearance')
  await phone.touchscreen.tap(100, 199)
  await expect.poll(() => choice(phone)).toBe('dark')
  await settingsBack(phone, true)
  await selectSettings(phone, 'about', true)
  await expect.poll(async () => (await pixelAt(phone, 17, 100))[0]).toBeGreaterThan(dark[0] + 64)
  await capture(phone, 'mobile-about')
  await openUIKit(phone, true)
  await expect.poll(() => pixelAt(phone, 375, 700)).toEqual(dark)
  await settingsBack(phone, true) // Catalog -> About
  await settingsBack(phone, true) // About -> Settings list
  await selectSettings(phone, 'appearance', true)
  await phone.touchscreen.tap(290, 79)
  await expect.poll(() => choice(phone)).toBe('light')
  await settingsBack(phone, true) // Appearance -> Settings list
  await selectSettings(phone, 'attachments', true)
  await capture(phone, 'mobile-attachments')
  await editAttachmentLimit(phone, '18446744073709551616', true)
  await settingsBack(phone, true)
  await settingsBack(phone, true)
  await finishSettings(phone, 'save', true)
  assert.equal(await attachmentLimit(phone), null)
  await finishSettings(phone, 'discard', true)
  await selectSettings(phone, 'attachments', true)
  await editAttachmentLimit(phone, limit, true)
  await settingsBack(phone, true)
  await settingsBack(phone, true)
  await selectSettings(phone, 'plugins', true)
  await finishSettings(phone, 'save', true)
  await expect.poll(() => attachmentLimit(phone)).toBe(String(limit))
  await settingsBack(phone, true)
  await settingsBack(phone, true) // Settings list -> note
  await expect.poll(() => pixelAt(phone, 80, 812)).toEqual(selected)
  await expect.poll(() => pixelAt(phone, 380, 640)).toEqual(light)
  await phone.touchscreen.tap(75, 48)
  await focused(phone)
  await phone.reload()
  await ready(phone)
  assert.equal(await choice(phone), 'light')
  assert.equal(await attachmentLimit(phone), String(limit))
  assert.deepEqual(phoneErrors, [])
  await phone.close()
  console.log('Slint settings: desktop sections and focus restoration; mobile list, catalog and Back; cross-section save/discard and invalid input; theme and attachment limit surviving reload passed')
} finally {
  await browser.close()
}

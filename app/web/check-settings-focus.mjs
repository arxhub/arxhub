import { chromium, expect } from '@playwright/test'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { copyAt, documents, focused, openSettings, openUIKit, pixelAt, ready, selectSettings, settingsBack } from './check-controls.mjs'

const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, colorScheme: 'dark' })
  await page.goto(url)
  await ready(page)
  await expect.poll(() => copyAt(page, 420, 176)).toBe('Распределим время на подготовку демо.')
  await openSettings(page)
  await selectSettings(page, 'about')
  await openUIKit(page)
  await expect.poll(() => copyAt(page, 400, 299)).toBe('')
  await page.keyboard.insertText('UIKit input')
  await settingsBack(page)
  await selectSettings(page, 'appearance')
  await page.mouse.click(864, 130) // Slate, back on the appearance page.
  await expect.poll(() => page.evaluate(() => localStorage.getItem('arxhub.slint-demo.theme'))).toBe('slate')
  await page.keyboard.press('Escape')
  await expect.poll(() => pixelAt(page, 5, 52), { message: 'Escape returns from Settings to Documents' })
    .toEqual([213, 237, 244])
  await focused(page)
  await page.keyboard.insertText('Back restored the selection')
  await expect.poll(() => copyAt(page, 420, 176)).toBe('Back restored the selection')
  const widthKey = 'arxhub.device.navigation-width'
  const savedWidth = () => page.evaluate(key => localStorage.getItem(key), widthKey)
  const chrome = [243, 244, 247]
  const canvas = [249, 249, 251]
  const accent = [16, 79, 103]
  const divider = async (x) => {
    await expect.poll(() => pixelAt(page, x, 540)).toEqual(chrome)
    await expect.poll(() => pixelAt(page, x + 1, 540)).toEqual(canvas)
    const middle = Math.floor(page.viewportSize().height / 2)
    await expect.poll(() => pixelAt(page, x, middle)).toEqual(chrome)
    await expect.poll(() => pixelAt(page, x + 1, middle)).toEqual(canvas)
  }
  const resize = async (from, to, boundary = to) => {
    await page.mouse.move(from + 3, 540)
    await expect.poll(() => pixelAt(page, from, 540)).toEqual(accent)
    await page.mouse.down()
    await page.mouse.move(to + 3, 540, { steps: 8 })
    await expect.poll(() => pixelAt(page, boundary, 540)).toEqual(accent)
    await page.mouse.up()
    await page.mouse.move(8, 705)
    await ready(page)
  }
  const capture = async (name) => {
    if (!process.argv[3]) return
    await mkdir(process.argv[3], { recursive: true })
    await page.screenshot({ path: join(process.argv[3], name + '.png') })
  }
  await divider(284)
  await resize(284, 364)
  await expect.poll(savedWidth).toBe('324')
  await divider(364)
  await openSettings(page)
  await selectSettings(page, 'about')
  await divider(364)
  await resize(364, 340)
  await expect.poll(savedWidth).toBe('300')
  await divider(340)
  await capture('settings')
  await page.mouse.move(343, 370)
  await expect.poll(() => pixelAt(page, 341, 370)).toEqual(accent)
  await capture('settings-hover')
  await page.mouse.move(380, 370)
  await divider(340)
  await documents(page)
  await divider(340)
  await page.reload()
  await ready(page)
  await divider(340)
  await capture('documents')
  await page.setViewportSize({ width: 660, height: 740 })
  await ready(page)
  await expect.poll(() => pixelAt(page, 316, 540)).toEqual([243, 244, 247])
  await expect.poll(() => pixelAt(page, 321, 540)).toEqual([249, 249, 251])
  await page.setViewportSize({ width: 1060, height: 740 })
  await divider(340)
  await page.setViewportSize({ width: 1440, height: 900 })
  await divider(340)
  await resize(340, 800, 520)
  await expect.poll(savedWidth).toBe('480')
  await resize(520, 70, 216)
  await expect.poll(savedWidth).toBe('176')
  console.log('Slint settings: focus and Back, shared navigation divider, drag in both apps, local width after reload, resize and limits passed')
} finally {
  await browser.close()
}

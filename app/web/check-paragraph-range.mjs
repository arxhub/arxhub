import { chromium, devices, expect } from '@playwright/test'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { focused, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })

const copied = (page) =>
  page.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }))
    return clipboardData.getData('text')
  })

try {
  for (const mobile of [false, true]) {
    const page = await browser.newPage({locale: 'ru-RU',
      ...(mobile ? devices['Pixel 7'] : {}),
      viewport: mobile ? { width: 390, height: 844 } : { width: 1060, height: 740 },
      deviceScaleFactor: 1,
      permissions: ['clipboard-read', 'clipboard-write'],
    })
    const errors = []
    page.on('pageerror', (error) => errors.push(error.message))
    const press = (key) => page.keyboard.press(key)
    const focusNote = async () => {
      if (mobile) {
        await page.touchscreen.tap(130, 136)
        await ready(page)
        await page.touchscreen.tap(75, 105)
      } else {
        await page.mouse.click(420, 193)
      }
      await focused(page)
    }
    const allText = async () => {
      await press('Control+a')
      return copied(page)
    }
    const save = () => (mobile ? page.touchscreen.tap(275, 747) : page.mouse.click(998, 20))
    await page.goto(url)
    await ready(page)
    await focusNote()
    await press('Control+a')
    await page.keyboard.insertText('Первый')
    await press('End')
    await press('Enter')
    await ready(page)
    await focused(page)
    await page.keyboard.insertText('Второй')
    if (!mobile) {
      await ready(page)
      await page.mouse.move(358, 192)
      await page.mouse.down()
      await page.mouse.move(349, 216, { steps: 12 })
      await expect.poll(() => copied(page)).toBe('Первый\n\nВторой')
      if (screenshots) await page.screenshot({ path: join(screenshots, 'block-drag.png') })
      await page.mouse.move(370, 192, { steps: 10 })
      await expect.poll(() => copied(page)).toBe('в')
      await page.mouse.move(349, 216, { steps: 10 })
      await page.mouse.up()
      await expect.poll(() => copied(page)).toBe('Первый\n\nВторой')
      await page.keyboard.down('Control')
      await page.mouse.click(352, 192)
      await page.keyboard.up('Control')
      await expect.poll(() => copied(page)).toBe('Второй')
      await page.keyboard.down('Meta')
      await page.mouse.click(352, 192)
      await page.keyboard.up('Meta')
      await expect.poll(() => copied(page)).toBe('Первый\n\nВторой')
      await page.mouse.click(351, 192)
      await page.keyboard.down('Shift')
      await page.mouse.click(353, 216)
      await page.keyboard.up('Shift')
      await expect.poll(() => copied(page)).toBe('Первый\n\nВторой')
      await press('Escape')
      await ready(page)
      await page.mouse.click(353, 218)
      await ready(page)
    }
    await press('Home')
    await press('ArrowRight')
    await press('ArrowRight')
    await page.keyboard.down('Shift')
    for (let i = 0; i < 6; i++) await press('ArrowLeft')
    await page.keyboard.up('Shift')
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    if (screenshots) await page.screenshot({ path: join(screenshots, `range-${mobile ? 'mobile' : 'desktop'}.png`) })
    await press('Shift+Tab')
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Tab')
    await ready(page)
    await expect.poll(allText).toBe('Пер\tорой')
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Control+b')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await page.keyboard.type('X')
    await ready(page)
    await expect.poll(allText).toBe('ПерXорой')
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Shift+ArrowRight')
    await expect.poll(() => copied(page)).toBe('ый\nВт')
    await press('Shift+ArrowLeft')
    await page.evaluate(() => navigator.clipboard.writeText('🌍'))
    await press('Control+v')
    await ready(page)
    await expect.poll(allText).toBe('Пер🌍орой')
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    const ime = await page.context().newCDPSession(page)
    await ime.send('Input.imeSetComposition', { text: 'とうきょう', selectionStart: 5, selectionEnd: 5 })
    await ime.send('Input.imeSetComposition', { text: '東京', selectionStart: 2, selectionEnd: 2 })
    await ime.send('Input.insertText', { text: '東京' })
    await ready(page)
    await expect.poll(allText).toBe('Пер東京орой')
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Delete')
    await ready(page)
    await expect.poll(allText).toBe('Перорой')
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Control+Shift+z')
    await ready(page)
    await expect.poll(allText).toBe('Перорой')
    await press('Control+z')
    await ready(page)
    await press('Enter')
    await ready(page)
    await page.keyboard.type('Y')
    await expect.poll(allText).toBe('Пер\nYорой')
    await press('Control+z')
    await ready(page)
    await press('Control+z')
    await ready(page)
    await expect.poll(() => copied(page)).toBe('вый\nВт')
    await press('Backspace')
    await ready(page)
    await expect.poll(allText).toBe('Перорой')
    await save()
    await expect
      .poll(() =>
        page.evaluate(() => {
          const workspace = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? '{}')
          if (!workspace.note) return null
          const content = JSON.parse(workspace.note).doc.content
          return [content[0].content.map((run) => run.text).join(''), content[1].type]
        }),
      )
      .toEqual(['Перорой', 'spreadsheet_embed'])
    await page.reload()
    await ready(page)
    await focusNote()
    await expect.poll(allText).toBe('Перорой')
    const long = 'Строка '.repeat(21).trimEnd()
    await page.keyboard.insertText(long)
    await press('End')
    await press('Enter')
    await ready(page)
    await page.keyboard.insertText('Второй')
    await press('Home')
    await press('ArrowUp')
    await page.keyboard.type('Q')
    await expect.poll(async () => (await allText()).split('\n')).toEqual([expect.stringMatching(/^Строка .*Q.*$/), 'Второй'])
    expect(errors).toEqual([])
    console.log(
      `Cross-paragraph selection, copy, typing, paste, IME, Delete, Undo/Redo, wrapped Up, save and reopen in ${mobile ? 'mobile' : 'desktop'} frame`,
    )
    await page.close()
  }
} finally {
  await browser.close()
}

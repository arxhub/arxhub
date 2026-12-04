import { chromium, devices, expect } from '@playwright/test'
import { mkdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { openSettings, pixelAt, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4189/', output] = process.argv.slice(2)
if (output) await mkdir(output, {recursive: true})
const paragraph = text => ({type: 'paragraph', content: [{type: 'text', text}]})
const heading = (text, level) => ({...paragraph(text), type: 'heading', attrs: {level}})
const items = ['Помидоры, 4 шт.', 'Фета, 150 г', 'Огурцы, 2 шт.', 'Оливковое масло', 'Красный лук']
const note = {version: 1, doc: {type: 'doc', content: [
  heading('Греческий салат', 1), paragraph('На двоих · 15 минут'), heading('Список покупок', 2),
  {type: 'task_list', content: items.map((label, i) => ({type: 'task_item', attrs: {checked: i === 3}, content: [paragraph(label)]}))},
  heading('Приготовление', 2), paragraph('1. Нарежьте огурцы и помидоры крупными кусочками.'),
  paragraph('2. Добавьте тонко нарезанный лук и оливки. Перемешайте с маслом.'),
  paragraph('3. Положите сверху фету и посыпьте орегано.'), heading('На заметку', 2), paragraph('Заправляйте перед подачей.'),
]}}
const workbook = await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8')
const seed = JSON.stringify({note: JSON.stringify(note), workbook, sheets_enabled: true})
const browser = await chromium.launch({args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader']})
try {
  for (const [width, height] of [[320, 640], [390, 844]]) {
    for (const [locale, colorScheme] of [['ru-RU', 'light'], ['en-US', 'dark']]) {
      const page = await browser.newPage({...devices['Pixel 7'], viewport: {width, height}, locale, colorScheme, deviceScaleFactor: 1})
      const errors = []
      page.on('pageerror', error => errors.push(error.message))
      await page.addInitScript(seed => {
        if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', seed)
      }, seed)
      const tap = async (x, y) => { await page.touchscreen.tap(x, y); await ready(page) }
      const snap = name => output && page.screenshot({path: join(output, name + '-' + width + '-' + locale + '.png')})
      const checked = () => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note)
        .doc.content.find(block => block.type === 'task_list').content.map(item => item.attrs.checked))
      await page.goto(url)
      await ready(page)
      await snap('tree')
      await tap(118, 76)
      await snap('reading')
      const fileActions = {clip: {x: width - 96, y: height - 128, width: 96, height: 48}}
      const beforeChecking = await page.screenshot(fileActions)
      const border = await pixelAt(page, 4, height - 128)
      expect(await pixelAt(page, 4, height - 80)).toEqual(border)
      expect(await pixelAt(page, 4, height - 127)).not.toEqual(border)
      expect(await pixelAt(page, 4, height - 79)).not.toEqual(border)
      await tap(25, 216)
      await tap(25, 268)
      await expect(page.locator('input:focus')).toHaveCount(0)
      await expect.poll(checked).toEqual([true, true, false, true, false])
      expect((await page.screenshot(fileActions)).equals(beforeChecking)).toBe(true)
      await snap('checked')
      await page.reload()
      await ready(page)
      await expect(page.locator('input:focus')).toHaveCount(0)
      await openSettings(page, true)
      await tap(width * .25, height - 32)
      await tap(width * .25, height - 32)
      // Another tap on the active type dismisses the layer and leaves the page in place.
      await tap(width * .16, height - 32)
      const barePage = await page.screenshot()
      await tap(width * .16, height - 32)
      expect((await page.screenshot()).equals(barePage)).toBe(false)
      await snap('open-files')
      const rowFill = await pixelAt(page, 4, height - 200)
      expect(await pixelAt(page, width - 4, height - 200)).toEqual(rowFill)
      expect(await pixelAt(page, 4, height - 152)).not.toEqual(rowFill)
      await tap(width / 2, height - 200)
      const recipeViewport = {clip: {x: 16, y: 112, width: width - 32, height: 128}}
      const beforeScroll = await page.screenshot(recipeViewport)
      const cdp = await page.context().newCDPSession(page)
      const point = y => [{x: width / 2, y}]
      await cdp.send('Input.dispatchTouchEvent', {type: 'touchStart', touchPoints: point(height - 152)})
      for (let y = height - 168; y > 172; y -= 16) {
        await cdp.send('Input.dispatchTouchEvent', {type: 'touchMove', touchPoints: point(y)})
      }
      await cdp.send('Input.dispatchTouchEvent', {type: 'touchEnd', touchPoints: []})
      await ready(page)
      await expect.poll(async () => (await page.screenshot(recipeViewport)).equals(beforeScroll)).toBe(false)
      await expect(page.locator('input:focus')).toHaveCount(0)
      await expect.poll(checked).toEqual([true, true, false, true, false])
      await snap('recipe')
      const atRecipe = await page.screenshot(recipeViewport)
      await openSettings(page, true)
      await snap('settings')
      await tap(width / 2, height - 32)
      await snap('settings-sections')
      await tap(width / 2, height - 32)
      await tap(width * .25, height - 32)
      await expect.poll(async () => (await page.screenshot(recipeViewport)).equals(atRecipe)).toBe(true)
      if (width === 390) {
        await tap(144, height - 168)
        await page.keyboard.press('End')
        await page.keyboard.insertText('!')
        await page.setViewportSize({width, height: 620})
        await ready(page)
        await snap('draft-resized')
        await tap(60, 620 - 160)
        await expect(page.locator('input:focus')).toHaveCount(1)
        await page.keyboard.press('Home')
        await page.keyboard.insertText('+')
        await tap(width - 48, 620 - 104)
        await expect.poll(() => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note)
          .doc.content.at(-1).content[0].text)).toBe('+Заправляйте перед подачей.!')
      }
      await page.setViewportSize({width, height})
      // A stale device-local reference returns to the tree. Closing the last tab clears the reference.
      await page.evaluate(() => localStorage.setItem('arxhub.device.phone-document', 'missing/gone'))
      await page.reload()
      await ready(page)
      await tap(118, 76)
      await expect.poll(() => page.evaluate(() => localStorage.getItem('arxhub.device.phone-document'))).toBe('demo/note')
      await tap(width * .25, height - 32)
      await tap(width - 24, height - 200)
      await expect.poll(() => page.evaluate(() => localStorage.getItem('arxhub.device.phone-document'))).toBe('')
      // Search spans the whole vault, including files in the closed root.
      await tap(80, 24)
      await tap(width * .16, height - 32)
      await tap(width / 2, height - 104)
      await page.keyboard.insertText('пЛаН')
      await ready(page)
      await tap(width / 2, height - 200)
      const lastFile = () => page.evaluate(() => localStorage.getItem('arxhub.device.phone-document'))
      await expect.poll(lastFile).toBe('demo/workbook')
      expect(errors).toEqual([])
      await page.close()
      console.log(width, locale, colorScheme, 'second tap, vault finder, checklist, save/reopen and scroll')
    }
  }
} finally {
  await browser.close()
}

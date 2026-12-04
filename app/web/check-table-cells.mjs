import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir, mkdtemp } from 'node:fs/promises'
import { join } from 'node:path'
import { clipboardFormats, copyAt, ready } from './check-controls.mjs'
const [url = 'http://127.0.0.1:4176/', suppliedOutput] = process.argv.slice(2)
const output = suppliedOutput ?? (await mkdtemp('/tmp/arx-table-cells-'))
await mkdir(output, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, permissions: ['clipboard-read', 'clipboard-write'] })
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(url)
  await ready(page)
  await copyAt(page, 420, 193)
  await page.keyboard.insertText('/таб')
  await ready(page)
  await page.keyboard.press('Enter')
  await ready(page)
  const values = ['Маршрут', 'Расстояние', 'До маяка', '7 км']
  for (let i = 0; i < values.length; i++) {
    await page.keyboard.insertText(values[i])
    await ready(page)
    if (i + 1 < values.length) {
      await page.keyboard.press('Tab')
      await ready(page)
    }
  }
  await page.mouse.move(368, 184)
  await page.mouse.down()
  await page.mouse.move(492, 225, { steps: 20 })
  await page.mouse.up()
  await ready(page)
  const copy = (target = page) =>
    target.evaluate(() => {
      const data = new DataTransfer()
      document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, bubbles: true, cancelable: true }))
      return data.getData('text/plain')
    })
  // The range first covers one column. Select All expands it to the whole table.
  await page.mouse.move(368, 184)
  await page.mouse.down()
  await page.mouse.move(386, 225, { steps: 12 })
  await page.mouse.up()
  await ready(page)
  await expect.poll(() => copy()).toBe('Маршрут\nДо маяка')
  await page.keyboard.press('Control+a')
  const complete = 'Маршрут\tРасстояние\nДо маяка\t7 км'
  const cleared = '\t\n\t'
  await expect.poll(() => copy()).toBe(complete)
  await page.keyboard.press('Control+x')
  await expect.poll(() => copy()).toBe(cleared)
  await expect.poll(() => clipboardFormats(page)).toMatchObject({
    text: complete,
    html: expect.stringContaining('data-arxcompose-cells-v1'),
  })
  await page.keyboard.press('Control+v')
  await expect.poll(() => copy()).toBe(complete)
  await page.keyboard.press('Control+z')
  await expect.poll(() => copy()).toBe(cleared)
  await page.keyboard.press('Control+Shift+z')
  await expect.poll(() => copy()).toBe(complete)
  await page.screenshot({ path: join(output, 'table-selection.png') })
  await expect.poll(() => copy()).toBe('Маршрут\tРасстояние\nДо маяка\t7 км')
  await page.mouse.click(521, 227)
  await ready(page)
  await page.screenshot({ path: join(output, 'table-menu.png') })
  // A freshly opened native Slint menu has no active item.
  for (let i = 0; i < 10; i++) await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await ready(page)
  const save = async () => {
    await page.mouse.click(962, 20)
    await ready(page)
  }
  const rows = () =>
    page.evaluate(() => {
      const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') || '{}')
      const table = saved.note && JSON.parse(saved.note).doc.content.find((b) => b.type === 'table')
      return table?.content
    })
  await save()
  await expect.poll(async () => (await rows())?.[0]?.content?.[0]?.attrs?.rowspan).toBe(2)
  const merged = (await rows())[0].content[0]
  assert.equal(merged.attrs.colspan, 2)
  assert.deepEqual(
    merged.content.map((p) => p.content.map((t) => t.text).join('')),
    values,
  )
  await page.screenshot({ path: join(output, 'table-merged.png') })
  const mergedPage = await browser.newPage({
    locale: 'ru-RU', viewport: {width: 1060, height: 740}, storageState: await page.context().storageState(),
  })
  await mergedPage.goto(url)
  await ready(mergedPage)
  await mergedPage.mouse.click(366, 193)
  await mergedPage.keyboard.press('Tab')
  await mergedPage.keyboard.insertText('Внизу')
  await mergedPage.keyboard.press('Shift+Tab')
  await mergedPage.keyboard.insertText('Целиком')
  await mergedPage.keyboard.press('Control+s')
  await expect.poll(() => mergedPage.evaluate(() => {
    const snapshot = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1'))
    const rows = JSON.parse(snapshot.note).doc.content[0].content
    return rows.map(row => (row.content?.[0]?.content ?? []).map(p => p.content.map(t => t.text).join('')))
  })).toEqual([['Целиком'], [], ['Внизу']])
  await mergedPage.close()
  await page.bringToFront()
  await page.mouse.click(963, 61)
  await ready(page)
  await save()
  const restored = await rows()
  assert.deepEqual(
    restored.map((row) => row.content.map((c) => c.content[0].content[0].text)),
    [values.slice(0, 2), values.slice(2)],
  )
  await page.reload()
  await ready(page)
  assert.deepEqual(await rows(), restored)
  const phone = await browser.newPage({locale: 'ru-RU',
    ...devices['Pixel 7'],
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 1,
    permissions: ['clipboard-read', 'clipboard-write'],
    storageState: await page.context().storageState(),
  })
  phone.on('pageerror', (e) => errors.push(e.message))
  await phone.goto(url)
  await ready(phone)
  const tap = async (x, y) => {
    await phone.touchscreen.tap(x, y)
    await ready(phone)
  }
  await tap(118, 136)
  await tap(58, 103)
  await tap(88, 105)
  await phone.screenshot({ path: join(output, 'table-touch-menu.png') })
  await tap(165, 407)
  await tap(145, 151)
  await phone.screenshot({ path: join(output, 'table-touch-selection.png') })
  await expect.poll(() => copy(phone)).toBe('Маршрут\tРасстояние\nДо маяка\t7 км')
  await tap(184, 156)
  await tap(165, 616)
  await expect.poll(() => phone.evaluate(() => navigator.clipboard.readText())).toBe('Маршрут\tРасстояние\nДо маяка\t7 км')
  assert.deepEqual(errors, [])
  console.log(
    'Ctrl+A extended the cell selection. System cut/paste kept TSV and rich cells, one Undo and Redo restored the complete rectangle. Merging and phone menu copy also passed.',
  )
} finally {
  await browser.close()
}

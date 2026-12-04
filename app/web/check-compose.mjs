import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { focused, pixelAt, ready } from './check-controls.mjs'

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const dir = process.argv[3] ?? (await mkdtemp(join(tmpdir(), 'arx-compose-check-')))
const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, deviceScaleFactor: 1, acceptDownloads: true })
const errors = []
page.on('pageerror', (e) => errors.push(e.message))
const paragraph = (id, text) => ({ type: 'paragraph', attrs: { arxId: id }, content: [{ type: 'text', text }] })
const note = {
  version: 1,
  doc: {
    type: 'doc',
    content: [
      { type: 'heading', attrs: { arxId: 'title', level: 1 }, content: [{ type: 'text', text: 'План похода' }] },
      paragraph('intro', 'Уточнить маршрут'),
      { type: 'section', attrs: { arxId: 'kit', title: 'Снаряжение' }, content: [paragraph('water', 'Вода и карта')] },
      { type: 'select', attrs: { arxId: 'status', label: 'Статус', options: ['В работе', 'Готово'], value: 'В работе' } },
      { type: 'attachment', attrs: { arxId: 'attachment' } },
      { type: 'image_block', attrs: { arxId: 'image' } },
    ],
  },
}
const workbook = await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8')
const saved = () => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content)
const click = async (x, y) => {
  await page.mouse.move(x, y)
  await ready(page)
  await page.mouse.click(x, y, { delay: 40 })
  await ready(page)
}
const save = () => click(987, 20)
const snap = (name) => page.screenshot({ path: join(dir, name + '.png') })
try {
  await page.addInitScript(
    (data) => {
      if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', data)
    },
    JSON.stringify({ note: JSON.stringify(note), workbook, sheets_enabled: true }),
  )
  await page.goto(process.argv[2])
  await ready(page)
  await snap('initial')
  await click(420, 174)
  await focused(page)
  await page.keyboard.press('Control+a')
  await ready(page)
  await snap('format-bar')
  await click(538, 141) // Highlight on the selection toolbar.
  await page.mouse.move(750, 250)
  await expect.poll(() => pixelAt(page, 529, 134)).toEqual([222, 247, 249])
  await snap('format-active')
  await page.keyboard.press('Control+k')
  await ready(page)
  await snap('link-popup')
  await page.keyboard.insertText('https://example.org/route')
  await page.keyboard.press('Enter')
  await ready(page)
  await save()
  await expect
    .poll(async () =>
      (await saved())
        .find((b) => b.attrs?.arxId === 'intro')
        .content[0].marks?.map((m) => m.type)
        .sort(),
    )
    .toEqual(['highlight', 'link'])
  const pick = async (x, y, file) => {
    const chooser = page.waitForEvent('filechooser', { timeout: 10000 })
    await click(x, y)
    await (await chooser).setFiles(file)
    await ready(page)
  }
  const contents = 'Вода, карта, компас'
  await pick(402, 351, { name: 'Список.txt', mimeType: 'text/plain', buffer: Buffer.from(contents) })
  await expect
    .poll(async () => {
      await save()
      return (await saved()).find((b) => b.type === 'attachment').attrs.name
    })
    .toBe('Список.txt')
  const download = page.waitForEvent('download', { timeout: 10000 })
  await click(400, 351)
  const original = await download
  assert.equal(original.suggestedFilename(), 'Список.txt')
  assert.equal(await readFile(await original.path(), 'utf8'), contents)
  const map = new URL('../../siyuan/fixtures/reference/data/assets/route-20261202090100-map0001.png', import.meta.url)
  await pick(405, 396, { name: 'Маршрут.png', mimeType: 'image/png', buffer: await readFile(map) })
  await expect
    .poll(async () => {
      await save()
      return (await saved()).find((b) => b.type === 'image_block').attrs.path
    })
    .toMatch(/^attachments\/[0-9a-f]{64}$/)
  await page.reload()
  await ready(page)
  await snap('media')
  await click(343, 219) // Fold the section and bring the choice and attachment up by one row.
  const secondDownload = page.waitForEvent('download', { timeout: 10000 })
  await click(400, 307)
  assert.equal((await secondDownload).suggestedFilename(), 'Список.txt')
  await click(343, 219)
  await page.mouse.move(315, 308)
  await page.mouse.down()
  await page.mouse.move(370, 291, { steps: 10 })
  await page.mouse.move(407, 203, { steps: 15 })
  await page.mouse.up()
  await ready(page)
  await save()
  await expect.poll(async () => (await saved()).map((b) => b.attrs.arxId)).toEqual(['title', 'intro', 'status', 'kit', 'attachment', 'image'])
  await click(962, 60) // Undo the move.
  await save()
  await expect.poll(async () => (await saved())[2].attrs.arxId).toBe('kit')
  await click(785, 308)
  await snap('options')
  await click(673, 429) // Configure options at the end of the choice menu.
  await snap('configure')
  await click(440, 343)
  await focused(page)
  await page.keyboard.press('Control+a')
  await page.keyboard.insertText('В пути')
  await click(438, 416)
  await focused(page)
  await page.keyboard.insertText('Привал')
  await page.keyboard.press('Enter')
  await ready(page)
  await click(937, 308) // Close configuration.
  await save()
  const choice = (await saved()).find((b) => b.type === 'select').attrs
  assert.deepEqual(
    choice.options.map((o) => o.label),
    ['В пути', 'Готово', 'Привал'],
  )
  assert.equal(choice.value, 'В работе')
  await page.reload()
  await ready(page)
  await snap('finished')
  await click(1040, 60)
  await snap('details')
  await click(912, 195)
  await snap('properties')
  await save()
  await expect.poll(async () => (await saved())[0].type).toBe('properties')
  await click(832, 195)
  await click(865, 258)
  await focused(page)
  await page.keyboard.insertText('Экспедиция')
  await page.keyboard.press('Enter')
  await ready(page)
  await save()
  await expect.poll(async () => (await saved())[0].attrs.tags).toEqual(['Экспедиция'])
  assert.equal((await saved())[0].attrs.favorite, true)
  await page.reload()
  await ready(page)
  await click(1040, 60)
  await snap('saved-properties')
  assert.deepEqual(errors, [])
  console.log(
    'Compose: selected text formatting and URL, fold/unfold, choice editing, drag/undo, file picker and original download, image cache, page properties and reopen passed',
  )
} catch (error) {
  await snap('failure')
  console.error(dir, errors, await page.locator('input[type=file]').count())
  throw error
} finally {
  await browser.close()
}

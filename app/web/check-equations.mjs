import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { copyAt, focused, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const text = (value) => ({ type: 'text', text: value })
const paragraph = (...content) => ({ type: 'paragraph', content })
const note = {
  version: 1,
  doc: {
    type: 'doc',
    content: [
      { type: 'heading', attrs: { level: 1 }, content: [text('Скорость на маршруте')] },
      paragraph(text('Расчёт')),
      { type: 'horizontal_rule' },
      paragraph(
        text('За время '),
        { ...text('t'), marks: [{ type: 'inline_math' }] },
        text(' группа прошла расстояние '),
        { ...text('s'), marks: [{ type: 'inline_math' }] },
        text('.'),
      ),
    ],
  },
}
const workbook = await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8')
const source = String.raw`v=\frac{s}{t}\quad (t>0)`
const errors = []
let page
try {
  page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, deviceScaleFactor: 1 })
  page.on('pageerror', (e) => errors.push(e.message))
  await page.addInitScript(
    (seed) => {
      if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', seed)
    },
    JSON.stringify({ note: JSON.stringify(note), workbook, sheets_enabled: true }),
  )
  const saved = () => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content)
  const save = async () => {
    await page.mouse.click(998, 20)
    await ready(page)
  }
  const snap = async (name) => {
    if (screenshots) await page.screenshot({ path: join(screenshots, name + '.png') })
  }

  await page.goto(url)
  await ready(page)
  await expect.poll(() => copyAt(page, 422, 174)).toBe('Расчёт')
  await page.keyboard.insertText('/форм')
  await ready(page)
  await focused(page)
  await page.keyboard.press('Enter', { delay: 75 })
  await ready(page)
  await focused(page)
  await page.keyboard.insertText(source)
  await ready(page)
  await snap('equation-editing')
  await page.keyboard.press('Control+Enter')
  await ready(page)
  await focused(page)
  const inlineSource = String.raw`s=v\cdot t`
  await page.keyboard.insertText(inlineSource)
  await page.keyboard.press('Control+a')
  await page.keyboard.press('Control+Shift+e')
  await ready(page)
  await save()
  const block = async () => (await saved())[1]
  await expect.poll(async () => [(await block()).type, (await block()).content?.[0]?.text]).toEqual(['math_block', source])
  const inline = async () => (await saved())[2].content[0]
  await expect.poll(inline).toMatchObject({ text: inlineSource, marks: [{ type: 'inline_math' }] })
  await page.reload()
  await ready(page)
  await snap('equation-reading')
  assert.equal((await saved())[4].content[1].marks[0].type, 'inline_math')
  await expect.poll(() => copyAt(page, 578, 173)).toBe(source)
  const updated = String.raw`v=\frac{2s}{t}`
  await page.keyboard.insertText(updated)
  await save()
  await expect.poll(async () => (await block()).content?.[0]?.text).toBe(updated)
  const selectInline = async () => {
    await expect.poll(() => copyAt(page, 423, 210)).toBe(inlineSource)
  }
  await selectInline()
  await page.keyboard.press('Control+Shift+e')
  await ready(page)
  await save()
  await expect.poll(async () => (await inline()).marks ?? []).toEqual([])
  await selectInline()
  await page.keyboard.press('Control+z')
  await ready(page)
  await save()
  await expect.poll(async () => (await inline()).marks).toEqual([{ type: 'inline_math' }])
  const phone = await browser.newPage({locale: 'ru-RU',
    ...devices['Pixel 7'],
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 1,
    colorScheme: 'dark',
  })
  phone.on('pageerror', (e) => errors.push(e.message))
  const state = await page.evaluate(() => localStorage.getItem('arxhub.slint-demo.v1'))
  await phone.addInitScript((seed) => localStorage.setItem('arxhub.slint-demo.v1', seed), state)
  await phone.goto(url)
  await ready(phone)
  await phone.touchscreen.tap(130, 136)
  await ready(phone)
  if (screenshots) await phone.screenshot({ path: join(screenshots, 'equation-mobile-dark.png') })
  await phone.touchscreen.tap(190, 155)
  await focused(phone)
  await phone.keyboard.press('Control+a')
  const phoneSource = await phone.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }))
    return clipboardData.getData('text')
  })
  assert.equal(phoneSource, updated)
  assert.deepEqual(errors, [])
  console.log(
    'LaTeX: slash insertion, source focus, fraction, Ctrl+Enter below, Save/reopen, edit and inline mark creation/removal/undo passed',
  )
} catch (error) {
  console.error(errors)
  if (screenshots) await page.screenshot({ path: join(screenshots, 'equation-failure.png') })
  throw error
} finally {
  await browser.close()
}

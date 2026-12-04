import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { focused, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const text = (value, ...marks) => ({ type: 'text', text: value, marks: marks.map(type => ({ type })) })
const content = [
  { type: 'heading', attrs: { level: 1 }, content: [text('Маршрут вдоль реки')] },
  { type: 'paragraph', content: [text('У реки '), text('поворот к мосту', 'strong', 'highlight'), text(' — дальше по тропе.')] },
  { type: 'paragraph', content: [text('Перед мостом свериться с картой.')] },
]
const fixture = {
  workbook: await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8'),
  note: JSON.stringify({ version: 1, doc: { type: 'doc', content } }),
  sheets_enabled: true,
}
// Locate the actual coloured range in the Slint render, including its background between words.
async function highlight(page, rgb) {
  const png = await page.screenshot()
  return page.evaluate(async ({ png, rgb }) => {
    const image = await createImageBitmap(new Blob([Uint8Array.from(png)], { type: 'image/png' }))
    const ctx = new OffscreenCanvas(image.width, image.height).getContext('2d')
    ctx.drawImage(image, 0, 0)
    const { data } = ctx.getImageData(0, 0, image.width, image.height)
    let firstX = 0, count = 0, left = image.width, right = 0, top = image.height, bottom = 0
    for (let i = 0; i < data.length; i += 4) {
      if (data[i] !== rgb[0] || data[i + 1] !== rgb[1] || data[i + 2] !== rgb[2]) continue
      const x = (i / 4) % image.width, y = Math.floor(i / 4 / image.width)
      left = Math.min(left, x); right = Math.max(right, x); top = Math.min(top, y); bottom = Math.max(bottom, y)
      if (count === 0) firstX = x
      count++
    }
    let ink = 0
    for (let y = top; y <= bottom; y++) for (let x = left; x <= right; x++) {
      const i = (y * image.width + x) * 4
      if (data[i] < 100 && data[i + 1] < 100 && data[i + 2] < 100) ink++
    }
    return { count, firstX, left, right, top, bottom, inkRatio: ink / ((right - left + 1) * (bottom - top + 1)) }
  }, { png: [...png], rgb })
}

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, colorScheme: 'light' })
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  await page.addInitScript(data => {
    if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', JSON.stringify(data))
  }, fixture)
  await page.goto(url)
  await ready(page)
  const yellow = [255, 240, 168], dark = [97, 81, 36]
  const before = await highlight(page, yellow)
  assert.ok(before.count > 200, 'imported mark visible before focus')
  await page.mouse.click(before.left + 3, (before.top + before.bottom) / 2)
  await focused(page)
  await expect.poll(async () => (await highlight(page, yellow)).count).toBeGreaterThan(200)
  await page.keyboard.press('Control+Home')
  for (let i = 0; i < 'У реки поворот к'.length; i++) await page.keyboard.press('ArrowRight')
  await page.keyboard.insertText(' старому')
  await ready(page)
  await focused(page)
  await expect.poll(async () => (await highlight(page, yellow)).count).toBeGreaterThan(200)
  const active = await highlight(page, yellow)
  assert.ok(active.inkRatio < before.inkRatio * 1.35, `Marked glyphs overpainted: ${before.inkRatio} before, ${active.inkRatio} during input`)
  if (screenshots) await page.screenshot({ path: join(screenshots, 'active-marks-light.png') })
  for (const _ of 'старому') await page.keyboard.press('Shift+ArrowLeft')
  await ready(page)
  const copied = await page.evaluate(() => {
    const data = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', {clipboardData: data, bubbles: true, cancelable: true}))
    return data.getData('text')
  })
  assert.equal(copied, 'старому')
  await page.keyboard.press('ArrowRight')
  const ime = await page.context().newCDPSession(page)
  await ime.send('Input.imeSetComposition', { text: ' деревянному', selectionStart: ' деревянному'.length, selectionEnd: ' деревянному'.length })
  await ready(page)
  assert.ok((await highlight(page, yellow)).count > 200, 'neighbouring marks stay visible during IME composition')
  await ime.send('Input.insertText', {text: ' деревянному'})
  await ready(page)
  await focused(page)
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(async () => (await highlight(page, dark)).count).toBeGreaterThan(200)
  if (screenshots) await page.screenshot({ path: join(screenshots, 'active-marks-dark.png') })
  await page.mouse.click(987, 20)
  await expect.poll(async () => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[1].content
    .filter(run => run.marks?.some(m => m.type === 'highlight')).map(run => run.text).join(''))).toBe('поворот к старому деревянному мосту')
  await page.reload()
  await ready(page)
  assert.ok((await highlight(page, dark)).count > 200, 'format survives reopen')
  assert.deepEqual(errors, [])
  const phone = await browser.newPage({locale: 'ru-RU', ...devices['Pixel 7'], viewport: { width: 320, height: 844 }, deviceScaleFactor: 1, colorScheme: 'light' })
  const phoneErrors = []
  phone.on('pageerror', e => phoneErrors.push(e.message))
  const phoneNote = structuredClone(content)
  phoneNote[1].content = [
    text('Трек маршрута '), text('маршрут_от_старого_моста_до_набережной_и_паромной_переправы.gpx', 'strong', 'highlight'), text(' сохранён на телефоне.'),
  ]
  await phone.addInitScript(data => localStorage.setItem('arxhub.slint-demo.v1', JSON.stringify(data)), {
    ...fixture, note: JSON.stringify({ version: 1, doc: { type: 'doc', content: phoneNote } }),
  })
  await phone.goto(url)
  await ready(phone)
  await phone.touchscreen.tap(130, 136)
  await ready(phone)
  const narrow = await highlight(phone, yellow)
  assert.ok(narrow.bottom - narrow.top > 35, 'long imported mark wraps on a phone')
  await phone.touchscreen.tap(narrow.firstX + 4, narrow.top + 6)
  await focused(phone)
  await phone.keyboard.press('Control+Home')
  for (const _ of 'Трек маршрута маршрут_') await phone.keyboard.press('ArrowRight')
  await phone.keyboard.insertText('летом_')
  await ready(phone)
  await focused(phone)
  const wrap = await highlight(phone, yellow)
  assert.ok(wrap.bottom - wrap.top > 35 && wrap.count > 300, 'styled input spans several native lines on a phone')
  if (screenshots) await phone.screenshot({path:join(screenshots, 'active-marks-mobile.png')})
  assert.deepEqual(phoneErrors, [])
  console.log('Mixed Cyrillic input, IME composition, selection and saved marks in both themes, and wrapped touch editing at 320px passed')
} finally {
  await browser.close()
}

import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { copyAt, focused, pixelAt, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', supplied] = process.argv.slice(2)
const temp = await mkdtemp(join(tmpdir(), 'arx-columns-'))
const output = supplied ?? temp
await mkdir(output, { recursive: true })
const archive = join(temp, 'plan.zip')
execFileSync('python3', ['-m', 'zipfile', '-c', archive, 'data'], {
  cwd: fileURLToPath(new URL('../../siyuan/fixtures/columns/', import.meta.url)),
})

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const context = await browser.newContext({locale: 'ru-RU', viewport: { width: 1440, height: 900 }, colorScheme: 'light', deviceScaleFactor: 1 })
const page = await context.newPage()
const errors = []
context.on('page', (p) => p.on('pageerror', (e) => errors.push(e.message)))
page.on('pageerror', (e) => errors.push(e.message))
const click = async (target, x, y) => {
  await target.mouse.click(x, y)
  await ready(target)
}
try {
  await page.goto(url)
  await ready(page)
  await click(page, 300, 52)
  await click(page, 560, 328)
  await expect.poll(() => pixelAt(page, 976, 730)).toEqual([0, 83, 219])
  const footer = await pixelAt(page, 620, 738)
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.mouse.click(930, 738)])
  await chooser.setFiles(archive)
  await expect.poll(() => pixelAt(page, 834, 738)).not.toEqual(footer)
  await click(page, 956, 738)
  await click(page, 550, 337)
  await focused(page)
  await page.keyboard.insertText('Экспедиция')
  await click(page, 930, 738)
  await expect
    .poll(() =>
      page.evaluate(() =>
        Object.keys(localStorage)
          .filter((key) => key.startsWith('arxhub.vault.v1.'))
          .some((key) => JSON.parse(localStorage.getItem(key)).name === 'Экспедиция'),
      ),
    )
    .toBe(true)
  await click(page, 920, 738)
  await click(page, 130, 206)
  await click(page, 170, 235)
  await page.setViewportSize({ width: 1174, height: 900 })
  await ready(page)
  await page.mouse.move(1, 1)
  await page.screenshot({ path: join(output, 'columns-desktop.png') })
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(() => pixelAt(page, 10, 550)).toEqual([40, 40, 40])
  await page.screenshot({ path: join(output, 'columns-dark.png') })
  await page.emulateMedia({ colorScheme: 'light' })
  assert.equal(await copyAt(page, 465, 244), 'Маршрут')
  assert.equal(await copyAt(page, 865, 244), 'Темп группы')

  const phone = await context.newPage()
  await phone.setViewportSize({ width: 390, height: 844 })
  await phone.goto(url)
  await ready(phone)
  await click(phone, 125, 280)
  await click(phone, 150, 328)
  await phone.mouse.move(1, 1)
  await phone.screenshot({ path: join(output, 'columns-phone.png') })
  assert.equal(await copyAt(phone, 71, 177), 'Маршрут')
  assert.equal(await copyAt(phone, 77, 358), 'Темп группы')
  await page.bringToFront()
  const drag = async (from, to) => {
    await page.mouse.move(from, 280)
    await page.mouse.down()
    await page.mouse.move(to, 280, { steps: 8 })
    await page.mouse.up()
    await ready(page)
  }
  assert.equal(await copyAt(page, 742, 244), 'Маршрут')
  await drag(770, 670)
  assert.equal(await copyAt(page, 742, 244), 'Темп группы')
  await page.keyboard.press('Control+z')
  await ready(page)
  assert.equal(await copyAt(page, 742, 244), 'Маршрут', 'one Undo restores both imported widths')
  await drag(770, 200)
  assert.equal(await copyAt(page, 419, 244), 'Маршрут', 'minimum width keeps the left column editable')
  assert.equal(await copyAt(page, 650, 244), 'Темп группы')
  await page.keyboard.press('Control+z')
  await ready(page)
  await drag(770, 670)
  await click(page, 1080, 20)
  await page.reload()
  await ready(page)
  await click(page, 130, 206)
  await click(page, 170, 235)
  await page.mouse.move(670, 280)
  await ready(page)
  await page.screenshot({ path: join(output, 'columns-resized.png') })
  assert.equal(await copyAt(page, 742, 244), 'Темп группы', 'saved divider position')

  assert.match(await copyAt(page, 495, 277), /сосновый бор/)
  await page.keyboard.insertText('Дневной маршрут')
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('Новая остановка')
  await ready(page)
  assert.equal(await copyAt(page, 495, 277), 'Дневной маршрут')
  assert.equal(await copyAt(page, 495, 317), 'Новая остановка')
  assert.equal(await copyAt(page, 865, 244), 'Темп группы')
  assert.deepEqual(errors, [])
  console.log(`SiYuan ZIP opened in Slint. Column headings share a line on desktop and stack in reading order on phone. ${output}`)
} catch (error) {
  for (const [i, p] of context.pages().entries()) await p.screenshot({ path: join(output, `failure-${i}.png`) })
  throw error
} finally {
  await browser.close()
}

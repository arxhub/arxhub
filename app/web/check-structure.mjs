import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir, mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { copyAt, focused, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', suppliedOutput] = process.argv.slice(2)
const output = suppliedOutput ?? await mkdtemp(join(tmpdir(), 'arx-structure-browser-'))
await mkdir(output, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, colorScheme: 'light' })
const errors = []
page.on('pageerror', (error) => errors.push(error.message))

async function click(x, y) {
  await page.mouse.click(x, y)
  await ready(page)
}

async function slash(query) {
  await page.keyboard.insertText('/' + query)
  await ready(page)
  await page.keyboard.press('Enter')
  await ready(page)
  await focused(page)
}

async function field(target = page) {
  await focused(target)
  await target.keyboard.press('Control+a')
  const result = await target.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }))
    return clipboardData.getData('text')
  })
  await target.keyboard.press('ArrowRight')
  return result
}

try {
  await page.goto(url)
  await ready(page)
  assert.equal(await copyAt(page, 420, 176), 'Распределим время на подготовку демо.')
  await slash('таб')
  await page.keyboard.insertText('A')
  await page.keyboard.press('Enter')
  await ready(page)
  assert.equal(await field(), '')
  await page.keyboard.insertText('A2')
  await page.keyboard.press('Tab')
  await ready(page)
  assert.equal(await field(), '')
  await page.keyboard.insertText('B')
  await page.keyboard.press('Shift+Tab')
  await ready(page)
  assert.equal(await field(), 'A')
  await page.keyboard.press('Tab')
  await ready(page)
  assert.equal(await field(), 'B')
  await page.keyboard.press('Control+Enter')
  await ready(page)
  assert.equal(await field(), '')
  await page.screenshot({ path: join(output, 'table.png') })

  await slash('список задач')
  await page.keyboard.insertText('Первая')
  await page.keyboard.press('Enter')
  await ready(page)
  assert.equal(await field(), '')
  await page.keyboard.insertText('Вторая')
  await page.keyboard.press('Tab')
  await ready(page)
  assert.equal(await field(), 'Вторая')
  await page.screenshot({ path: join(output, 'nested-task.png') })
  await page.keyboard.press('Shift+Tab')
  await ready(page)
  assert.equal(await field(), 'Вторая')
  await page.keyboard.press('Enter')
  await ready(page)
  assert.equal(await field(), '')
  await page.keyboard.press('Enter')
  await ready(page)
  assert.equal(await field(), '')
  await page.keyboard.insertText('После списка')
  await page.keyboard.press('Tab')
  await ready(page)
  if (await page.locator('input:focus').count()) {
    assert.notEqual(await field(), 'После списка', 'Tab in an ordinary paragraph advances focus')
  }
  await click(998, 20)
  const saved = () => page.evaluate(() => {
    const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? '{}')
    return saved.note ? JSON.parse(saved.note).doc.content : []
  })
  const text = block => block?.content?.map(node => node.text ?? '').join('')
  await expect.poll(async () => {
    const [table, tasks, after] = await saved()
    const cells = table?.content?.[0]?.content ?? []
    return [
      table?.type, cells[0]?.content?.map(text), cells[1]?.content?.map(text),
      tasks?.type, tasks?.content?.map(item => text(item.content?.[0])),
      text(after),
    ]
  }).toEqual(['table', ['A', 'A2'], ['B'], 'task_list', ['Первая', 'Вторая'], 'После списка'])
  await page.reload()
  await ready(page)
  assert.equal(text((await saved())[2]), 'После списка')
  assert.deepEqual(errors, [])
  await page.screenshot({ path: join(output, 'completed.png') })
  const mobile = await browser.newContext({locale: 'ru-RU',
    ...devices['Pixel 7'],
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 1,
    storageState: await page.context().storageState(),
  })
  const phone = await mobile.newPage()
  phone.on('pageerror', (error) => errors.push(error.message))
  await phone.goto(url)
  await ready(phone)
  await phone.touchscreen.tap(118, 136)
  await ready(phone)
  await phone.screenshot({ path: join(output, 'mobile.png') })
  await phone.touchscreen.tap(61, 96)
  assert.equal(await field(phone), 'A')
  await phone.touchscreen.tap(25, 232)
  await ready(phone)
  await phone.touchscreen.tap(270, 748)
  await expect.poll(() => phone.evaluate(() => {
    const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? '{}')
    return saved.note && JSON.parse(saved.note).doc.content[1].content[0].attrs.checked
  })).toBe(true)
  assert.deepEqual(errors, [])
  console.log(`Document structure: table Enter/Tab/Shift-Tab/Mod-Enter, task split/sink/lift/empty exit, ordinary Tab, Save/reload, mobile editable cell and task toggle (${output})`)
} catch (error) {
  await page.screenshot({ path: join(output, 'failure.png') })
  console.error(`Document structure screenshot: ${output}/failure.png`)
  throw error
} finally {
  await browser.close()
}

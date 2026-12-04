import { chromium, devices, expect } from '@playwright/test'
import { join } from 'node:path'
import { copyAt, focused, pixelAt, ready } from './check-controls.mjs'

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const evidence = process.argv[3]
const savedBlocks = page => page.evaluate(() => {
  const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? '{}')
  return saved.note ? JSON.parse(saved.note).doc.content : []
})
const text = block => block?.content?.map(node => node.text ?? '').join('')
const errors = []
const track = page => page.on('pageerror', error => errors.push(error.message))

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, permissions: ['clipboard-read', 'clipboard-write'] })
  track(page)
  await page.goto(url)
  await ready(page)
  await expect.poll(() => copyAt(page, 420, 193)).toBe('Распределим время на подготовку демо.')
  await page.keyboard.insertText('/заг')
  await page.keyboard.press('Escape')
  await page.keyboard.insertText(' буквально')
  await page.keyboard.press('Control+s')
  await expect.poll(async () => text((await savedBlocks(page))[0])).toBe('/заг буквально')

  await expect.poll(() => copyAt(page, 420, 193)).toBe('/заг буквально')
  await page.keyboard.insertText('/таб')
  await ready(page)
  if (evidence) await page.screenshot({path: join(evidence, 'slash-desktop.png')})
  await page.keyboard.press('Tab')
  await ready(page)
  await focused(page)
  await page.keyboard.press('Control+z')
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('X')
  await page.keyboard.press('Control+s')
  await expect.poll(async () => text((await savedBlocks(page))[0])).toBe('/табX')
  await expect.poll(() => copyAt(page, 420, 193)).toBe('/табX')
  await page.keyboard.insertText('/таб')
  await ready(page)
  await page.keyboard.press('Tab')
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('Первая')
  await page.keyboard.press('Tab')
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('Вторая')
  await page.keyboard.press('Shift+Tab')
  await page.keyboard.insertText('Замена')
  for (let i = 0; i < 4; i++) await page.keyboard.press('Tab')
  await page.keyboard.insertText('Новая строка')
  await page.keyboard.press('Control+Enter', { delay: 75 })
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('После таблицы')
  await page.keyboard.press('Control+s')
  await expect.poll(async () => {
    const [table, after, embed] = await savedBlocks(page)
    return [table?.type, ...(table?.content?.[0]?.content ?? []).map(cell => text(cell.content?.[0])), text(table?.content?.[2]?.content?.[0]?.content?.[0]), text(after), embed?.type]
  }).toEqual(['table', 'Замена', 'Вторая', 'Новая строка', 'После таблицы', 'spreadsheet_embed'])
  await page.reload()
  await ready(page)
  await expect.poll(async () => text((await savedBlocks(page))[1])).toBe('После таблицы')
  console.log('Desktop / Escape keeps literal text, /таб inserts a native table, typing starts in its first cell, Tab reaches the second, Ctrl+Enter continues below, Save/reload passed')

  const english = await browser.newPage({locale: 'en-US', colorScheme: 'dark', viewport: {width:1060, height:740}})
  track(english)
  await english.goto(url)
  await ready(english)
  await copyAt(english, 420, 193)
  await english.keyboard.insertText('/xyz')
  await english.keyboard.press('Tab')
  await english.keyboard.press('Shift+Tab')
  await english.keyboard.insertText('x')
  await english.keyboard.press('Control+s')
  await expect.poll(async () => text((await savedBlocks(english))[0])).toBe('/xyz\tx')
  await copyAt(english, 420, 193)
  await english.keyboard.insertText('/tab')
  await ready(english)
  if (evidence) await english.screenshot({path: join(evidence, 'slash-en-dark.png')})
  await english.keyboard.press('Tab')
  await english.keyboard.insertText('First')
  await english.keyboard.press('Tab')
  await english.keyboard.insertText('Second')
  await english.keyboard.press('Shift+Tab')
  await english.keyboard.insertText('Replaced')
  await english.keyboard.press('Control+s')
  await expect.poll(async () => (await savedBlocks(english))[0]?.content?.[0]?.content?.map(cell => text(cell.content[0]))).toEqual(['Replaced', 'Second'])
  await english.close()

  const fast = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, permissions: ['clipboard-read', 'clipboard-write'] })
  track(fast)
  await fast.goto(url)
  await ready(fast)
  await copyAt(fast, 420, 193)
  await fast.keyboard.insertText('/заг')
  await fast.keyboard.press('Enter')
  await fast.keyboard.type('XYZ')
  await fast.keyboard.press('Control+s')
  await expect.poll(async () => (await savedBlocks(fast)).slice(0, 1).map(b => [b.type, text(b)])).toEqual([['heading', 'XYZ']])
  await expect.poll(() => copyAt(fast, 418, 127)).toBe('XYZ')
  await fast.keyboard.insertText('План запуска')
  await fast.keyboard.press('Enter')
  await ready(fast)
  await fast.keyboard.insertText('Готовим первую версию приложения.')
  for (const [level, title] of [[2, 'Что проверяем'], [3, 'Редактор заметок']]) {
    await fast.keyboard.press('Enter')
    await ready(fast)
    await fast.keyboard.insertText('/заг')
    await ready(fast)
    for (let i = 1; i < level; i++) await fast.keyboard.press('ArrowDown')
    await fast.keyboard.press('Tab')
    await ready(fast)
    await focused(fast)
    await fast.keyboard.insertText(title)
  }
  await fast.keyboard.press('Enter')
  await ready(fast)
  await fast.keyboard.insertText('Проверить ввод текста и отмену.')
  await fast.keyboard.press('Control+s')
  const outline = () => savedBlocks(fast).then(blocks => blocks.slice(0, 5).map(b => [b.type, b.attrs?.level ?? null, text(b)]))
  const expected = [
    ['heading', 1, 'План запуска'],
    ['paragraph', null, 'Готовим первую версию приложения.'],
    ['heading', 2, 'Что проверяем'],
    ['heading', 3, 'Редактор заметок'],
    ['paragraph', null, 'Проверить ввод текста и отмену.'],
  ]
  await expect.poll(outline).toEqual(expected)
  await fast.mouse.move(10, 710)
  await fast.reload()
  await ready(fast)
  await expect.poll(outline).toEqual(expected)
  if (evidence) await fast.screenshot({path: join(evidence, 'compose-headings.png')})
  const handle = { x: 297, y: 117, width: 32, height: 32 }
  const resting = await fast.screenshot({clip: handle})
  await fast.mouse.move(406, 136)
  await ready(fast)
  expect((await fast.screenshot({clip: handle})).equals(resting)).toBe(false)
  async function expectGripOnFirstLine() {
    for (const y of [133, 138, 143]) {
      for (const x of [309, 315]) expect((await pixelAt(fast, x, y))[0]).toBeLessThan(160)
      expect((await pixelAt(fast, 312, y))[0]).toBeGreaterThan(220)
    }
  }
  if (evidence) await fast.screenshot({path: join(evidence, 'compose-hover.png')})
  await expectGripOnFirstLine()
  await fast.mouse.move(10, 710)
  await ready(fast)
  expect((await fast.screenshot({clip: handle})).equals(resting)).toBe(true)
  if (evidence) {
    const reader = await browser.newPage({locale: 'ru-RU',
      ...devices['Pixel 7'], viewport: { width: 390, height: 844 }, deviceScaleFactor: 1,
      storageState: await fast.context().storageState(),
    })
    await reader.goto(url)
    await ready(reader)
    await reader.touchscreen.tap(130, 76)
    await ready(reader)
    await reader.screenshot({path: join(evidence, 'compose-headings-phone.png')})
    await reader.touchscreen.tap(345, 414) // B2 of the embedded workbook
    await focused(reader)
    await reader.screenshot({path: join(evidence, 'compose-cell-phone.png')})
    await reader.close()
  }
  await fast.bringToFront()
  await expect.poll(() => copyAt(fast, 418, 127)).toBe('План запуска')
  const longHeading = 'План запуска приложения с очень длинным заголовком для проверки переноса слов на следующую строку'
  await fast.keyboard.insertText(longHeading)
  await ready(fast)
  await fast.keyboard.press('Control+s')
  await expect.poll(async () => text((await savedBlocks(fast))[0])).toBe(longHeading)
  await fast.reload()
  await ready(fast)
  await fast.mouse.move(414, 175) // Hover the second line of the saved heading.
  await ready(fast)
  await expectGripOnFirstLine()
  if (evidence) await fast.screenshot({path: join(evidence, 'compose-grip-wrap.png')})
  await fast.close()

  const phone = await browser.newPage({locale: 'ru-RU', ...devices['Pixel 7'], viewport: { width: 390, height: 844 } })
  track(phone)
  await phone.goto(url)
  await ready(phone)
  await phone.touchscreen.tap(130, 76) // Demo note in the vault tree
  await ready(phone)
  await expect.poll(() => pixelAt(phone, 28, 24)).toEqual([255, 255, 255]) // Resting paragraph shares the page surface.
  await phone.touchscreen.tap(75, 48)
  await focused(phone)
  await phone.touchscreen.tap(366, 740) // File menu
  await ready(phone)
  await phone.touchscreen.tap(125, 626) // Actions on the active paragraph
  await ready(phone)
  await phone.touchscreen.tap(125, 448) // Insert a block, first row of the block actions sheet
  await ready(phone)
  await phone.touchscreen.tap(125, 348) // H1 in the unfiltered sheet
  await ready(phone)
  await focused(phone)
  await phone.keyboard.insertText('Вставка через меню')
  await phone.touchscreen.tap(280, 747)
  await expect.poll(async () => (await savedBlocks(phone)).slice(0, 2).map(b => [b.type, text(b)])).toEqual([
    ['paragraph', 'Распределим время на подготовку демо.'], ['heading', 'Вставка через меню'],
  ])
  await ready(phone)
  await phone.touchscreen.tap(75, 48)
  await focused(phone)
  await phone.keyboard.press('Control+a')
  await phone.keyboard.insertText('/заг')
  await ready(phone)
  if (evidence) await phone.screenshot({path: join(evidence, 'slash-mobile.png')})
  await phone.touchscreen.tap(110, 812) // H3, the last of the three filtered levels
  await ready(phone)
  await focused(phone)
  await phone.keyboard.insertText('Мобильный заголовок')
  await phone.keyboard.press('End')
  await phone.keyboard.press('Enter', { delay: 75 })
  await ready(phone)
  await focused(phone)
  await phone.keyboard.insertText('Текст под заголовком')
  await phone.touchscreen.tap(280, 747)
  await expect.poll(async () => (await savedBlocks(phone)).slice(0, 2).map(b => [b.type, b.attrs?.level ?? null, text(b)])).toEqual([
    ['heading', 3, 'Мобильный заголовок'], ['paragraph', null, 'Текст под заголовком'],
  ])
  expect(errors).toEqual([])
  console.log('Phone block menu inserts after existing text, /заг converts the active paragraph, hardware Enter creates an ordinary paragraph, typing and Save passed')
} finally {
  await browser.close()
}

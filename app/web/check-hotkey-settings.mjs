import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { documents, focused, openSettings, ready, selectSettings } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4189/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const key = 'arxhub.device.hotkeys'
const snap = (page, name) => screenshots && page.screenshot({path: join(screenshots, name + '.png')})
const prefs = page => page.evaluate(key => JSON.parse(localStorage.getItem(key) || '{}'), key)
const find = 'document.find'
const next = 'document.next'
async function open(page, mobile = false) {
  await openSettings(page, mobile)
  await selectSettings(page, 'hotkeys', mobile)
}
async function query(page, name, mobile = false) {
  if (mobile) await page.touchscreen.tap(130, 104)
  else await page.mouse.click(455, 80)
  await focused(page)
  await page.keyboard.press('Control+a')
  await page.keyboard.insertText(name)
  await ready(page)
}
async function edit(page) {
  await page.mouse.click(440, 193)
  await ready(page)
}
const expectMap = (page, value) => expect.poll(() => prefs(page)).toEqual(value)

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, colorScheme: 'light' })
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  await page.goto(url)
  await ready(page)
  await open(page)
  await snap(page, 'settings-desktop')
  await page.mouse.click(918, 120)
  await ready(page)
  await snap(page, 'settings-layers')
  await page.mouse.click(410, 284) // Диапазон ячеек
  await ready(page)
  await query(page, 'Копировать')
  await edit(page)
  await page.mouse.click(368, 225) // Снять назначение
  await expectMap(page, {'cells.copy': null})
  await edit(page)
  await page.keyboard.press('F7')
  await ready(page)
  await page.keyboard.press('Enter')
  await expectMap(page, {'cells.copy': 'F7'})
  await edit(page)
  await snap(page, 'settings-assignment')
  await page.mouse.click(368, 225)
  await expectMap(page, {})
  await page.reload()
  await ready(page)
  await open(page)
  await query(page, 'Найти в заметке')
  await edit(page)
  await page.keyboard.press('F3')
  await ready(page)
  await snap(page, 'settings-conflict')
  // Candidate stays put until one of the visible buttons is chosen.
  await page.keyboard.press('Control+Alt+g')
  await expectMap(page, {})
  await page.mouse.click(434, 225) // Отмена
  await expectMap(page, {})
  await edit(page)
  await page.keyboard.press('Escape')
  await ready(page)
  await snap(page, 'settings-escape')
  await page.keyboard.press('Enter')
  await expectMap(page, {[find]: 'Escape'})
  await edit(page)
  await page.keyboard.press('F3')
  await ready(page)
  await page.mouse.click(350, 225) // Заменить
  await expectMap(page, {[find]: 'F3', [next]: null})
  await edit(page)
  await page.keyboard.press('Control+Alt+g')
  await ready(page)
  await page.keyboard.press('Enter')
  await expectMap(page, {[find]: 'Mod+Alt+G', [next]: null})

  await page.reload()
  await ready(page)
  await page.mouse.click(420, 193)
  await focused(page)
  await page.keyboard.press('Control+Alt+g')
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('подготовку')
  await page.keyboard.press('Enter')
  await ready(page)
  await expect.poll(() => page.evaluate(() => {
    const data = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', {clipboardData: data, bubbles: true, cancelable: true}))
    return data.getData('text')
  })).toBe('подготовку')

  await open(page)
  await query(page, 'Найти в заметке')
  await edit(page)
  await page.mouse.click(368, 225)
  await expectMap(page, {[next]: null})
  await query(page, 'Следующее совпадение')
  await edit(page)
  await page.mouse.click(368, 225)
  await expectMap(page, {})
  // A custom Enter in the menu layer must leave the capture form's buttons operable.
  await query(page, 'menu.choose')
  await edit(page)
  await page.keyboard.press('F10')
  await ready(page)
  await page.keyboard.press('Enter')
  await expectMap(page, {'menu.choose': 'F10'})
  await query(page, 'Найти в заметке')
  await edit(page)
  await page.keyboard.press('F7')
  await ready(page)
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await expectMap(page, {'menu.choose': 'F10'})
  await edit(page)
  await page.keyboard.press('F7')
  await ready(page)
  await page.keyboard.press('Enter')
  await expectMap(page, {'menu.choose': 'F10', [find]: 'F7'})
  await documents(page)
  assert.deepEqual(errors, [])

  const phone = await browser.newPage({locale: 'ru-RU', ...devices['Pixel 7'], viewport: {width: 320, height: 844}, deviceScaleFactor: 1, colorScheme: 'dark'})
  await phone.goto(url)
  await ready(phone)
  // Two shell types share the width of the phone's bottom bar.
  await phone.touchscreen.tap(240, 812)
  await ready(phone)
  await selectSettings(phone, 'hotkeys', true)
  await snap(phone, 'settings-mobile-dark')
  await query(phone, 'Найти в заметке', true)
  await phone.touchscreen.tap(130, 255)
  await ready(phone)
  await phone.keyboard.press('F3')
  await ready(phone)
  await snap(phone, 'conflict-mobile-dark')
  await phone.keyboard.press('Enter')
  await expectMap(phone, {[find]: 'F3', [next]: null})
  console.log('Settings verified in 1060px Chromium and 320px touch Chromium: capture, Escape, cancellation, per-layer assignment and removal, conflict replacement, reset and dispatch after reload.')
} finally {
  await browser.close()
}

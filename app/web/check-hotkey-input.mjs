import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { ready, focused } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/'] = process.argv.slice(2)
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const errors = []
const first = 'Вечерний маршрут'
const second = 'Другой блок'
const paragraph = (text) => ({ type: 'paragraph', content: [{ type: 'text', text }] })
const note = { version: 1, doc: { type: 'doc', content: [paragraph(first), { type: 'horizontal_rule' }, paragraph(second)] } }
const workbook = await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8')
const fixture = JSON.stringify({ note: JSON.stringify(note), workbook, sheets_enabled: true })
try {
  const context = await browser.newContext({locale: 'ru-RU', viewport: { width: 1060, height: 740 }, permissions: ['clipboard-read', 'clipboard-write'] })
  const page = await context.newPage()
  page.on('pageerror', (e) => errors.push(e.message))
  await page.addInitScript((seed) => {
    if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', seed)
    window.clipEvents = []
    for (const kind of ['copy', 'cut', 'paste'])
      window.addEventListener(
        kind,
        (e) => {
          if (e.isTrusted) window.clipEvents.push(kind)
        },
        true,
      )
  }, fixture)
  await page.goto(url)
  await ready(page)
  const read = () => page.evaluate(() => navigator.clipboard.readText())
  const write = (value) => page.evaluate((value) => navigator.clipboard.writeText(value), value)
  const saved = () =>
    page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[0].content?.[0]?.text ?? '')
  const save = async () => {
    await page.keyboard.press('Control+s')
    await ready(page)
  }
  const input = async () => {
    await page.mouse.click(418, 194)
    await ready(page)
    await focused(page)
  }
  const press = async (chord) => {
    await page.keyboard.press(chord)
    await ready(page)
  }
  await input()
  await press('Control+a')
  await press('Control+c')
  await expect.poll(read).toBe(first)
  await press('Control+x')
  await save()
  await expect.poll(saved).toBe('')
  await expect.poll(read).toBe(first)
  const replacement = 'Из системного буфера'
  await write(replacement)
  await input()
  await press('Control+v')
  await save()
  await expect.poll(saved).toBe(replacement)
  await input()
  await press('Control+a')
  await write('Проверка раскладки')
  const cdp = await context.newCDPSession(page)
  await page.keyboard.down('Control')
  for (const type of ['rawKeyDown', 'keyUp']) {
    await cdp.send('Input.dispatchKeyEvent', {
      type,
      code: 'KeyC',
      key: 'с',
      windowsVirtualKeyCode: 67,
      nativeVirtualKeyCode: 54,
      modifiers: 2,
    })
  }
  await page.keyboard.up('Control')
  await expect.poll(read).toBe(replacement)
  // The trusted non-Latin copy already proved the entire target selection.
  await cdp.send('Input.imeSetComposition', { text: 'ж', selectionStart: 1, selectionEnd: 1 })
  await cdp.send('Input.insertText', { text: 'ж' })
  await save()
  await expect.poll(saved).toBe('ж')
  assert.deepEqual(errors, [])
  const events = await page.evaluate(() => window.clipEvents)
  assert.ok(
    ['copy', 'cut', 'paste'].every((k) => events.includes(k)),
    'real browser clipboard events ' + events.join(','),
  )
  // Pause a real clipboard read between activation and delivery, then change blocks.
  await page.evaluate(() => localStorage.setItem('arxhub.device.hotkeys', JSON.stringify({ 'text.paste': 'Alt+V' })))
  await page.reload()
  await ready(page)
  await input()
  await write('Clipboard for the old field')
  await page.evaluate(() => {
    const read = navigator.clipboard.read.bind(navigator.clipboard)
    Object.defineProperty(navigator.clipboard, 'read', {
      value: async () => {
        const items = await read()
        await new Promise((resolve) => (window.releaseClipboard = resolve))
        return items
      },
    })
  })
  await press('Alt+v')
  await expect.poll(() => page.evaluate(() => typeof window.releaseClipboard)).toBe('function')
  await page.mouse.click(418, 278)
  await ready(page)
  await focused(page)
  await press('Control+a')
  await press('Control+c')
  await expect.poll(read).toBe(second)
  await page.evaluate(() => window.releaseClipboard())
  await ready(page)
  await save()
  await expect.poll(saved).toBe('ж')
  const tail = await page.evaluate(
    () => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content.at(-1).content[0].text,
  )
  assert.equal(tail, second)
  // Observe app capture before the Slint text-input listener sees the same event.
  await page.evaluate(() => {
    window.passedKeys = []
    window.addEventListener('keydown', (e) => window.passedKeys.push([e.code, e.getModifierState('AltGraph'), e.isComposing, e.repeat]), true)
    const emit = (init) =>
      document.activeElement.dispatchEvent(
        new KeyboardEvent('keydown', { code: 'KeyF', key: 'f', ctrlKey: true, bubbles: true, cancelable: true, ...init }),
      )
    emit({ modifierAltGraph: true })
    emit({ isComposing: true })
    emit({ keyCode: 229 })
    emit({ key: 'Dead' })
    emit({ repeat: true })
  })
  const passed = await page.evaluate(() => window.passedKeys)
  assert.deepEqual(passed, [
    ['KeyF', true, false, false],
    ['KeyF', false, true, false],
    ['KeyF', false, false, false],
    ['KeyF', false, false, false],
  ])
  // Cmd dispatch can be verified in a Chromium profile with Apple key conventions.
  const mac = await browser.newContext({locale: 'ru-RU', viewport: { width: 1060, height: 740 } })
  const macPage = await mac.newPage()
  await macPage.addInitScript((seed) => {
    Object.defineProperty(navigator, 'platform', { get: () => 'MacIntel' })
    if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', seed)
    localStorage.setItem('arxhub.device.hotkeys', JSON.stringify({ 'app.save': 'Mod+F2' }))
  }, fixture)
  await macPage.goto(url)
  await ready(macPage)
  await macPage.mouse.click(418, 194)
  await ready(macPage)
  await focused(macPage)
  await macPage.keyboard.press('Meta+a')
  await macPage.keyboard.insertText('Edited on Mac profile')
  const macSaved = () =>
    macPage.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[0].content[0].text)
  await macPage.keyboard.press('Control+F2')
  await ready(macPage)
  assert.equal(await macSaved(), first)
  await macPage.keyboard.press('Meta+F2')
  await expect.poll(macSaved).toBe('Edited on Mac profile')
  await mac.close()
  console.log(
    'Chromium Clipboard API: trusted copy/cut/paste, physical KeyC under Cyrillic, committed IME, guarded asynchronous paste, AltGraph, composition, repeat and Cmd-only Mac profile passed',
  )
} finally {
  await browser.close()
}

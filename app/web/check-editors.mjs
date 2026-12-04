import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir, mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { copyAt, focused, ready } from './check-controls.mjs'

const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const output = process.argv[3] ?? await mkdtemp(join(tmpdir(), 'arx-editor-browser-'))
await mkdir(output, { recursive: true })

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const errors = []
const desktop = await browser.newContext({locale: 'ru-RU', viewport: { width: 1440, height: 900 }, colorScheme: 'light' })
const page = await desktop.newPage()
const track = (page) => page.on('pageerror', (error) => errors.push(error.message))
const screenshot = (page, name) => page.screenshot({ path: join(output, name + '.png') })
const vaultName = 'Редакторы QA'
const fileName = 'Идея.md'
const original = '# План\n\nНабросок с **выделением** 🙂'
const editedLine = '# Идея'
const edited = editedLine + original.slice(original.indexOf('\n'))
const headingArea = { x: 345, y: 102, width: 390, height: 34 }
const visualHeading = () => page.screenshot({ clip: headingArea })

const vault = (page) => page.evaluate((name) => Object.keys(localStorage)
  .filter(key => key.startsWith('arxhub.vault.v1.'))
  .map(key => JSON.parse(localStorage.getItem(key)))
  .find(record => record.name === name), vaultName)

async function click(x, y) {
  await page.mouse.click(x, y)
  await ready(page)
}

async function submitName(name) {
  await click(640, 345)
  await focused(page)
  await page.keyboard.insertText(name)
  await click(948, 623)
}

async function openSource() {
  await click(1205, 52)
}

let active = page
try {
  track(page)
  await page.goto(url)
  await ready(page)
  await click(300, 52)  // Vault actions
  await click(550, 363) // Create vault
  await submitName(vaultName)
  await expect.poll(async () => (await vault(page))?.name).toBe(vaultName)

  await click(300, 171) // Actions on the new vault root
  await click(550, 457) // Create file in that vault
  await submitName(fileName)
  await openSource()
  assert.equal(await copyAt(page, 390, 125), '')
  const [heading, , paragraph] = original.split('\n')
  await page.keyboard.insertText(heading)
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  await page.keyboard.insertText(paragraph)
  assert.equal(await copyAt(page, 390, 125), original)

  await page.keyboard.press('Tab')
  await ready(page)
  assert.equal(await copyAt(page, 390, 125), original.split('\n').map(line => '\t' + line).join('\n'))
  await page.keyboard.press('Shift+Tab')
  await ready(page)
  assert.equal(await copyAt(page, 390, 125), original)

  await click(1280, 52) // Visual
  assert.equal(await copyAt(page, 410, 123), '# План')
  await page.keyboard.insertText(editedLine)
  await click(730, 300) // Leaving the active line folds its Markdown syntax
  const foldedOnBlur = await visualHeading()
  await openSource()
  assert.equal(await copyAt(page, 390, 125), edited)
  await page.keyboard.press('Control+z') // The source field shares the file's visual edit history.
  await ready(page)
  assert.equal(await copyAt(page, 390, 125), original)
  await page.keyboard.press('Control+y')
  await ready(page)
  assert.equal(await copyAt(page, 390, 125), edited)
  await click(1340, 52) // Undo this file's visual edit
  assert.equal(await copyAt(page, 390, 125), original)
  await click(1300, 52) // Redo
  assert.equal(await copyAt(page, 390, 125), edited)
  await click(750, 123) // Clear the clipboard assertion's selection before the screenshot
  await screenshot(page, 'editor-source')
  await click(1280, 52) // Fresh Visual mode, with no active source line
  assert.ok((await visualHeading()).equals(foldedOnBlur), 'Leaving a visual line should fold it again')
  await screenshot(page, 'editor-visual')

  const before = (await vault(page)).replica
  await click(1365, 20) // Save all
  await expect.poll(async () => (await vault(page)).replica).not.toBe(before)
  await page.reload()
  await ready(page)
  await click(172, 199) // Reopen the file from its vault
  await openSource()
  assert.equal(await copyAt(page, 390, 125), edited)

  await click(154, 123) // Open the existing .arx note
  assert.equal(await copyAt(page, 604, 186), 'Распределим время на подготовку демо.')
  await click(520, 185)
  await screenshot(page, 'editor-note-menu')
  await click(570, 219) // Вставить блок…
  await page.keyboard.press('ArrowDown') // Code is the second template.
  await page.keyboard.press('Enter')
  assert.equal(await copyAt(page, 584, 228), '')
  const code = ['fn demo() {', '    return;', '}']
  for (const [index, line] of code.entries()) {
    if (index > 0) await page.keyboard.press('Enter')
    await page.keyboard.insertText(line)
  }
  assert.equal(await copyAt(page, 584, 228), code.join('\n'))
  await click(1340, 52) // Undo last code edit without removing the block
  assert.equal(await copyAt(page, 584, 228), 'fn demo() {\n    return;\n')
  await click(1300, 52)
  assert.equal(await copyAt(page, 584, 228), code.join('\n'))
  await page.keyboard.press('ArrowRight')
  await screenshot(page, 'editor-block')

  await click(1365, 20)
  const savedNote = () => page.evaluate(() => {
    const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? '{}')
    return saved.note ? JSON.parse(saved.note).doc.content : []
  })
  await expect.poll(async () => (await savedNote()).find(block => block.type === 'code_block')?.content[0].text)
    .toBe(code.join('\n'))
  assert.ok((await savedNote()).some(block => block.type === 'spreadsheet_embed'))

  const phone = await browser.newContext({locale: 'ru-RU',
    ...devices['Pixel 7'],
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 1,
    colorScheme: 'light',
    storageState: await desktop.storageState(),
  })
  const mobile = active = await phone.newPage()
  track(mobile)
  await mobile.goto(url)
  await ready(mobile)
  await mobile.touchscreen.tap(118, 280) // Open the same Markdown file
  await ready(mobile)
  const lowerScreen = { x: 60, y: 705, width: 270, height: 100 }
  const mobileCanvas = () => mobile.screenshot({ clip: lowerScreen })
  const beforeMenu = await mobileCanvas()
  await mobile.touchscreen.tap(364, 28) // Markdown mode menu
  await ready(mobile)
  await screenshot(mobile, 'editor-mobile-modes')
  assert.ok(!(await mobileCanvas()).equals(beforeMenu), 'Phone mode sheet should open above the editor')
  await mobile.keyboard.press('Escape') // Browser equivalent of Back
  await ready(mobile)
  assert.ok((await mobileCanvas()).equals(beforeMenu), 'Back should dismiss the mode sheet')
  await mobile.touchscreen.tap(364, 28)
  await ready(mobile)
  await mobile.touchscreen.tap(132, 753) // Source
  await mobile.touchscreen.tap(85, 100)
  await focused(mobile)
  await mobile.keyboard.press('Control+a')
  const persisted = await mobile.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }))
    return clipboardData.getData('text')
  })
  assert.equal(persisted, edited)
  active = page
  await click(300, 179) // Actions on the same vault root
  await click(550, 457)
  await submitName('Журнал.txt')
  assert.equal(await copyAt(page, 390, 125), '')
  await page.keyboard.insertText('Замер через 30 минут.')
  await click(154, 123) // Remount the text editor through its tab before undoing.
  await click(690, 60)
  assert.equal(await copyAt(page, 390, 125), 'Замер через 30 минут.')
  await page.keyboard.press('Control+z')
  await ready(page)
  assert.equal(await copyAt(page, 390, 125), '')
  await page.keyboard.press('Control+Shift+z')
  await ready(page)
  assert.equal(await copyAt(page, 390, 125), 'Замер через 30 минут.')
  assert.deepEqual(errors, [])
  console.log(`Editors: Markdown history across visual/source modes, text history after switching tabs, save/reopen, .arx block menu and multiline code, mobile persisted source (${output})`)
} catch (error) {
  await screenshot(active, 'failure')
  console.error(`Editor smoke screenshot: ${output}/failure.png`)
  throw error
} finally {
  await browser.close()
}

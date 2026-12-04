import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { copyAt, focused, pixelAt, ready, sheetsPreference, toggleSheetsSetting } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', lightScreenshot, darkScreenshot, errorScreenshot] = process.argv.slice(2)
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const viewport = { width: 1440, height: 900 }
const fixture = 'Распределим время на подготовку демо.'
const draft = `${fixture} Уточним сроки.`
const treeWorkbook = [120, 151]
const splitRight = [1380, 60]
const fullNoteParagraph = [644, 184]
const leftNoteParagraph = [440, 184]
const leftEmbeddedB2 = [760, 295]
const fullEmbeddedB2 = [1100, 295]
const leftSecondParagraph = [440, 418]
const fullWorkbookB2 = [610, 200]
const rightWorkbookB2 = [1035, 200]
const rightFormula = [1080, 101]
const rightTabClose = [1006, 60]
const undoNote = [805, 60]
const undoWorkbook = [1340, 60]
const saveAll = [1365, 20]
const cellValue = '4'

async function assertText(page, target, expected) {
  await expect.poll(() => copyAt(page, ...target), { message: `Editor at ${target.join(', ')}` }).toBe(expected)
}

async function assertActivePane(page, pane) {
  const focusedTab = [222, 247, 249]
  const canvas = [255, 255, 255]
  await expect.poll(async () => [await pixelAt(page, 448, 76), await pixelAt(page, 985, 76)]).toEqual(
    pane === 'note' ? [focusedTab, canvas] : [canvas, focusedTab],
  )
}

async function openSplit(page) {
  await page.mouse.click(...treeWorkbook)
  await ready(page)
  await page.mouse.click(...splitRight)
  await ready(page)
}

const saved = (page) => page.evaluate(() => {
  const workspace = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? 'null')
  if (!workspace) return null
  return [
    JSON.parse(workspace.note).doc.content[0].content[0].text,
    JSON.parse(workspace.workbook).sheets[0].sheet.cells.B2,
    workspace.sheets_enabled,
  ]
})

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport, colorScheme: 'light' })
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(url)
  await ready(page)
  await assertText(page, fullNoteParagraph, fixture)
  await focused(page)
  await page.keyboard.press('End')
  await page.keyboard.insertText(' Уточним сроки.')
  await assertText(page, fullNoteParagraph, draft)

  await page.mouse.click(...treeWorkbook)
  await ready(page)
  await assertText(page, fullWorkbookB2, '3')
  await page.mouse.click(...splitRight)
  await ready(page)
  await assertText(page, leftNoteParagraph, draft)
  await assertActivePane(page, 'note')
  await assertText(page, leftSecondParagraph, 'После проверки обновим план.')
  await assertText(page, rightWorkbookB2, '3')
  await assertActivePane(page, 'workbook')
  await page.keyboard.insertText(cellValue)
  await assertText(page, leftNoteParagraph, draft)
  await page.mouse.click(...rightFormula) // Focus the existing B2 formula directly, without selecting a grid cell.
  await ready(page)
  await assertActivePane(page, 'workbook')
  await page.keyboard.press('Control+z')
  await ready(page)
  await assertText(page, leftNoteParagraph, draft)
  await assertText(page, rightFormula, '3')
  await page.keyboard.press('Control+Shift+z')
  await ready(page)
  await assertText(page, leftNoteParagraph, draft)
  await assertText(page, rightFormula, cellValue)
  await page.keyboard.press('Control+z')
  await ready(page)
  await assertText(page, rightFormula, '3')
  await page.mouse.click(...rightWorkbookB2)
  await ready(page)
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
  await page.evaluate(() => navigator.clipboard.writeText('До копирования'))
  await page.keyboard.press('Control+c')
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText()), {
    message: 'A second click in B2 leaves its selected text available to the system clipboard',
  }).toBe('3')
  await focused(page)
  await page.keyboard.press('Control+y')
  await ready(page)
  await assertText(page, rightFormula, cellValue)
  await page.mouse.click(...rightWorkbookB2)
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('9')
  await assertText(page, rightFormula, '9')
  await page.keyboard.press('Control+z')
  await ready(page)
  await assertText(page, leftEmbeddedB2, cellValue)
  await assertActivePane(page, 'note')

  await page.mouse.click(...undoWorkbook)
  await ready(page)
  await assertText(page, leftNoteParagraph, draft)
  await assertText(page, rightWorkbookB2, '3')
  await assertText(page, leftEmbeddedB2, '3')
  await page.keyboard.insertText(cellValue)
  await assertText(page, rightWorkbookB2, cellValue)
  await page.mouse.click(...undoNote)
  await ready(page)
  await assertText(page, leftNoteParagraph, draft)
  await assertText(page, rightWorkbookB2, '3')
  await page.keyboard.insertText(cellValue)
  await page.mouse.click(...undoNote)
  await ready(page)
  await assertText(page, leftNoteParagraph, fixture)
  await page.keyboard.press('End')
  await page.keyboard.insertText(' Уточним сроки.')
  await assertText(page, leftNoteParagraph, draft)
  await assertText(page, leftEmbeddedB2, cellValue)
  assert.equal(await saved(page), null)
  // Reproduce a second window writing between open and save.
  await page.evaluate(() => localStorage.setItem('arxhub.slint-demo.v1', '{}'))
  const frameBorder = [231, 230, 226]
  await expect.poll(() => pixelAt(page, 600, 891)).toEqual(frameBorder)
  await page.mouse.click(...saveAll)
  await expect.poll(() => pixelAt(page, 600, 871)).toEqual(frameBorder)
  assert.equal(await page.evaluate(() => localStorage.getItem('arxhub.slint-demo.v1')), '{}')
  if (errorScreenshot) await page.screenshot({path: errorScreenshot})
  await assertText(page, leftNoteParagraph, draft)
  await page.keyboard.insertText('Правки после ошибки')
  await assertText(page, leftNoteParagraph, 'Правки после ошибки')
  await page.keyboard.insertText(draft)
  await expect.poll(() => pixelAt(page, 600, 871)).toEqual(frameBorder)
  await page.evaluate(() => localStorage.removeItem('arxhub.slint-demo.v1'))
  await page.mouse.click(...saveAll)
  await expect.poll(() => pixelAt(page, 600, 891)).toEqual(frameBorder)
  await expect.poll(() => saved(page)).toEqual([draft, cellValue, true])

  // Open the workbook from the tree while the note has focus in the left group.
  await page.mouse.click(...treeWorkbook)
  await ready(page)
  await assertText(page, leftNoteParagraph, draft)
  await assertText(page, rightWorkbookB2, cellValue)
  await page.mouse.click(...rightTabClose)
  await ready(page)
  await assertText(page, fullNoteParagraph, draft)
  await assertText(page, fullEmbeddedB2, cellValue)

  await page.reload()
  await ready(page)
  await assertText(page, fullNoteParagraph, draft)
  await assertText(page, fullEmbeddedB2, cellValue)
  await assertText(page, fullNoteParagraph, draft)
  await page.mouse.click(...treeWorkbook)
  await ready(page)
  await assertText(page, fullWorkbookB2, cellValue)

  await page.mouse.click(120, 115) // Create a draft that changing a preference must not save.
  await assertText(page, fullNoteParagraph, draft)
  await page.keyboard.insertText('Этот черновик не сохранён.')
  await assertText(page, fullNoteParagraph, 'Этот черновик не сохранён.')
  await toggleSheetsSetting(page)
  await expect.poll(() => sheetsPreference(page)).toBe('false')
  await assertText(page, fullNoteParagraph, 'Этот черновик не сохранён.')
  assert.deepEqual(await saved(page), [draft, cellValue, true])
  await page.reload()
  await ready(page)
  assert.equal(await sheetsPreference(page), 'false')
  await assertText(page, fullNoteParagraph, draft)
  await page.mouse.click(...treeWorkbook)
  assert.equal(await copyAt(page, ...fullWorkbookB2), null)
  await toggleSheetsSetting(page)
  await expect.poll(() => sheetsPreference(page)).toBe('true')
  await assertText(page, fullWorkbookB2, cellValue)
  await page.reload()
  await ready(page)
  assert.equal(await sheetsPreference(page), 'true')
  await page.mouse.click(...treeWorkbook)
  await assertText(page, fullWorkbookB2, cellValue)
  assert.deepEqual(await saved(page), [draft, cellValue, true])
  assert.deepEqual(errors, [])
  await page.close()

  for (const [colorScheme, screenshot] of [['light', lightScreenshot], ['dark', darkScreenshot]]) {
    if (!screenshot) continue
    const example = await browser.newPage({locale: 'ru-RU', viewport, colorScheme })
    await example.goto(url)
    await ready(example)
    await openSplit(example)
    await assertText(example, leftNoteParagraph, fixture)
    await assertText(example, leftEmbeddedB2, '3')
    await example.keyboard.insertText(cellValue)
    await assertText(example, rightWorkbookB2, cellValue)
    assert.equal(await saved(example), null)
    await example.mouse.click(220, 880)
    await ready(example)
    await example.mouse.move(0, 899)
    await example.screenshot({ path: screenshot })
    await example.close()
  }
  console.log('Slint desktop panels: formula focus, scoped keyboard Undo and both Redo chords, inline and standalone B2, note isolation, Save all/reopen and device Sheets preferences passed')
} finally {
  await browser.close()
}

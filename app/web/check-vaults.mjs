import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { focused, pixelAt, ready } from './check-controls.mjs'

const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const output = process.argv[3] ?? await mkdtemp(join(tmpdir(), 'arx-vault-browser-'))
await mkdir(output, { recursive: true })
const payload = 'arx synthetic browser test payload'

execFileSync('python3', ['-c', `
import json
from pathlib import Path
import sys
from zipfile import ZipFile, ZIP_DEFLATED

out, body = Path(sys.argv[1]), sys.argv[2]
root = "data-20261201000000/notebook-qa"
parent_id = "20260101010101-note001"
child_id = "20260101010101-note002"
def paragraph(id, text):
    return {"Type":"NodeParagraph", "ID":id,"Children":[{"Type":"NodeText","Data":text}]}
def document(id, title, children):
    return json.dumps({"Type":"NodeDocument","ID":id,"Properties":{"title":title},"Children":children}, ensure_ascii=False)
for group, title in [("alpha", "From Alpha"), ("beta", "From Beta")]:
    doc = document(parent_id, "Поездка", [
        paragraph("20260101010101-body001", title),
        {"Type":"NodeParagraph","ID":"20260101010101-link001","Children":[
            {"Type":"NodeTextMark","TextMarkType":"block-ref","TextMarkTextContent":"See child","TextMarkBlockRefID":"20260101010101-body002"},
            {"Type":"NodeText","Data":" · "},
            {"Type":"NodeTextMark","TextMarkType":"a","TextMarkTextContent":"Fixture attachment","TextMarkAHref":"assets/report.bin"}
        ]},
        {"Type":"NodeTable","ID":"20260101010101-table01","Children":[
            {"Type":"NodeTableRow","Children":[
                {"Type":"NodeTableCell","Children":[
                    {"Type":"NodeTextMark","TextMarkType":"block-ref","TextMarkTextContent":"Table child","TextMarkBlockRefID":"20260101010101-body002"}
                ]},
                {"Type":"NodeTableCell","Children":[
                    {"Type":"NodeTextMark","TextMarkType":"a","TextMarkTextContent":"Table attachment","TextMarkAHref":"assets/report.bin"}
                ]}
            ]}
        ]}
    ])
    child = document(child_id, "Приложение", [paragraph("20260101010101-body002", "Nested " + title)])
    with ZipFile(out / f"{group}.zip", "w", ZIP_DEFLATED) as archive:
        archive.writestr(f"{root}/.siyuan/conf.json", json.dumps({"name":"Блокнот"}))
        archive.writestr(f"{root}/{parent_id}.sy", doc)
        archive.writestr(f"{root}/{parent_id}/{child_id}.sy", child)
        archive.writestr("data-20261201000000/assets/report.bin", body)
`, output, payload])

const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const errors = []
const desktop = await browser.newContext({locale: 'ru-RU', viewport: { width: 1440, height: 900 }, colorScheme: 'light', acceptDownloads: true })
const page = await desktop.newPage()
const track = (page) => page.on('pageerror', (error) => errors.push(error.message))
const records = (page) => page.evaluate(() => Object.keys(localStorage)
  .filter(key => key.startsWith('arxhub.vault.v1.'))
  .sort()
  .map(key => JSON.parse(localStorage.getItem(key))))
const rowY = (index) => 95 + index * 28
const phoneRowY = (index) => 88 + index * 48
const snapshot = (page, name) => page.screenshot({ path: join(output, name + '.png') })
const resultHeading = { x: 487, y: 145, width: 160, height: 20 }

async function archiveDialog(path) {
  await page.mouse.click(300, 52)
  await ready(page)
  await page.mouse.click(560, 328)
  await expect.poll(() => pixelAt(page, 976, 730)).toEqual([0, 83, 219])
  const footer = await pixelAt(page, 620, 738)
  const open = page.waitForEvent('filechooser', { timeout: 5000 })
  await page.mouse.click(930, 738)
  await (await open).setFiles(join(output, path))
  // The secondary button appears once the ZIP preview has actually rendered.
  await expect.poll(() => pixelAt(page, 834, 738)).not.toEqual(footer)
  if (path === 'alpha.zip') await snapshot(page, 'import-preview')
  await page.mouse.click(956, 738)
  await ready(page)
}

async function newVault(path, name, existing) {
  await archiveDialog(path)
  await page.mouse.click(550, existing ? 400 : 337)
  await focused(page)
  await page.keyboard.insertText(name)
  await page.mouse.click(930, 738)
  await expect.poll(async () => (await records(page)).map(record => record.name)).toContain(name)
  await ready(page)
}

async function clipboard(page, line = 0) {
  await focused(page)
  // Adjacent paragraphs share a native input. Select only the first test row.
  await page.keyboard.press('Control+Home')
  if (line === 1) {
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Home')
  }
  await page.keyboard.press('Shift+End')
  return page.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }))
    return clipboardData.getData('text')
  })
}

async function desktopText(expected, x = 630, y = 188) {
  await page.mouse.click(x, y)
  await expect(clipboard(page)).resolves.toBe(expected)
}

async function openParentNotes(items, value) {
  for (const [index, record] of items.entries()) {
    const root = 3 + index * 5
    await page.mouse.click(130, rowY(root + 2)) // notebook folder
    await page.mouse.click(174, rowY(root + 4)) // parent note
    await desktopText(value(record))
  }
}

try {
  track(page)
  await page.goto(url)
  await ready(page)
  await newVault('alpha.zip', 'Хранилище Альфа', 0)
  const heading = await page.screenshot({ clip: resultHeading })
  await snapshot(page, 'import-result')
  await page.mouse.click(920, 738)
  await newVault('beta.zip', 'Хранилище Бета', 1)
  await page.mouse.click(920, 738)
  const before = await records(page)
  assert.equal(before.length, 2)
  for (const record of before) {
    const paths = Object.keys(record.assets)
    assert.equal(paths.length, 1)
    assert.match(paths[0], /^Siyuan\/assets\/[0-9a-f]{64}\/report\.bin\.arxlfs$/)
  }

  const alphaIndex = before.findIndex(record => record.name.endsWith('Альфа'))
  await archiveDialog('alpha.zip')
  await page.mouse.click(550, 314 + alphaIndex * 40)
  await page.mouse.click(930, 738)
  await expect.poll(async () => (await page.screenshot({ clip: resultHeading })).equals(heading)).toBe(true)
  assert.deepEqual(await records(page), before)
  await snapshot(page, 'repeat-import')
  await page.mouse.click(920, 738)

  const value = (record) => record.name.endsWith('Альфа') ? 'From Alpha' : 'From Beta'
  await openParentNotes(before, value)
  await snapshot(page, 'desktop-vaults')
  await page.mouse.click(550, 52) // first imported tab
  await desktopText(value(before[0]))
  await page.mouse.click(850, 52) // second imported tab
  await desktopText(value(before[1]))
  await page.mouse.click(1380, 52) // arrange the same-name notes side by side
  await desktopText(value(before[0]), 460, 223)
  await desktopText(value(before[1]), 995, 223)
  await snapshot(page, 'desktop-side-by-side')
  await desktopText(value(before[0]), 460, 223)
  const edited = `Edited ${value(before[0])}`
  await page.keyboard.insertText(edited)
  await desktopText(value(before[1]), 995, 223)
  await page.mouse.click(1365, 20) // Save all
  await expect.poll(async () => (await records(page))[0].replica).not.toBe(before[0].replica)
  assert.deepEqual((await records(page))[1], before[1])
  await page.reload()
  await ready(page)
  const current = (record) => record.name === before[0].name ? edited : value(record)
  await openParentNotes(before, current)

  await page.mouse.click(550, 52)
  await desktopText(current(before[0]))
  assert.equal(await clipboard(page, 1), 'See child · Fixture attachment')
  await page.mouse.click(850, 52) // Leave text editing and reopen the rendered paragraph.
  await page.mouse.click(550, 52)
  await ready(page)
  await page.mouse.click(571, 218) // imported block reference to the same vault's child note
  await ready(page)
  await snapshot(page, 'block-reference')
  await desktopText('Nested ' + value(before[0]))

  await page.mouse.click(550, 52)
  await ready(page)
  await snapshot(page, 'table-links')
  await page.mouse.click(561, 263) // imported block reference inside the first table cell
  await desktopText('Nested ' + value(before[0]))
  await page.mouse.click(550, 52)
  const tableDownload = page.waitForEvent('download')
  await page.mouse.click(674, 263) // attachment reference inside the second table cell
  const tableFile = await tableDownload
  assert.equal(tableFile.suggestedFilename(), 'report.bin')
  assert.equal(await readFile(await tableFile.path(), 'utf8'), payload)

  await page.mouse.click(146, rowY(6)) // folder named after parent note
  await page.mouse.click(168, rowY(7)) // child document
  await desktopText('Nested ' + value(before[0]))
  await snapshot(page, 'desktop-hierarchy')

  await page.mouse.click(118, rowY(4)) // Siyuan asset namespace
  await page.mouse.click(126, rowY(5)) // assets folder
  await page.mouse.click(149, rowY(6)) // digest folder
  const download = page.waitForEvent('download')
  await page.mouse.click(190, rowY(7))
  const saved = await download
  assert.equal(saved.suggestedFilename(), 'report.bin')
  assert.equal(await readFile(await saved.path(), 'utf8'), payload)

  const phone = await browser.newContext({locale: 'ru-RU',
    ...devices['Pixel 7'],
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 1,
    colorScheme: 'light',
    storageState: await desktop.storageState(),
  })
  const mobile = await phone.newPage()
  track(mobile)
  await mobile.goto(url)
  await ready(mobile)
  await mobile.touchscreen.tap(110, phoneRowY(0)) // collapse demo root
  await mobile.touchscreen.tap(125, phoneRowY(3)) // first local notebook
  await snapshot(mobile, 'mobile-tree')
  await mobile.touchscreen.tap(155, phoneRowY(5)) // same parent note on mobile
  await mobile.touchscreen.tap(95, 106)
  assert.equal(await clipboard(mobile), current(before[0]))
  await snapshot(mobile, 'mobile-note')
  await mobile.keyboard.press('ArrowRight') // Dismiss the selection toolbar before tapping the table.
  await ready(mobile)
  await mobile.touchscreen.tap(60, 174) // table block reference on touch
  await ready(mobile)
  await mobile.touchscreen.tap(95, 106)
  assert.equal(await clipboard(mobile), 'Nested ' + value(before[0]))
  await snapshot(mobile, 'mobile-table-reference')
  assert.deepEqual(errors, [])
  console.log(`Vaults: browser ZIP preview, two independent same-name panes, edit/save/reload without overwriting the adjacent paragraph, repeat import, nested note links inside and outside tables, verified attachments and mobile tree passed (${output})`)
} catch (error) {
  await snapshot(page, 'failure')
  throw error
} finally {
  await browser.close()
}

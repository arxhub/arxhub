import assert from 'node:assert/strict'
import { editImportedNote, editReferenceParagraph } from './edit.mjs'
import { execFileSync } from 'node:child_process'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { copyAt, focused, pixelAt, ready } from '../../../app/web/check-controls.mjs'

const require = createRequire(new URL('../../../app/web/package.json', import.meta.url))
const { chromium, expect } = require('@playwright/test')
const [url, output, detailsOutput, hoverOutput, darkOutput, dirtyOutput, phoneOutput] = process.argv.slice(2)
if (!url || !output) throw new Error('Usage: node capture.mjs <ArxHub Wasm URL> <output.png> [details.png] [tree-hover.png] [dark.png] [dirty.png] [phone.png]')
const temp = await mkdtemp(join(tmpdir(), 'arx-reference-'))
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
// Compare the ink in the three wrapped lines, ignoring the coloured link, selection and caret.
async function paragraphLines(page) {
  const clip = {x: 415, y: 170, width: 360, height: 90}
  const screenshot = await page.screenshot({clip})
  return page.evaluate(async bytes => {
    const image = await createImageBitmap(new Blob([Uint8Array.from(bytes)], {type:'image/png'}))
    const ctx = new OffscreenCanvas(image.width, image.height).getContext('2d')
    ctx.drawImage(image, 0, 0)
    const {data} = ctx.getImageData(0, 0, image.width, image.height)
    const lines = []
    let last = -10
    for (let y = 0; y < image.height; y++) {
      let ink = 0
      for (let x = 0; x < image.width; x++) {
        const i = 4 * (y * image.width + x)
        if (data[i] < 130 && Math.max(data[i], data[i+1], data[i+2]) - Math.min(data[i], data[i+1], data[i+2]) < 35) ink++
      }
      if (ink < 5) continue
      if (y - last > 3) lines.push({sum:0, ink:0})
      const line = lines.at(-1)
      line.sum += ink * y
      line.ink += ink
      last = y
    }
    return lines.map(line => Math.round(line.sum / line.ink))
  }, [...screenshot])
}

try {
  const zip = join(temp, 'reference.zip')
  execFileSync('python3', ['-m', 'zipfile', '-c', zip, 'data'], {cwd: fileURLToPath(new URL('.', import.meta.url))})
  const context = await browser.newContext({locale: 'ru-RU', viewport: {width: 1440, height: 900}, colorScheme: 'light', deviceScaleFactor: 1})
  const page = await context.newPage()
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.goto(url)
  await ready(page)
  await page.mouse.click(300, 52) // Vault actions
  await ready(page)
  // Chromium enables file chooser interception asynchronously when the listener is added.
  const chooser = page.waitForEvent('filechooser')
  await page.mouse.click(560, 328) // Import ZIP
  await expect.poll(() => pixelAt(page, 976, 730)).toEqual([0, 83, 219])
  const footer = await pixelAt(page, 620, 738)
  await page.mouse.click(930, 738)
  await (await chooser).setFiles(zip)
  await expect.poll(() => pixelAt(page, 834, 738)).not.toEqual(footer)
  await page.mouse.click(956, 738)
  await ready(page)
  await page.mouse.click(550, 337)
  await focused(page)
  await page.keyboard.insertText('Полевой архив')
  await page.mouse.click(930, 738)
  await expect.poll(() => page.evaluate(() => Object.keys(localStorage)
    .filter(key => key.startsWith('arxhub.vault.v1.'))
    .map(key => JSON.parse(localStorage.getItem(key)))
    .filter(vault => vault.name === 'Полевой архив').flatMap(vault => Object.keys(vault.assets)).join('')))
    .toMatch(/route-20261202090100-map0001\.png\.arxlfs$/)
  await page.mouse.click(920, 738)
  await ready(page)
  await page.mouse.click(130, 227) // Imported notebook
  await ready(page)
  await page.mouse.click(170, 255) // Маршрут вдоль реки
  await ready(page)
  await page.setViewportSize({width: 1174, height: 900})
  await ready(page)
  await page.mouse.move(10, 890)
  await expect.poll(() => pixelAt(page, 1160, 550)).toEqual([246, 246, 246])
  // The frame starts below the shared header surface.
  await expect.poll(() => pixelAt(page, 23, 16)).toEqual([0, 162, 199])
  for (const y of [16, 39]) await expect.poll(() => pixelAt(page, 39, y)).toEqual([246, 246, 246])
  for (const y of [40, 60]) {
    await expect.poll(() => pixelAt(page, 39, y)).toEqual([231, 230, 226])
  }
  for (const [x, y] of [[39, 40], [1133, 40], [1133, 891], [39, 891]]) {
    await expect.poll(() => pixelAt(page, x, y)).toEqual([231, 230, 226])
  }
  const reading = await paragraphLines(page)
  const capture = await page.screenshot()
  await writeFile(output, capture)
  if (phoneOutput) {
    const phone = await page.context().newPage()
    phone.on('pageerror', error => errors.push(error.message))
    await phone.setViewportSize({width:390,height:844})
    await phone.goto(url)
    await ready(phone)
    await phone.mouse.click(125,328) // Полевые записи under the imported vault
    await ready(phone)
    await phone.mouse.click(150,376) // Маршрут вдоль реки
    await ready(phone)
    await expect.poll(() => copyAt(phone,85,96)).toContain('В субботу')
    await phone.reload()
    await ready(phone)
    await phone.mouse.click(125,328)
    await ready(phone)
    await phone.mouse.click(150,376)
    await ready(phone)
    await phone.mouse.move(1,1)
    await phone.screenshot({path:phoneOutput})
    await phone.close()
    await page.bringToFront()
  }
  if (darkOutput) {
    await page.emulateMedia({colorScheme: 'dark'})
    await expect.poll(() => pixelAt(page, 10, 550)).toEqual([40, 40, 40])
    await expect.poll(() => pixelAt(page, 1160, 550)).toEqual([40, 40, 40])
    await page.screenshot({path: darkOutput})
    await page.emulateMedia({colorScheme: 'light'})
    await expect.poll(() => pixelAt(page, 10, 550)).toEqual([246, 246, 246])
  }
  const saveArea = {x: 1030, y: 8, width: 104, height: 24}
  const cleanAction = await page.screenshot({clip: saveArea})
  await page.mouse.click(460, 185)
  await focused(page)
  const editing = await paragraphLines(page)
  assert.equal(reading.length, 3)
  assert.equal(editing.length, 3)
  for (const [i, center] of reading.entries()) {
    assert.ok(Math.abs(center - editing[i]) <= 1, `Line ${i + 1} moved on focus: ${reading} → ${editing}`)
    if (i) assert.ok(Math.abs(center - reading[i - 1] - 24) <= 2, `Unexpected line spacing: ${reading}`)
  }
  const expectedDocument = await editReferenceParagraph(page)
  await page.mouse.move(10, 890)
  await expect.poll(async () => (await page.screenshot({clip: saveArea})).equals(cleanAction)).toBe(false)
  const tabDot = () => pixelAt(page, 473, 60)
  await expect.poll(tabDot).toEqual([8, 101, 121])
  assert.deepEqual(await pixelAt(page, 316, 60), [255, 255, 255])
  if (dirtyOutput) await page.screenshot({path: dirtyOutput})
  await page.mouse.click(1080, 20)
  await expect.poll(async () => (await page.screenshot({clip: saveArea})).equals(cleanAction)).toBe(true)
  await expect.poll(tabDot).toEqual([222, 247, 249])
  const menuRows = [61, 95, 179] // Header and both vault roots in the reference tree.
  async function expectMenuAt(activeY) {
    for (const y of menuRows) {
      await expect.poll(async () => (await pixelAt(page, 292, y))[0] < 175).toBe(y === activeY)
    }
  }
  await expectMenuAt(null)
  for (const y of menuRows) {
    await page.mouse.move(130, y)
    await expectMenuAt(y)
  }
  if (hoverOutput) await page.screenshot({path: hoverOutput})
  await page.mouse.move(292, 179)
  await expectMenuAt(179)
  await page.mouse.move(130, 255) // A file has no vault menu.
  await expectMenuAt(null)
  await page.mouse.click(1158, 60)
  await page.mouse.move(1, 1) // Read the tab strip without the hover tooltip.
  await page.mouse.move(10, 890)
  await expect.poll(() => pixelAt(page, 970, 550)).toEqual([246, 246, 246])
  for (const y of [40, 550, 891]) {
    await expect.poll(() => pixelAt(page, 909, y)).toEqual([231, 230, 226])
    await expect.poll(() => pixelAt(page, 1133, y)).toEqual([246, 246, 246])
  }
  if (detailsOutput) await page.screenshot({path: detailsOutput})
  const details = {x: 925, y: 89, width: 194, height: 66}
  const routePath = await page.screenshot({clip: details})
  await page.mouse.click(154, 115) // Switch to the sample note, keeping the inspector open
  await expect.poll(async () => (await page.screenshot({clip: details})).equals(routePath)).toBe(false)
  await page.mouse.click(170, 255)
  await expect.poll(async () => (await page.screenshot({clip: details})).equals(routePath)).toBe(true)
  await page.keyboard.press('Escape')
  await expect.poll(() => pixelAt(page, 970, 550)).toEqual([255, 255, 255])
  await page.mouse.click(68, 16)
  await expect.poll(() => pixelAt(page, 145, 550)).toEqual([255, 255, 255])
  await page.mouse.click(68, 16)
  await expect.poll(() => pixelAt(page, 145, 550)).toEqual([246, 246, 246])
  await expect.poll(() => copyAt(page, 460, 185)).toContain('В субботу идём от станции')
  await page.setViewportSize({width: 660, height: 740})
  await ready(page)
  await page.mouse.click(644, 60)
  await expect.poll(() => pixelAt(page, 395, 550)).toEqual([231, 230, 226]) // Expanded rail at a narrow desktop width.
  await expect.poll(() => pixelAt(page, 590, 695)).toEqual([246, 246, 246])
  await page.mouse.click(644, 60)
  await expect.poll(() => pixelAt(page, 590, 695)).toEqual([255, 255, 255])
  await page.setViewportSize({width: 1174, height: 900})
  await ready(page)
  await page.mouse.click(1158, 60)
  await page.mouse.move(1, 1) // Read the tab strip without the hover tooltip.
  await expect.poll(() => pixelAt(page, 909, 550)).toEqual([231, 230, 226])
  await expect.poll(() => pixelAt(page, 660, 76)).toEqual([255, 255, 255])
  await page.mouse.click(889, 60) // Split from the tab strip inside the contracted frame.
  await page.mouse.move(1, 1)
  await expect.poll(() => pixelAt(page, 660, 76)).toEqual([222, 247, 249])
  await expect.poll(() => pixelAt(page, 909, 550)).toEqual([231, 230, 226])
  await page.reload()
  await ready(page)
  try {
    await editImportedNote(page, expectedDocument, output.replace(/\.png$/i, '-language.png'))
    await page.mouse.click(456, 193)
    await focused(page)
    // The far end of the paragraph's top edge stays canvas-coloured while editing.
    const paragraphEdge = () => pixelAt(page, 1010, 177)
    await expect.poll(paragraphEdge).toEqual([255, 255, 255])
    await page.keyboard.press('Home')
    for (const _ of 'В ') await page.keyboard.press('ArrowRight')
    for (const _ of 'субботу') await page.keyboard.press('Shift+ArrowRight')
    await ready(page)
    const selected = await page.evaluate(() => {
      const data = new DataTransfer()
      document.activeElement.dispatchEvent(new ClipboardEvent('copy', {clipboardData: data, bubbles: true, cancelable: true}))
      return data.getData('text/plain')
    })
    assert.equal(selected, 'субботу')
    await expect.poll(paragraphEdge).toEqual([255, 255, 255])
    await page.screenshot({path: output.replace(/\.png$/i, '-selection.png')})
    await page.keyboard.press('ArrowLeft')
    await ready(page)
    // The river and trail inside the decoded map, after the two new blocks.
    await expect.poll(() => pixelAt(page, 460, 510)).toEqual([172, 212, 211])
    assert.deepEqual(await pixelAt(page, 580, 448), [39, 76, 73])
    await page.screenshot({path: output.replace(/\.png$/i, '') + '-edited.png'})
    // The short table ends at x=667; stretching fills the note column.
    const header = () => pixelAt(page, 972, 685)
    assert.deepEqual(await header(), [255, 255, 255])
    await page.mouse.click(383, 694)
    await ready(page)
    await page.mouse.click(472, 654) // Растянуть на всю ширину
    await expect.poll(header).toEqual([246, 246, 246])
    await page.mouse.click(1080, 20)
    await ready(page)
    await page.reload()
    await ready(page)
    await page.mouse.click(130, 235)
    await ready(page)
    await page.mouse.click(170, 263)
    await expect.poll(header).toEqual([246, 246, 246])
    await page.mouse.move(10,890)
    await page.screenshot({path: output.replace(/\.png$/i, '-wide.png')})

  } catch (error) {
    await page.screenshot({path: output.replace(/\.png$/i, '') + '-failure.png'})
    throw error
  }
  assert.deepEqual(errors, [])
  console.log('SiYuan note: paragraph and link, checked task, code language change and Undo, map and table survived close and reload')
} finally {
  await browser.close()
  await rm(temp, {recursive: true, force: true})
}

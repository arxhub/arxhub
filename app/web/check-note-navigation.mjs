import { chromium, devices, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { mkdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { focused, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, {recursive: true})
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const text = text => ({type: 'text', text})
const heading = (level, title) => ({type: 'heading', attrs: {level}, content: [text(title)]})
const paragraph = value => ({type: 'paragraph', content: [text(value)]})
const content = [
  heading(1, 'Полевой дневник'),
  paragraph('Утром маршрут начинается у старого моста.'),
  heading(2, 'Переход через реку'),
  paragraph('Запасной МАРШРУТ проходит через переправу.'),
  heading(2, 'Возвращение'),
  paragraph('Обратно идём через сосновый бор.'),
  {type: 'live_block'},
]
const fixture = {sheets_enabled: true, note: JSON.stringify({version: 1, doc: {type: 'doc', content}}),
  workbook: await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8')}
async function selected(page) {
  return page.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', {clipboardData, bubbles: true, cancelable: true}))
    return clipboardData.getData('text')
  })
}
async function snap(page, name) {
  if (screenshots) await page.screenshot({path: join(screenshots, name + '.png')})
}
try {
  for (const mobile of [false, true]) {
    const page = await browser.newPage(mobile ? {...devices['Pixel 7'], viewport: {width: 320, height: 844}, deviceScaleFactor: 1}
      : {viewport: {width: 1060, height: 740}, colorScheme: 'light'})
    const errors = []
    page.on('pageerror', e => errors.push(e.message))
    await page.addInitScript(seed => {
      if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1', JSON.stringify(seed))
    }, fixture)
    await page.goto(url)
    await ready(page)
    if (mobile) { await page.touchscreen.tap(130,136); await ready(page) }
    const click = async (x,y) => { if (mobile) await page.touchscreen.tap(x,y); else await page.mouse.click(x,y); await ready(page) }
    if (mobile) await click(80, 119)
    else await click(419, 151)
    await focused(page)
    await page.keyboard.press('Control+f')
    await ready(page)
    await focused(page)
    await page.keyboard.insertText('маршрут')
    await ready(page)
    await snap(page, mobile ? 'find-mobile' : 'find-desktop')
    if (!mobile && screenshots) {
      await page.emulateMedia({colorScheme:'dark'})
      await ready(page)
      await snap(page,'find-desktop-dark')
      await page.emulateMedia({colorScheme:'light'})
      await ready(page)
    }
    await page.keyboard.press('Enter')
    await ready(page)
    await expect.poll(() => selected(page)).toBe('маршрут')
    await page.keyboard.press('F3')
    await ready(page)
    await expect.poll(() => selected(page)).toBe('МАРШРУТ')
    await page.keyboard.press('Shift+F3')
    await ready(page)
    await expect.poll(() => selected(page)).toBe('маршрут')
    await page.keyboard.press('Control+f')
    await ready(page)
    await page.keyboard.press('Escape')
    await ready(page)
    await expect.poll(() => selected(page)).toBe('маршрут')
    if (!mobile) {
      await click(931,60)
      await snap(page,'outline-desktop')
      await page.keyboard.press('Escape')
      await ready(page)
      await click(420,408)
      await focused(page)
      await page.keyboard.insertText('сосновый')
      await ready(page)
      await snap(page,'live-picker')
      await page.keyboard.press('Enter')
      await ready(page)
      await click(424,445)
      await focused(page)
      await page.keyboard.press('End')
      await page.keyboard.insertText(' До заката.')
      await ready(page)
      await snap(page,'live-editing')
      await page.keyboard.press('Control+z')
      await ready(page)
      await page.keyboard.press('Control+a')
      await expect.poll(() => selected(page)).toBe('Обратно идём через сосновый бор.')
      await page.keyboard.press('Control+Shift+z')
      await ready(page)
      await click(990,20)
      await expect.poll(async () => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[5].content[0].text)).toBe('Обратно идём через сосновый бор. До заката.')
      assert.equal(await page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[6].attrs.block.length > 0), true)
      await click(430,176)
      await page.keyboard.press('Home')
      for (const _ of 'Утром') await page.keyboard.press('Shift+ArrowRight')
      await page.keyboard.press('Control+k')
      await ready(page)
      await page.keyboard.insertText('заметка#сосновый')
      await ready(page)
      await snap(page,'block-link-picker')
      await page.keyboard.press('Enter')
      await ready(page)
      await click(990,20)
      await expect.poll(async () => page.evaluate(() => JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[1].content[0].marks?.[0]?.attrs.href)).toMatch(/#object=.*&block=/)
      await click(931,60)
      await click(951,31)
      await snap(page,'backlinks-desktop')
      await page.reload()
      await ready(page)
      await click(420,445)
      await focused(page)
      await page.keyboard.press('Control+a')
      await expect.poll(() => selected(page)).toBe('Обратно идём через сосновый бор. До заката.')
    }
    if (mobile) {
      await click(116,27)
      await click(114,84)
      await snap(page,'outline-mobile')
      await click(137,40)
      await focused(page)
      await page.keyboard.press('Control+a')
      await page.keyboard.insertText('сосновый')
      await ready(page)
      await page.keyboard.press('Enter')
      await ready(page)
      await expect.poll(()=>selected(page)).toBe('сосновый')
    }
    assert.deepEqual(errors,[])
    await page.close()
  }
  const page = await browser.newPage({locale: 'ru-RU', viewport: {width:1060,height:740}})
  const sourceId='76fc5361-ac92-4ec1-9bf1-674e9e7a1925'
  const bookId='4224570a-5e51-46d4-bd1f-28d394e585de'
  const cell = (id, value) => ({type:'table_cell',attrs:{arxId:id},content:[{type:'paragraph',attrs:{arxId:id+'-text'},content:[text(value)]}]})
  const table = {type:'table',attrs:{arxId:'budget'},content:[
    {type:'table_row',content:[cell('name','Маршрут'),cell('cost','Стоимость')]},
    {type:'table_row',content:[cell('train','Поезд'),cell('price','900 ₽')]},
  ]}
  const live = {type:'live_block',attrs:{arxId:'budget-copy',object:sourceId,block:'budget'}}
  await page.addInitScript(seed=>{
    if (!localStorage.getItem('arxhub.slint-demo.v1')) localStorage.setItem('arxhub.slint-demo.v1',JSON.stringify(seed))
  },{...fixture,object_ids:[sourceId,bookId],note:JSON.stringify({version:1,doc:{type:'doc',content:[heading(1,'Смета поездки'),table,heading(2,'В плане маршрута'),live]}})})
  await page.goto(url)
  await ready(page)
  await snap(page,'live-table')
  await page.mouse.click(812,371)
  await ready(page)
  await focused(page)
  await page.keyboard.press('Control+a')
  await expect.poll(()=>selected(page)).toBe('900 ₽')
  await page.keyboard.insertText('1050 ₽')
  await ready(page)
  await focused(page)
  await page.keyboard.press('End')
  await page.keyboard.insertText(' с человека')
  await ready(page)
  await snap(page,'live-table-editing')
  await page.keyboard.press('Control+z')
  await ready(page)
  await page.keyboard.press('Control+a')
  await expect.poll(()=>selected(page)).toBe('1050 ₽')
  await page.mouse.click(990,20)
  await expect.poll(async()=>page.evaluate(()=>JSON.parse(JSON.parse(localStorage.getItem('arxhub.slint-demo.v1')).note).doc.content[1].content[1].content[1].content[0].content[0].text)).toBe('1050 ₽')
  await page.close()
  console.log('Local search, F3, Escape and outline on desktop and phone; block links, backlinks, live text and table edits, original Undo/Redo, save and reopen passed.')
} finally { await browser.close() }

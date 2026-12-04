import assert from 'node:assert/strict'
import { copyAt, focused, ready } from '../../../app/web/check-controls.mjs'

// Read through ArxCompose's rich block clipboard, including marks and block attributes.
async function copyDocument(page) {
  await page.mouse.move(1100, 192)
  await page.mouse.down()
  await page.mouse.move(700, 218, {steps: 8})
  await page.mouse.up()
  await ready(page)
  await page.keyboard.press('Control+a')
  const html = await page.evaluate(() => {
    const clipboardData = new DataTransfer()
    window.dispatchEvent(new ClipboardEvent('copy', {clipboardData, cancelable: true}))
    return clipboardData.getData('text/html')
  })
  const encoded = html.match(/data-arxcompose-v1="([^"]+)"/)?.[1]
  assert.ok(encoded, 'Expected a rich block selection in the clipboard')
  await page.keyboard.press('Escape')
  await ready(page)
  return JSON.parse(Buffer.from(encoded, 'base64').toString('utf8')).blocks
}

export async function editReferenceParagraph(page) {
  const original = await copyDocument(page)
  const intro = original.find(block => block.attrs?.arxId === '20261202090000-intro01')
  assert.ok(intro, 'Imported first paragraph')
  const link = intro.content.find(run => run.text === 'таблицей переходов')?.marks?.find(mark => mark.type === 'link')
  const table = original.find(block => block.type === 'blockquote').content.find(block => block.type === 'table')
  assert.equal(table.attrs.arxId, '20261202090000-times01')
  assert.equal(new URLSearchParams(link?.attrs?.href?.split('#')[1]).get('block'), table.attrs.arxId)
  assert.deepEqual(table.content.map(row => row.content.map(cell => cell.content[0].content[0].text)), [
    ['Участок', 'Пешком'], ['Станция — мост', '25 мин'], ['Мост — пристань', '15 мин'],
  ])
  const replacement = 'Перед выходом ознакомьтесь'
  const old = 'Перед выходом сверьтесь'
  const full = intro.content.map(node => node.text).join('')
  assert.ok(full.includes(old))
  assert.equal(await copyAt(page, 460, 193), full)
  await page.keyboard.press('ArrowLeft') // Collapse the selection to the start of the paragraph.
  for (let i = 0; i < full.indexOf(old); i++) await page.keyboard.press('ArrowRight')
  for (let i = 0; i < old.length; i++) await page.keyboard.press('Shift+ArrowRight')
  await page.keyboard.insertText(replacement)
  await ready(page)
  assert.equal(await copyAt(page, 460, 193), full.replace(old, replacement))
  const run = intro.content.find(n => n.text?.includes(old))
  run.text = run.text.replace(old, replacement)
  return original
}

export async function editImportedNote(page, expected, languageOutput) {
  async function click(x, y) {
    await page.mouse.click(x, y)
    await ready(page)
  }
  async function insert(text) {
    await focused(page)
    await page.keyboard.insertText(text)
    await ready(page)
  }
  async function key(name) {
    await page.keyboard.press(name)
    await ready(page)
  }
  async function openNote() {
    await click(130, 235) // Expand «Полевые записи».
    await click(170, 263) // Open «Маршрут вдоль реки».
  }
  await openNote()
  assert.equal(await copyAt(page, 460, 193), expected[0].content.map(n => n.text).join(''))
  await key('ArrowRight')
  await key('Enter')
  await insert('```rust')
  await key('Space')
  await insert('a != b')
  await key('End')
  await key('ArrowLeft')
  await key('ArrowLeft')
  await key('Shift+ArrowLeft')
  await key('Shift+ArrowLeft')
  await insert('==')
  assert.equal(await copyAt(page, 490, 294), 'a == b')
  await key('Control+z')
  assert.equal(await copyAt(page, 490, 294), 'a != b')
  async function languageMenu() {
    await click(383, 288)
    await key('ArrowDown') // Insert block…
    await key('ArrowDown') // Code language
    await key('Enter')
    await focused(page)
  }
  await languageMenu()
  await page.screenshot({path: languageOutput})
  await key('Control+a')
  await insert('json')
  await key('Escape')
  await languageMenu()
  await key('Control+a')
  await insert('python')
  await key('Enter')
  assert.equal(await copyAt(page, 490, 294), 'a != b')
  await key('ArrowRight')
  await key('Control+Enter')
  await insert('/задач')
  await key('Enter')
  const taskText = 'Взять карту'
  await insert(taskText)
  await click(411, 349) // Task checkbox.
  await click(1080, 20) // Save all.
  await click(613, 60) // Close the imported tab and return to the sample note.
  assert.equal(await copyAt(page, 600, 186), 'Распределим время на подготовку демо.')
  await page.reload()
  await ready(page)
  await openNote()
  const after = await copyDocument(page)
  assert.deepEqual(after.map(b => b.type), ['paragraph', 'code_block', 'task_list', ...expected.slice(1).map(b => b.type)])
  const code = after[1]
  assert.equal(code?.attrs?.language, 'python')
  assert.deepEqual(code.content.map(n => n.text), ['a != b'])
  const task = after[2].content[0]
  assert.equal(task?.attrs?.checked, true)
  assert.equal(task.content[0].content[0].text, taskText)
  assert.deepEqual(after.filter(b => !['task_list', 'code_block'].includes(b.type)), expected)
  await page.mouse.move(10, 890)
  await ready(page)
}

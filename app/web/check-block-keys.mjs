import { chromium, expect } from '@playwright/test'
import { copyAt, focused, ready } from './check-controls.mjs'

const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })

try {
  const page = await browser.newPage({locale: 'ru-RU',
    viewport: { width: 1060, height: 740 },
    permissions: ['clipboard-read', 'clipboard-write'],
  })
  await page.goto(url)
  await ready(page)
  const paragraph = [420, 176]
  await expect.poll(() => copyAt(page, ...paragraph)).toBe('Распределим время на подготовку демо.')
  await page.keyboard.insertText('а🙂б')
  await page.keyboard.press('End')
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('Enter', { delay: 75 })
  await ready(page)
  await focused(page)
  // Input without a keydown covers dictation and accessibility text entry.
  await page.keyboard.insertText('X')
  await page.keyboard.type('Q')
  await page.keyboard.press('Home')
  await page.keyboard.press('Backspace')
  await ready(page)
  await focused(page)
  await page.keyboard.insertText('Y')
  await page.evaluate(() => navigator.clipboard.writeText('T'))
  await page.keyboard.press('Control+v')
  await page.keyboard.press('End')
  await page.keyboard.press('Shift+ArrowLeft')
  await page.keyboard.press('Control+b')
  await ready(page)
  await page.keyboard.press('Control+i')
  await ready(page)
  await page.keyboard.press('End')
  await page.keyboard.press('Shift+Enter')
  await page.keyboard.insertText('Z')
  await page.mouse.click(998, 20) // Save all

  const contents = () => page.evaluate(() => {
    const saved = JSON.parse(localStorage.getItem('arxhub.slint-demo.v1') ?? '{}')
    const blocks = saved.note ? JSON.parse(saved.note).doc.content : []
    return {
      kinds: blocks.map(block => block.type),
      runs: blocks[0]?.content.map(node => [node.text, (node.marks ?? []).map(mark => mark.type).sort()]),
    }
  })
  await expect.poll(contents).toEqual({
    kinds: ['paragraph', 'spreadsheet_embed', 'paragraph'],
    runs: [['а🙂YTXQ', []], ['б', ['em', 'strong']], ['\nZ', []]],
  })
  await page.reload()
  await ready(page)
  await expect.poll(() => copyAt(page, ...paragraph)).toBe('а🙂YTXQб\nZ')
  console.log('Slint .arx keyboard: UTF-8 split and merge, direct input, typing and paste at restored carets, selected bold/italic, native soft break, and Save all/reopen passed')
} finally {
  await browser.close()
}

import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { copyAt, focused, ready } from './check-controls.mjs'

const url = process.argv[2] ?? 'http://127.0.0.1:4176/'
const useGpu = process.argv.includes('--gpu')
const browser = await chromium.launch(useGpu
  ? { channel: 'chromium', args: process.platform === 'linux' ? ['--enable-gpu', '--use-gl=angle', '--use-angle=gl'] : ['--enable-gpu'] }
  : { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
const data = { notes: Array.from({ length: 1200 }, (_, id) => ({ id, title: 'sample', active: true })), pad: '' }
data.pad = 'x'.repeat(102400 - JSON.stringify(data, null, 2).length)
const source = JSON.stringify(data, null, 2)
assert.equal(Buffer.byteLength(source), 102400)

async function measure(extension) {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1440, height: 900 }, colorScheme: 'light' })
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  const click = async (x, y) => { await page.mouse.click(x, y); await ready(page) }
  const submit = async name => {
    await click(640, 345)
    await focused(page)
    await page.keyboard.insertText(name)
    await click(948, 623)
  }
  try {
    await page.goto(url)
    await ready(page)
    await click(300, 52)
    await click(550, 363)
    await submit('Latency')
    await expect.poll(() => page.evaluate(() => Object.keys(localStorage)
      .filter(k => k.startsWith('arxhub.vault.v1.'))
      .some(k => JSON.parse(localStorage.getItem(k)).name === 'Latency'))).toBe(true)
    await click(300, 171)
    await click(550, 457)
    await submit('notes.' + extension)
    assert.equal(await copyAt(page, 390, 125), '')
    await page.evaluate(text => {
      const clipboardData = new DataTransfer()
      clipboardData.setData('text/plain', text)
      document.activeElement.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData }))
    }, source)
    assert.equal(await copyAt(page, 390, 125), source)
    await page.keyboard.press('Control+Home')
    await page.keyboard.press('ArrowRight')
    await ready(page)
    const renderer = await page.evaluate(() => {
      const gl = document.querySelector('canvas').getContext('webgl2')
      const draw = gl.drawArrays.bind(gl)
      let start
      gl.drawArrays = (...args) => {
        if (start !== undefined) {
          window.drawLatency = performance.now() - start
          start = undefined
        }
        return draw(...args)
      }
      window.armDraw = () => {
        window.drawLatency = undefined
        window.addEventListener('keydown', () => { start = performance.now() }, { capture: true, once: true })
      }
      const info = gl.getExtension('WEBGL_debug_renderer_info')
      return gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER)
    })
    if (extension === 'txt') console.log(renderer)
    async function timeEdits(label, key) {
      const times = []
      for (let i = 0; i < 21; i++) {
        await page.evaluate(() => window.armDraw())
        await page.keyboard.press(i % 2 === 0 ? key : 'Backspace')
        await page.waitForFunction(() => window.drawLatency !== undefined, undefined, { timeout: 15000 })
        if (i) times.push(await page.evaluate(() => window.drawLatency))
      }
      times.sort((a, b) => a - b)
      console.log(`${extension} · ${source.length} bytes · ${label} · keydown to first WebGL draw, 20 edits · median ${times[9].toFixed(1)} ms · p95 ${times[18].toFixed(1)} ms`)
    }
    await timeEdits('whitespace', 'Space')
    const spaced = '{ ' + source.slice(1)
    assert.equal(await copyAt(page, 390, 125), spaced)
    await page.keyboard.press('Control+Home')
    for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowDown')
    await page.keyboard.press('End')
    await page.keyboard.press('ArrowLeft')
    await page.keyboard.press('ArrowLeft')
    await ready(page)
    await timeEdits('string', 'x')
    const edited = spaced.replace('sample', 'samplex')
    assert.equal(await copyAt(page, 390, 125), edited)
    // Split and join at the other end. This also checks the caret after moving a cached suffix.
    await page.keyboard.press('Control+End')
    await page.keyboard.press('ArrowLeft')
    await page.keyboard.press('Enter')
    await page.keyboard.insertText('ёж🙂')
    assert.equal(await copyAt(page, 390, 125), edited.slice(0, -1) + '\nёж🙂}')
    await page.keyboard.press('Control+End')
    await page.keyboard.press('ArrowLeft')
    for (let i = 0; i < 4; i++) await page.keyboard.press('Backspace')
    assert.equal(await copyAt(page, 390, 125), edited)
    assert.deepEqual(errors, [])
  } finally { await page.close() }
}

try {
  await measure('txt')
  await measure('json')
} finally { await browser.close() }

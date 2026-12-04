import { chromium } from '@playwright/test'
import assert from 'node:assert/strict'
import { copyAt, focused, ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', scale = '1'] = process.argv.slice(2)
const args = ['--enable-gpu']
if (process.platform === 'linux') args.push('--use-gl=angle', '--use-angle=gl')
const browser = await chromium.launch({ channel: 'chromium', args })

function percentile(samples, ratio) {
  const sorted = [...samples].sort((a, b) => a - b)
  return Number(sorted[Math.ceil(sorted.length * ratio) - 1].toFixed(1))
}

try {
  const page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1440, height: 720 }, deviceScaleFactor: Number(scale) })
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.goto(url)
  await ready(page)
  const renderer = await page.evaluate(() => {
    const canvas = document.querySelector('canvas')
    const gl = canvas.getContext('webgl2')
    const info = gl.getExtension('WEBGL_debug_renderer_info')
    let draws = 0
    let startedAt
    let latency
    const drawArrays = gl.drawArrays.bind(gl)
    gl.drawArrays = (...args) => {
      draws++
      if (startedAt !== undefined && latency === undefined) latency = performance.now() - startedAt
      return drawArrays(...args)
    }

    window.armInput = (event) => {
      startedAt = latency = undefined
      window.addEventListener(event, () => { startedAt = performance.now() }, { once: true, capture: true })
    }
    window.readLatency = () => latency
    // Sample refresh opportunities and the ones in which the app submitted new WebGL content.
    window.sampleScroll = () => new Promise(resolve => {
      let start, previousPaint, position = 0, lastDraws = draws, painted = 0
      const paintGaps = []
      function frame(now) {
        if (start === undefined) start = now
        else if (draws !== lastDraws) {
          if (previousPaint !== undefined) paintGaps.push(now - previousPaint)
          previousPaint = now
          painted++
        }
        if (now - start >= 3000) return resolve({ ms: now - start, paintGaps, painted })
        lastDraws = draws
        // Same 96px scroll path and speed across builds, including when a frame is missed.
        const next = 96 - Math.abs(96 - ((now - start) % 800) * 0.24)
        const deltaY = next - position
        position = next
        canvas.dispatchEvent(new WheelEvent('wheel', { clientX: 1130, clientY: 440, deltaY, bubbles: true, cancelable: true }))
        requestAnimationFrame(frame)
      }
      requestAnimationFrame(frame)
    })
    return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER)
  })

  async function measureInput(event, action) {
    await page.evaluate((name) => window.armInput(name), event)
    await action()
    await page.waitForFunction(() => window.readLatency() !== undefined, undefined, { timeout: 3000 })
    return page.evaluate(() => window.readLatency())
  }

  const note = [120, 115], workbook = [120, 143], paragraph = [644, 176]
  const original = await copyAt(page, ...paragraph)
  assert.ok(original?.length)
  await page.keyboard.press('End')
  const typing = []
  for (let i = 0; i < 30; i++) {
    typing.push(await measureInput('beforeinput', () => page.keyboard.insertText('я')))
  }
  assert.equal(await copyAt(page, ...paragraph), original + 'я'.repeat(typing.length))

  const switching = []
  for (let i = 0; i < 25; i++) {
    const target = i % 2 ? note : workbook
    switching.push(await measureInput('pointerup', () => page.mouse.click(...target)))
  }
  await page.mouse.click(1380, 52)
  await ready(page)
  assert.equal(await copyAt(page, 1039, 192), '3')
  await focused(page)
  await page.mouse.move(1130, 440)
  const { ms, paintGaps, painted } = await page.evaluate(() => window.sampleScroll())
  assert.ok(paintGaps.length, 'Scrolling produced no successive WebGL frames')
  assert.deepEqual(errors, [])
  const drawnFps = painted * 1000 / ms
  const p95IntervalMs = percentile(paintGaps, 0.95)
  const typingP95 = percentile(typing, 0.95), tabSwitchP95 = percentile(switching, 0.95)
  console.log(JSON.stringify({
    renderer, devicePixelRatio: Number(scale),
    scroll: { drawnFps: +drawnFps.toFixed(1), p95IntervalMs, maxIntervalMs: +Math.max(...paintGaps).toFixed(1) },
    inputToFirstDrawMs: { typingP95, tabSwitchP95 },
  }))
  assert.ok(drawnFps >= 55 && p95IntervalMs < 20, 'Missed the 60 Hz desktop scroll budget')
  assert.ok(Math.max(typingP95, tabSwitchP95) < 30, 'Input waited too long for the first WebGL draw')
} finally {
  await browser.close()
}

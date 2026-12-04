import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { mkdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { ready } from './check-controls.mjs'

const [url = 'http://127.0.0.1:4176/', screenshots] = process.argv.slice(2)
if (screenshots) await mkdir(screenshots, { recursive: true })
const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] })
let page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 } })
const errors = []
page.on('pageerror', e => errors.push(e.message))
try {
  const rate = 8000, frames = 8 * rate
  const wav = Buffer.alloc(44 + 2 * frames)
  wav.write('RIFF'); wav.writeUInt32LE(wav.length - 8, 4); wav.write('WAVEfmt ', 8)
  wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22)
  wav.writeUInt32LE(rate, 24); wav.writeUInt32LE(rate * 2, 28); wav.writeUInt16LE(2, 32)
  wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(frames * 2, 40)
  for (let i = 0; i < frames; i++) wav.writeInt16LE(Math.round(6000 * Math.sin(2 * Math.PI * 440 * i / rate)), 44 + 2 * i)
  const hash = createHash('sha256').update(wav).digest('hex')
  const note = { version: 1, doc: { type: 'doc', content: [
    { type: 'audio_block', attrs: { path: 'attachments/' + hash, name: 'Проба звука.wav', caption: 'Сигнал 440 Гц' } },
    { type: 'paragraph', content: [{ type: 'text', text: 'Проверка записи' }] },
  ] } }
  const workbook = await readFile(new URL('../../editor/fixtures/План.arxs', import.meta.url), 'utf8')
  await page.addInitScript(({ note, workbook, hash, encoded }) => {
    localStorage.setItem('arxhub.slint-demo.v1', JSON.stringify({ note: JSON.stringify(note), workbook, sheets_enabled: true }))
    window.seed = caches.open('arxhub.local.assets.demo').then(cache => cache.put('/.arxhub-local-assets/' + hash,
      new Response(Uint8Array.from(atob(encoded), c => c.charCodeAt(0)), { headers: { 'Content-Type': 'audio/wav' } })))
    const start = AudioBufferSourceNode.prototype.start
    const stop = AudioScheduledSourceNode.prototype.stop
    window.mediaTest = { starts: [], stops: 0 }
    AudioBufferSourceNode.prototype.start = function (...args) {
      window.mediaTest.analyser = this.context.createAnalyser()
      this.connect(window.mediaTest.analyser)
      window.mediaTest.starts.push(args[1] ?? 0)
      return start.apply(this, args)
    }
    AudioScheduledSourceNode.prototype.stop = function (...args) {
      window.mediaTest.stops++
      return stop.apply(this, args)
    }
  }, { note, workbook, hash, encoded: wav.toString('base64') })
  await page.goto(url)
  await ready(page)
  await page.evaluate(() => window.seed)
  if (screenshots) await page.screenshot({path:join(screenshots,'media-ready.png')})
  await page.mouse.click(408,176)
  await expect.poll(() => page.evaluate(() => {
    const analyser = window.mediaTest.analyser
    if (!analyser) return 0
    const bins = new Uint8Array(analyser.frequencyBinCount)
    analyser.getByteFrequencyData(bins)
    return Math.max(...bins)
  })).toBeGreaterThan(30)
  if (screenshots) await page.screenshot({path:join(screenshots,'media-audio-browser.png')})
  await page.mouse.click(408,176)
  await expect.poll(() => page.evaluate(() => window.mediaTest.stops)).toBeGreaterThan(0)
  await page.mouse.click(665,209)
  await page.mouse.click(408,176)
  await expect.poll(() => page.evaluate(() => window.mediaTest.starts.at(-1))).toBeGreaterThan(2)
  await page.close()
  page = await browser.newPage({locale: 'ru-RU', viewport: { width: 1060, height: 740 } })
  page.on('pageerror', e => errors.push(e.message))
  const video = await readFile(new URL('../../plugins/media/fixtures/color-bars.webm', import.meta.url))
  const videoHash = createHash('sha256').update(video).digest('hex')
  await page.addInitScript(({ workbook, digest, encoded }) => {
    const note = { version: 1, doc: { type: 'doc', content: [
      { type: 'video_block', attrs: { path: 'attachments/' + digest, name: 'Проба камеры.webm', caption: 'Тестовый сигнал' } },
      { type: 'paragraph', content: [{ type: 'text', text: 'Проверка видео' }] },
    ] } }
    localStorage.setItem('arxhub.slint-demo.v1', JSON.stringify({note:JSON.stringify(note),workbook,sheets_enabled:true}))
    window.seed = caches.open('arxhub.local.assets.demo').then(cache => cache.put('/.arxhub-local-assets/' + digest,
      new Response(Uint8Array.from(atob(encoded), c=>c.charCodeAt(0)),{headers:{'Content-Type':'video/webm'}})))
    const draw = OffscreenCanvasRenderingContext2D.prototype.drawImage
    const revoke = URL.revokeObjectURL.bind(URL)
    window.videoTest = {frames:0, revoked:[]}
    OffscreenCanvasRenderingContext2D.prototype.drawImage=function(source,...args) {
      if(source instanceof HTMLVideoElement) {
        window.videoTest.frames++
        window.videoTest.decoder=source
        window.videoTest.url=source.src
        if(source.isConnected) throw new Error('decoder was inserted into the page')
      }
      return draw.call(this,source,...args)
    }
    URL.revokeObjectURL = (url) => { window.videoTest.revoked.push(url); revoke(url) }
  }, {workbook,digest:videoHash,encoded:video.toString('base64')})
  await page.goto(url)
  await ready(page)
  await page.evaluate(()=>window.seed)
  await page.mouse.click(408,176)
  await expect.poll(()=>page.evaluate(()=>window.videoTest.frames)).toBeGreaterThan(2)
  const shot=await page.screenshot()
  const colorPixels=await page.evaluate(async(encoded)=>{
    const bitmap=await createImageBitmap(new Blob([Uint8Array.from(atob(encoded),c=>c.charCodeAt(0))],{type:'image/png'}))
    const sample=new OffscreenCanvas(1060,740).getContext('2d')
    sample.drawImage(bitmap,0,0)
    const {data}=sample.getImageData(400,190,490,220)
    let colorful=0
    for(let i=0;i<data.length;i+=4) if(Math.max(data[i],data[i+1],data[i+2])-Math.min(data[i],data[i+1],data[i+2])>100) colorful++
    return colorful
  },shot.toString('base64'))
  assert.ok(colorPixels>15000,'decoded color bars must appear inside the Slint window')
  if(screenshots) await page.screenshot({path:join(screenshots,'media-video-browser.png')})
  await page.mouse.click(408,468)
  await expect.poll(()=>page.evaluate(()=>window.videoTest.decoder.paused)).toBe(true)
  await page.mouse.click(730,501)
  await expect.poll(()=>page.evaluate(()=>window.videoTest.decoder.currentTime)).toBeGreaterThan(1.3)
  await page.mouse.click(408,468)
  await expect.poll(()=>page.evaluate(()=>window.videoTest.decoder.paused)).toBe(false)
  await page.mouse.click(136,150)
  await expect.poll(()=>page.evaluate(()=>window.videoTest.revoked.includes(window.videoTest.url))).toBe(true)
  assert.ok(await page.evaluate(()=>window.videoTest.decoder.paused && !window.videoTest.decoder.isConnected && !document.querySelector('video')))
  assert.deepEqual(errors, [])
  console.log('Slint decoded vault audio/video, displayed real video frames and emitted audio, paused, sought, resumed and released the detached decoder on tab switch')
} catch(error) {
  console.error(errors)
  if (screenshots) await page.screenshot({path:join(screenshots,'media-failure.png')})
  throw error
} finally { await browser.close() }

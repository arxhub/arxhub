<script setup lang="ts">
import { MediaPanel, PdfPanel, PreviewUiKey } from '@arxhub/plugin-preview/ui'
import { provide } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { fixtureLogger, provideLocalDocuments } from './local-documents'

const props = defineProps<{ state: 'image' | 'audio' | 'pdf' | 'error' | 'loading' }>()
provideLocalDocuments()
const path = props.state === 'pdf' ? 'Памятка.pdf' : props.state === 'audio' ? 'Запись.wav' : 'Иллюстрация.png'
function image() {
  const canvas = document.createElement('canvas')
  canvas.width = 960
  canvas.height = 640
  const context = canvas.getContext('2d')
  if (!context) throw new Error('Canvas is unavailable')
  const gradient = context.createLinearGradient(0, 0, 960, 640)
  gradient.addColorStop(0, '#173d46')
  gradient.addColorStop(1, '#e9b965')
  context.fillStyle = gradient
  context.fillRect(0, 0, 960, 640)
  context.fillStyle = '#fff5e1'
  context.beginPath()
  context.arc(650, 215, 100, 0, Math.PI * 2)
  context.fill()
  context.fillStyle = '#1b555c'
  context.beginPath()
  context.moveTo(0, 640)
  context.lineTo(350, 240)
  context.lineTo(720, 640)
  context.fill()
  context.fillStyle = '#113b43'
  context.beginPath()
  context.moveTo(340, 640)
  context.lineTo(750, 320)
  context.lineTo(960, 640)
  context.fill()
  return canvas.toDataURL('image/png')
}
function audio() {
  const samples = 8000
  const bytes = new Uint8Array(44 + samples * 2)
  const view = new DataView(bytes.buffer)
  const text = (offset: number, value: string) =>
    [...value].forEach((char, i) => {
      view.setUint8(offset + i, char.charCodeAt(0))
    })
  text(0, 'RIFF')
  view.setUint32(4, bytes.length - 8, true)
  text(8, 'WAVEfmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, 8000, true)
  view.setUint32(28, 16000, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  text(36, 'data')
  view.setUint32(40, samples * 2, true)
  for (let i = 0; i < samples; i++) view.setInt16(44 + i * 2, Math.sin((i / 8000) * 440 * Math.PI * 2) * 4000, true)
  return bytes
}
function pdf() {
  const content = 'BT /F1 24 Tf 40 540 Td (ArxHub local PDF) Tj 0 -42 Td (Readable offline) Tj ET\n'
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 480 640] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    `<< /Length ${content.length} >>\nstream\n${content}endstream`,
  ]
  let value = '%PDF-1.4\n'
  const offsets = [0]
  objects.forEach((object, i) => {
    offsets.push(value.length)
    value += `${i + 1} 0 obj\n${object}\nendobj\n`
  })
  const xref = value.length
  value += `xref\n0 6\n0000000000 65535 f \n${offsets
    .slice(1)
    .map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`)
    .join('')}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`
  return new TextEncoder().encode(value)
}
provide(PreviewUiKey, {
  logger: fixtureLogger,
  async source() {
    if (props.state === 'loading') await new Promise((resolve) => setTimeout(resolve, 2000))
    if (props.state === 'error') throw new Error('Не удалось прочитать локальный пример. Исходный файл сохранён.')
    if (props.state === 'audio') {
      const bytes = audio()
      return { kind: 'bytes', bytes, mime: 'audio/wav', size: bytes.length }
    }
    return { kind: 'url', url: image(), size: 960 * 640 }
  },
  async openRangeReader() {
    const bytes = pdf()
    return {
      head: async () => ({ size: bytes.length, modifiedAt: 0, createdAt: 0 }),
      readRange: async (offset, length) => bytes.slice(offset, length == null ? undefined : offset + length),
    }
  },
})
</script>

<template>
  <PdfPanel v-if="state === 'pdf'" :path="path" />
  <MediaPanel v-else :path="path" />
  <ExampleOverlays />
</template>

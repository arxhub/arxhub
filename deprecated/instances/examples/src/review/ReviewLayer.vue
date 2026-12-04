<script setup lang="ts">
import { toPng } from 'html-to-image'
import { addons } from 'storybook/preview-api'
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import type { ReviewAnchor } from '../../review/contract'
import { REVIEW_EVENTS, type ReviewCaptureEvent, type ReviewLocateEvent, type ReviewStoryEvent } from '../../review/events'
import { t } from '../i18n/messages'

const props = defineProps<{ storyId: string }>()
const channel = addons.getChannel()
const selecting = ref(false)
const selected = shallowRef<Element | null>(null)
const hovered = shallowRef<Element | null>(null)
const marker = ref<ReviewAnchor['rect'] | null>(null)
let mounted = false
let captureVersion = 0

function describe(element: Element): ReviewAnchor {
  const path: string[] = []
  let node: Element | null = element
  while (node) {
    if (node.id) {
      path.unshift(`#${CSS.escape(node.id)}`)
      break
    }
    const siblings = node.parentElement ? [...node.parentElement.children].filter((sibling) => sibling.tagName === node?.tagName) : []
    path.unshift(`${node.tagName.toLowerCase()}:nth-of-type(${Math.max(1, siblings.indexOf(node) + 1)})`)
    node = node.parentElement
  }
  const { x, y, width, height } = element.getBoundingClientRect()
  return {
    selector: path.join(' > '),
    tag: element.tagName.toLowerCase(),
    text: (element.textContent || '').trim().slice(0, 500),
    rect: { x, y, width, height },
  }
}

function updateMarker() {
  const element = selecting.value ? hovered.value : selected.value
  marker.value = element?.isConnected ? describe(element).rect : null
}

function state() {
  channel.emit(REVIEW_EVENTS.state, {
    storyId: props.storyId,
    ready: mounted,
    selecting: selecting.value,
    anchor: selected.value?.isConnected ? describe(selected.value) : null,
  })
}

function stopSelection() {
  captureVersion++
  selecting.value = false
  hovered.value = null
  delete document.documentElement.dataset.arxhubReviewSelecting
  updateMarker()
}

function cancel() {
  stopSelection()
  channel.emit(REVIEW_EVENTS.cancelled, { storyId: props.storyId })
  state()
}

function beginSelection() {
  stopSelection()
  selecting.value = true
  document.documentElement.dataset.arxhubReviewSelecting = ''
  updateMarker()
  state()
}

function target(event: Event): Element | null {
  if (!(event.target instanceof Element) || event.target.closest('[data-arxhub-review]')) return null
  return event.target.closest('button, a, input, textarea, select, label, [role="button"], [role="checkbox"], [role="switch"]') ?? event.target
}

function hover(event: PointerEvent) {
  if (!selecting.value) return
  hovered.value = target(event)
  updateMarker()
}

function leave() {
  hovered.value = null
  updateMarker()
}

function intercept(event: Event) {
  const element = target(event)
  if (!selecting.value || !element) return
  event.preventDefault()
  event.stopImmediatePropagation()
  if (event.type !== 'click') return
  selected.value = element
  stopSelection()
  channel.emit(REVIEW_EVENTS.selected, { storyId: props.storyId, anchor: describe(element) })
  state()
}

function cancelOnEscape(event: KeyboardEvent) {
  if (event.key !== 'Escape' || (!selecting.value && !selected.value && !hovered.value)) return
  event.preventDefault()
  event.stopImmediatePropagation()
  clear()
  channel.emit(REVIEW_EVENTS.cancelled, { storyId: props.storyId })
}

async function screenshot(rect: ReviewAnchor['rect'], width: number, height: number) {
  const png = await toPng(document.documentElement, {
    width,
    height,
    pixelRatio: 1,
    skipFonts: true,
    filter: (node) => !(node instanceof Element && node.hasAttribute('data-arxhub-review')),
  })
  const image = new Image()
  image.src = png
  await image.decode()
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = height
  const context = canvas.getContext('2d')
  if (!context) throw new Error(t('reviewCaptureFailed'))
  context.drawImage(image, 0, 0)
  context.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue('--danger-9').trim()
  context.lineWidth = 3
  context.strokeRect(rect.x, rect.y, rect.width, rect.height)
  return canvas.toDataURL('image/png')
}

async function capture(event: ReviewCaptureEvent) {
  const version = ++captureVersion
  const storyId = props.storyId
  const current = () => mounted && captureVersion === version && props.storyId === storyId
  try {
    if (!selected.value?.isConnected || selecting.value) throw new Error(t('reviewElementMissing'))
    const anchor = describe(selected.value)
    const viewport = { width: innerWidth, height: innerHeight, devicePixelRatio }
    const theme = document.documentElement.dataset.arxhubTheme || document.documentElement.dataset.theme || ''
    const frame = document.querySelector('.example-frame')?.classList.contains('mobile') ? 'mobile' : 'desktop'
    const png = await screenshot(anchor.rect, viewport.width, viewport.height)
    if (!current()) return
    channel.emit(REVIEW_EVENTS.captured, { storyId, requestId: event.requestId, snapshot: { anchor, viewport, theme, frame, screenshot: png } })
  } catch (reason) {
    if (!current()) return
    channel.emit(REVIEW_EVENTS.error, {
      storyId,
      requestId: event.requestId,
      error: reason instanceof Error ? reason.message : t('reviewCaptureFailed'),
    })
  }
}

function locate(event: ReviewLocateEvent) {
  let element: Element | null = null
  try {
    element = document.querySelector(event.selector)
  } catch {
    // A stored selector can become invalid after the example changes.
  }
  if (!element || element.closest('[data-arxhub-review]')) {
    channel.emit(REVIEW_EVENTS.error, { storyId: props.storyId, error: t('reviewElementMissing') })
    return
  }
  stopSelection()
  selected.value = element
  element.scrollIntoView({ block: 'center' })
  updateMarker()
  state()
}

function clear() {
  selected.value = null
  stopSelection()
  state()
}

function forStory<T extends ReviewStoryEvent>(handler: (event: T) => void) {
  return (event: T) => {
    if (mounted && event?.storyId === props.storyId) handler(event)
  }
}

const handlers = {
  [REVIEW_EVENTS.hello]: forStory(() => {
    channel.emit(REVIEW_EVENTS.ready, { storyId: props.storyId })
    state()
  }),
  [REVIEW_EVENTS.select]: forStory(beginSelection),
  [REVIEW_EVENTS.cancel]: forStory(cancel),
  [REVIEW_EVENTS.clear]: forStory(clear),
  [REVIEW_EVENTS.capture]: forStory((event: ReviewCaptureEvent) => void capture(event)),
  [REVIEW_EVENTS.locate]: forStory(locate),
}

watch(() => props.storyId, clear)
onMounted(() => {
  mounted = true
  for (const [event, handler] of Object.entries(handlers)) channel.on(event, handler)
  window.addEventListener('pointermove', hover, true)
  document.documentElement.addEventListener('pointerleave', leave)
  window.addEventListener('pointerdown', intercept, true)
  window.addEventListener('click', intercept, true)
  window.addEventListener('keydown', cancelOnEscape, true)
  window.addEventListener('scroll', updateMarker, true)
  window.addEventListener('resize', updateMarker)
  channel.emit(REVIEW_EVENTS.ready, { storyId: props.storyId })
  state()
})
onBeforeUnmount(() => {
  mounted = false
  stopSelection()
  state()
  for (const [event, handler] of Object.entries(handlers)) channel.off(event, handler)
  window.removeEventListener('pointermove', hover, true)
  document.documentElement.removeEventListener('pointerleave', leave)
  window.removeEventListener('pointerdown', intercept, true)
  window.removeEventListener('click', intercept, true)
  window.removeEventListener('keydown', cancelOnEscape, true)
  window.removeEventListener('scroll', updateMarker, true)
  window.removeEventListener('resize', updateMarker)
})
</script>

<template>
  <div
    v-if="marker"
    data-arxhub-review
    data-arxhub-review-marker
    :data-state="selecting ? 'hover' : 'selected'"
    aria-hidden="true"
    class="anchor-marker"
    :style="{ left: `${marker.x}px`, top: `${marker.y}px`, width: `${marker.width}px`, height: `${marker.height}px` }"
  />
</template>

<style scoped>
.anchor-marker { position: fixed; pointer-events: none; border: 3px solid var(--danger-9); box-sizing: border-box; z-index: 9999; }
:global(html[data-arxhub-review-selecting]), :global(html[data-arxhub-review-selecting] *) { cursor: crosshair !important; }
</style>

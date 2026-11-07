<script setup lang="ts">
import { PublicationsPage, PublishedPathsSheet, type PublishUiContext, PublishUiKey, publicationsView } from '@arxhub/plugin-publish/ui'
import { onMounted, provide, shallowRef } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'

const props = defineProps<{ state?: 'populated' | 'empty' | 'disabled' | 'error'; paths?: boolean }>()
const roots = shallowRef(props.state === 'empty' || props.state === 'disabled' ? [] : ['Guides', 'Notes/welcome.arx'])
const history: PublishUiContext['history'] = shallowRef(
  roots.value.length
    ? [
        { hash: 'a'.repeat(64), at: '2026-07-01T09:00:00Z', roots: [...roots.value], files: 8, kind: 'publish' },
        { hash: 'b'.repeat(64), at: '2026-06-30T12:00:00Z', roots: ['Guides'], files: 5, kind: 'publish' },
      ]
    : [],
)
async function check() {
  if (props.state === 'error') throw new Error('Публикация недоступна в этом примере')
}
const port: PublishUiContext = {
  roots,
  history,
  enabled: props.state !== 'disabled',
  serverUrl: 'https://publish.example.invalid',
  publicUrl: (path) => `https://publish.example.invalid/p/${encodeURIComponent(path)}`,
  async publish() {
    await check()
  },
  async unpublish(path) {
    await check()
    roots.value = roots.value.filter((entry) => entry !== path)
  },
  async rollback() {
    await check()
  },
  run: (action) => {
    void action.catch(() => {})
  },
}
provide(PublishUiKey, port)
if (props.state === 'error') onMounted(() => publicationsView(port).republish(roots.value[0]))
</script>
<template><ExampleOverlays /><PublishedPathsSheet v-if="paths" /><PublicationsPage v-else /></template>

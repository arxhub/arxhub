<script setup lang="ts">
import { type BootLedger, BootPolicy } from '@arxhub/plugin-maintenance'
import { BootScreen, CrashScreen, PluginsSettingsPage, providePluginsSettings } from '@arxhub/plugin-maintenance/ui'
import { Card } from '@arxhub/uikit/core'
import { ref } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'

const props = defineProps<{ state: 'plugins' | 'maintenance' | 'boot' | 'crash' }>()
const storage = new Map<string, string>()
const policy = new BootPolicy({
  getItem: (key) => storage.get(key) ?? null,
  setItem: (key, value) => {
    storage.set(key, value)
  },
  removeItem: (key) => {
    storage.delete(key)
  },
})
const catalog = [
  { name: 'Shell', version: '0.1.0', essential: true, enabled: true },
  { name: 'Search', version: '0.1.0', essential: false, enabled: true },
  { name: 'Sync', version: '0.1.0', essential: false, enabled: props.state !== 'maintenance' },
]
if (props.state === 'maintenance') {
  policy.setEnabled('Sync', false)
  policy.setMaintenance(true)
}
const finished = ref(false)
providePluginsSettings({
  policy,
  plugins: catalog,
  maintenance: props.state === 'maintenance',
  restart: () => {
    finished.value = true
  },
})
const failure = new Error('Synthetic example: search index could not open')
const ledger: BootLedger = {
  total: 3,
  ready: 1,
  finished: false,
  entries: catalog.map((plugin, index) => ({
    ...plugin,
    state: index === 0 ? 'ready' : index === 1 ? (props.state === 'crash' ? 'failed' : 'running') : 'waiting',
    phase: index === 2 ? null : 'start',
  })),
}
</script>
<template>
  <ExampleOverlays />
  <Card v-if="finished" :title="t('saved')" />
  <BootScreen v-else-if="state === 'boot'" :ledger="ledger" />
  <CrashScreen v-else-if="state === 'crash'" :error="failure" :failures="[{ plugin: 'Search', phase: 'start', error: failure }]" :catalog="catalog" :ledger="ledger" :policy="policy" :maintenance="false" continuable :on-continue="() => finished = true" :on-restart="() => finished = true" />
  <PluginsSettingsPage v-else />
</template>

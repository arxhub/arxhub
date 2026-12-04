<script setup lang="ts">
import type { InitialDownload, SyncStatus as Status } from '@arxhub/plugin-sync'
import { InitialDownloadGate, provideSyncUi, SyncActions, SyncStatus } from '@arxhub/plugin-sync/ui'
import { Card, PageLayout } from '@arxhub/uikit/core'
import { ref, shallowRef } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'

const props = defineProps<{ state: 'idle' | 'syncing' | 'error' | 'download' | 'download-failed' | 'download-done' }>()
const status = ref<Status>(props.state === 'syncing' ? 'syncing' : props.state === 'error' ? 'error' : 'idle')
const lastSynced = ref<Date | null>(props.state === 'idle' ? new Date(Date.now() - 60000) : null)
const opened = ref(false)
provideSyncUi({
  connected: ref(true),
  openSettings: () => {
    opened.value = true
  },
  sync: {
    status,
    lastSynced,
    lastConflicts: ref([]),
    lastUnresolved: ref([]),
    lastDecisions: ref([]),
    sync: async () => {
      status.value = 'idle'
      lastSynced.value = new Date()
    },
  },
})
const progress = { filesDone: 36, filesTotal: 120, bytesDone: 3 * 1024 ** 2, bytesTotal: 10 * 1024 ** 2, cloudBytes: 32 * 1024 ** 2 }
const initialDownload = shallowRef<InitialDownload>({
  status: props.state === 'download-failed' ? 'failed' : props.state === 'download-done' ? 'done' : 'running',
  progress: props.state === 'download-done' ? { ...progress, filesDone: progress.filesTotal, bytesDone: progress.bytesTotal } : progress,
  error: props.state === 'download-failed' ? 'Synthetic example: server is offline' : null,
})
const repository = { materializeUpToMb: ref(20) }
const download = {
  initialDownload,
  downloadVault: async () => {
    initialDownload.value = { status: 'done', progress: { ...progress, filesDone: 120, bytesDone: 10 * 1024 ** 2 }, error: null }
  },
}
</script>
<template>
  <ExampleOverlays />
  <Card v-if="opened" :title="t('saved')" />
  <InitialDownloadGate v-else-if="state.startsWith('download')" :sync="download" :repository="repository" :on-open="() => opened = true" />
  <PageLayout v-else :title="t('saved')"><SyncStatus /><SyncActions /></PageLayout>
</template>

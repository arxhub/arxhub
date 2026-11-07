<script setup lang="ts">
import { LogFilterField, LoggerUiKey, type LoggerUiPort, LogLevelsSheet, LogView, LogViewerPanel } from '@arxhub/plugin-logger/ui'
import { provide, shallowRef } from 'vue'

const props = defineProps<{ state?: 'populated' | 'empty' | 'error'; surface?: 'viewer' | 'filters' }>()
const records: LoggerUiPort['records'] = shallowRef(
  props.state === 'empty'
    ? []
    : [
        { time: 1782864000000, level: 30, name: 'repository', msg: 'Local repository is ready' },
        { time: 1782864001000, level: 40, name: 'sync', msg: 'Connection lost. Local changes remain available.', attempt: 2 },
        { time: 1782864002000, level: 50, name: 'search', msg: 'Could not index a damaged document', pathname: 'Notes/meeting.arx' },
      ],
)
const view = new LogView(
  {
    records,
    clear: () => {
      records.value = []
    },
    listSessions: async () => {
      if (props.state === 'error') throw new Error('Не удалось прочитать список сеансов журнала')
      return ['logs/session-2026-07-01.ndjson']
    },
    loadSession: async () => [...records.value],
  },
  { error: () => {} },
)
provide(LoggerUiKey, view)
</script>
<template><template v-if="surface === 'filters'"><LogLevelsSheet /><LogFilterField /></template><LogViewerPanel v-else /></template>

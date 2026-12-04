<script setup lang="ts">
import type { SessionView } from '@arxhub/plugin-ai-workspace'
import { AiSessionsSheet, AiWorkspacePage, type AiWorkspaceProps, createAiWorkspaceState } from '@arxhub/plugin-ai-workspace/ui'
import { DEFAULT_DIFF_SETTINGS, textDiff } from '@arxhub/plugin-diff'
import { DiffUiKey } from '@arxhub/plugin-diff/ui'
import { onMounted, provide, ref } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'

const props = defineProps<{ state?: 'populated' | 'empty' | 'error'; sessionsOnly?: boolean }>()
const sessions = ref<SessionView[]>(
  props.state === 'empty'
    ? []
    : [
        {
          sessionId: 'meeting-summary',
          status: 'proposed',
          result: null,
          baseSnapshotHash: 'a'.repeat(64),
          changes: [{ pathname: 'Notes/meeting.md', kind: 'modified' }],
          sources: [{ pathname: 'Notes/context.md', excerpt: 'Решения встречи и следующие шаги' }],
          actions: [{ at: '2026-07-01T10:00:00Z', tool: 'write_file', pathname: 'Notes/meeting.md', ok: true }],
        },
      ],
)
const api: AiWorkspaceProps = {
  async loadSessions() {
    if (props.state === 'error') throw new Error('Не удалось загрузить предложения')
    return sessions.value
  },
  async accept(id) {
    sessions.value = sessions.value.map((entry) => (entry.sessionId === id ? { ...entry, status: 'archived', result: 'accepted' } : entry))
  },
  async reject(id) {
    sessions.value = sessions.value.map((entry) => (entry.sessionId === id ? { ...entry, status: 'archived', result: 'rejected' } : entry))
  },
  async compare() {
    return {
      leftLabel: 'Base',
      rightLabel: 'Worktree',
      left: new TextEncoder().encode('# Встреча\nЧерновик'),
      right: new TextEncoder().encode('# Встреча\nРешения и действия'),
    }
  },
  async openOverlay() {},
  async openSource() {},
}
provide(DiffUiKey, {
  settings: ref(DEFAULT_DIFF_SETTINGS),
  async diff(request) {
    const model = textDiff(
      typeof request.left === 'string' ? request.left : new TextDecoder().decode(request.left),
      typeof request.right === 'string' ? request.right : new TextDecoder().decode(request.right),
    )
    return {
      pathname: request.pathname,
      leftLabel: request.leftLabel,
      rightLabel: request.rightLabel,
      differ: 'text',
      model,
      source: () => model,
    }
  },
})
const core = createAiWorkspaceState(api)
if (props.sessionsOnly) onMounted(core.refresh)
</script>
<template><ExampleOverlays /><AiSessionsSheet v-if="sessionsOnly" :state="core" /><AiWorkspacePage v-else v-bind="api" :state="core" /></template>

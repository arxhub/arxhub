<script setup lang="ts">
import { SearchField } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import { useLoggerUi } from './logger-ui-context'

// Pinned at the foot of the Logs sheet, above the keyboard and under the thumb — the phone's place for the text
// filter the desktop draws above the log.
const view = useLoggerUi()
</script>

<template>
  <SearchField v-model="view.search.value" flush :placeholder="t('filter.placeholder')" :aria-label="t('filter.label')" />
</template>

<script setup lang="ts">
import { useNavHost } from '@arxhub/plugin-shell/ui'
import { Row, SectionLabel } from '@arxhub/uikit/core'
import { onMounted } from 'vue'
import { t } from '../i18n/messages'
import { LEVELS, levelLabel, sessionLabel } from '../log-view'
import { useLoggerUi } from './logger-ui-context'

// The second tap on Logs: which levels the log shows, and which session it reads. Levels are toggles — several
// are shown at once — so ticking one leaves the sheet up; a session is one choice, and picking it is done.
const view = useLoggerUi()
const navHost = useNavHost()
const { enabled, allLevels, source, sessions } = view

function pickSource(next: string): void {
  void view.showSource(next)
  navHost?.navigated?.()
}

onMounted(() => void view.loadSessions())
</script>

<template>
  <nav :aria-label="t('sheet.label')" data-testid="log-levels">
    <SectionLabel inset>{{ t('sheet.levels') }}</SectionLabel>
    <Row
      as="button"
      type="button"
      icon="lu:list"
      :label="t('levels.all')"
      :checked="allLevels"
      :aria-pressed="allLevels"
      @click="view.showAllLevels()"
    />
    <Row
      v-for="level in LEVELS"
      :key="level.name"
      as="button"
      type="button"
      icon="lu:list-filter"
      :label="levelLabel(level.name)"
      :checked="enabled[level.name]"
      :aria-pressed="enabled[level.name]"
      :data-testid="`log-level:${level.name}`"
      @click="view.toggle(level.name)"
    />
    <SectionLabel inset>{{ t('sheet.session') }}</SectionLabel>
    <Row
      v-for="entry in ['', ...sessions]"
      :key="entry"
      as="button"
      type="button"
      :icon="entry === '' ? 'lu:radio' : 'lu:file-text'"
      :label="sessionLabel(entry)"
      :selected="entry === source"
      :checked="entry === source"
      :aria-current="entry === source ? 'true' : undefined"
      @click="pickSource(entry)"
    />
  </nav>
</template>


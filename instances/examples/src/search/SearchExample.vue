<script setup lang="ts">
import { DEFAULT_SEARCH_SETTINGS } from '@arxhub/plugin-search'
import { DEFAULT_SEARCH_PREFERENCES, DocumentFinderResults, SearchLayout, SearchSettingsPage, SearchUiKey, type SearchUiContext, SqlConsolePanel, SQL_CONSOLE_EXAMPLE } from '@arxhub/plugin-search/ui'
import { createPendingChanges, SettingsChangesBar, SettingsUiKey } from '@arxhub/plugin-settings/ui'
import { SCHEMA_REFERENCE_SQL, type SearchDocument, type SqlRow } from '@arxhub/sql'
import { PageLayout } from '@arxhub/uikit/core'
import type { Static } from '@sinclair/typebox'
import { Value } from '@sinclair/typebox/value'
import { provide, ref, shallowRef } from 'vue'
import { t } from '../i18n/messages'
import ExampleOverlays from '../ExampleOverlays.vue'

const props = withDefaults(defineProps<{ surface?: 'search' | 'finder' | 'console' | 'settings'; state?: 'ready' | 'empty' | 'opening' | 'failed' | 'query-error' }>(), { surface: 'search', state: 'ready' })
const surface = ref(props.surface)
const opened = ref('')
const saved = ref(false)
const changes = createPendingChanges()
const documents: SearchDocument[] = [
  { path: 'Работа/План.arx', title: 'План проекта', dir: 'Работа', ext: 'arx', modifiedAt: 1793520000000, score: 1, snippets: [{ blockId: 'p1', ordinal: 0, anchorId: 'p1', part: null, occurrence: 0, text: 'Проверить интерфейсы на телефоне и компьютере.' }] },
  { path: 'Личное/План поездки.md', title: 'План поездки', dir: 'Личное', ext: 'md', modifiedAt: 1793520000000, score: 0.8, snippets: [] },
]
let configValues: Record<string, unknown> = {}
const context: SearchUiContext = {
  logger: { error() {} },
  viewers: { iconFor: () => 'lu:file-text' },
  changes,
  preferences: ref({ ...DEFAULT_SEARCH_PREFERENCES }),
  consoleQuery: ref(SQL_CONSOLE_EXAMPLE),
  openDocument: { open(path) { opened.value = path } },
  openConsole: { open() { surface.value = 'console' } },
  search: {
    status: ref(props.state === 'opening' || props.state === 'failed' ? props.state : 'ready'),
    failure: shallowRef(null), error: ref(props.state === 'failed' ? 'Индекс недоступен' : null),
    processed: ref(0), lastScan: ref(null), documentCount: ref(props.state === 'empty' ? 0 : 2), revision: ref(0),
    settings: shallowRef({ ...DEFAULT_SEARCH_SETTINGS }),
    async search(query, options) {
      if (props.state === 'query-error') throw new Error('Не удалось прочитать индекс')
      const found = props.state === 'empty' ? [] : documents.filter((document) => document.title.toLowerCase().includes(query.toLowerCase()))
      if (options?.sort === 'title') found.sort((a, b) => a.title.localeCompare(b.title))
      return { documents: found, totalCount: found.length, hasMore: false, warnings: [], durationMs: 3 }
    },
    async readOnly<R = SqlRow>(sql: string) {
      if (props.state === 'query-error' || !/^\s*select\b/i.test(sql)) return { ok: false, code: '25006', position: null, durationMs: 1, message: 'Разрешено только чтение' }
      // Synthetic rows exercise the real console renderer; this adapter does not execute SQL.
      const rows = sql === SCHEMA_REFERENCE_SQL
        ? ['path', 'title'].map((name, ordinal) => ({ table_name: 'document', column_name: name, ordinal, type: 'text', not_null: true, primary_key: name === 'path', generated: false, references_to: null }))
        : props.state === 'empty' ? [] : documents.map(({ path, title }) => ({ path, title }))
      return { ok: true, rows: rows as R[], fields: [{ name: 'path', type: 'text', dataTypeId: 25 }, { name: 'title', type: 'text', dataTypeId: 25 }], rowCount: rows.length, truncated: false, durationMs: 3 }
    },
    async reindex() { context.search.status.value = 'scanning'; await new Promise((resolve) => setTimeout(resolve, 400)); context.search.status.value = 'ready'; context.search.revision.value++ },
    applySettings(next) { context.search.settings.value = next; return false },
    config: {
      async read(schema) { if (props.state === 'failed') throw new Error('Настройки недоступны'); return Value.Default(schema, { ...configValues }) as Static<typeof schema> },
      async write(_schema, values) { configValues = { ...values }; saved.value = true },
    },
  },
}
provide(SearchUiKey, context)
provide(SettingsUiKey, { settings: { changes, sections: shallowRef([]), activeId: ref(null), openedIds: ref([]), open() {} }, logError() {} })
</script>

<template>
  <ExampleOverlays />
  <div class="search-example">
    <SearchLayout v-if="surface === 'search'" />
    <PageLayout v-else-if="surface === 'finder'" :title="t('searchResults')" :description="t('searchQuery')">
      <DocumentFinderResults query="План" />
    </PageLayout>
    <SqlConsolePanel v-else-if="surface === 'console'" />
    <template v-else>
      <SearchSettingsPage />
      <SettingsChangesBar />
      <p v-if="saved" role="status">{{ t('searchSaved') }}</p>
    </template>
    <p v-if="opened" role="status">{{ t('searchOpened', { path: opened }) }}</p>
  </div>
</template>

<style scoped>
.search-example { display: flex; flex-direction: column; height: 100%; min-height: 0; }
</style>

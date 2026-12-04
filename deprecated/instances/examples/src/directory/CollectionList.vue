<script setup lang="ts">
import { EmptyState, Row, SearchField } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import type { Collection } from './model'

defineProps<{ entries: Collection[]; selectedId: string | null; empty: boolean }>()
const query = defineModel<string>({ default: '' })
defineEmits<{ select: [id: string] }>()
</script>

<template>
  <section class="collection-list" :aria-label="t('collections')">
    <SearchField v-model="query" :aria-label="t('findCollection')" :placeholder="t('findCollection')" />
    <div>
      <Row v-for="entry in entries" :key="entry.id" as="button" icon="lu:folder" :label="entry.name" :detail="entry.description"
        :selected="selectedId === entry.id" :data-collection-id="entry.id" :aria-current="selectedId === entry.id ? 'true' : undefined" @click="$emit('select', entry.id)" />
      <EmptyState v-if="!entries.length" icon="lu:folder-search" :text="empty ? t('empty') : t('noResults')"
        :hint="empty ? t('emptyHint') : t('searchHint')" />
    </div>
  </section>
</template>

<style scoped>
.collection-list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-content: start; min-width: 0; }
</style>

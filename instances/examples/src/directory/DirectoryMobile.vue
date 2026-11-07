<script setup lang="ts">
import { IconButton, MasterDetailLayout } from '@arxhub/uikit/core'
import { nextTick, useTemplateRef } from 'vue'
import { t } from '../i18n/messages'
import CollectionDetails from './CollectionDetails.vue'
import CollectionList from './CollectionList.vue'
import { useDirectory } from './model'

const props = defineProps<{ empty?: boolean }>()
const { entries, query, selectedId, selected, filtered, save } = useDirectory(!!props.empty)
const details = useTemplateRef('details')
const editButton = useTemplateRef('editButton')
const list = useTemplateRef('list')
async function back() {
  const id = selectedId.value
  selectedId.value = null
  await nextTick()
  list.value?.$el.querySelector(`[data-collection-id="${CSS.escape(id ?? '')}"]`)?.focus({ preventScroll: true })
}
</script>

<template>
  <MasterDetailLayout :title="t('collections')" :detail-title="t('collection')" :selected="!!selected" :back-label="t('back')" @back="back">
    <template v-if="selected && !details?.editing" #detail-actions><IconButton ref="editButton" icon="lu:pencil" size="xl" :aria-label="t('edit')" @click="details?.edit()" /></template>
    <template #detail><CollectionDetails v-if="selected" :key="selected.id" ref="details" :entry="selected" :edit-action="false" @save="save" @close="editButton?.$el.focus()" /></template>
    <template #list><CollectionList ref="list" v-model="query" :entries="filtered" :selected-id="selectedId" :empty="!entries.length" @select="selectedId = $event" /></template>
  </MasterDetailLayout>
</template>

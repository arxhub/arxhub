<script setup lang="ts">
import { Button, IconButton, MasterDetailLayout } from '@arxhub/uikit/core'
import { useBackStack } from '@arxhub/uikit/hooks'
import { nextTick, useId, useTemplateRef } from 'vue'
import { t } from '../i18n/messages'
import CollectionDetails from './CollectionDetails.vue'
import CollectionList from './CollectionList.vue'
import { useDirectory } from './model'

const props = defineProps<{ empty?: boolean }>()
const { entries, query, selectedId, selected, filtered, save } = useDirectory(!!props.empty)
const details = useTemplateRef('details')
const editButton = useTemplateRef('editButton')
const list = useTemplateRef('list')
const formId = useId()
useBackStack(() => !!details.value?.editing, () => { void details.value?.close() })
async function back() {
  if (details.value?.editing) {
    await details.value.close()
    return
  }
  const id = selectedId.value
  selectedId.value = null
  await nextTick()
  list.value?.$el.querySelector(`[data-collection-id="${CSS.escape(id ?? '')}"]`)?.focus({ preventScroll: true })
}
</script>

<template>
  <div class="directory">
  <MasterDetailLayout :title="t('collections')" :detail-title="details?.editing ? t('editingCollection') : t('collection')" :selected="!!selected" :back-label="details?.editing ? t('backToDetails') : t('back')" @back="back">
    <template #detail><div :class="{ 'detail-with-action': !details?.editing }"><CollectionDetails v-if="selected" :key="selected.id" ref="details" :entry="selected" :edit-action="false" :form-id="formId" @save="save" @close="editButton?.$el.focus()" /></div></template>
    <template #list><CollectionList ref="list" v-model="query" :entries="filtered" :selected-id="selectedId" :empty="!entries.length" @select="selectedId = $event" /></template>
    <template v-if="details?.editing" #detail-footer><Button type="submit" :form="formId" block>{{ t('save') }}</Button></template>
  </MasterDetailLayout>
  <IconButton v-if="selected && !details?.editing" ref="editButton" class="edit-fab" icon="lu:pencil" size="xl" :aria-label="t('edit')" @click="details?.edit()" />
  </div>
</template>

<style scoped>
.directory { position: relative; height: 100%; min-height: 0; }
.detail-with-action { padding-bottom: var(--size-4xl); }
.edit-fab { position: absolute; right: 16px; bottom: 16px; background: var(--accent-9); color: var(--accent-contrast); border-radius: var(--radius-md); box-shadow: var(--shadow-md); }
.edit-fab:hover:not(:disabled) { background: var(--accent-10); color: var(--accent-contrast); }
</style>

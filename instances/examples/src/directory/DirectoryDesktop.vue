<script setup lang="ts">
import { EmptyState, MasterDetailLayout } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import CollectionDetails from './CollectionDetails.vue'
import CollectionList from './CollectionList.vue'
import { useDirectory } from './model'

const props = defineProps<{ empty?: boolean }>()
const { entries, query, selectedId, selected, filtered, save } = useDirectory(!!props.empty)
</script>

<template>
  <MasterDetailLayout :title="t('collections')" :description="t('collectionDescription')" :selected="!!selected" :back-label="t('back')">
    <template #list>
      <CollectionList v-model="query" :entries="filtered" :selected-id="selectedId" :empty="!entries.length" @select="selectedId = $event" />
    </template>
    <template #detail><CollectionDetails v-if="selected" :key="selected.id" :entry="selected" @save="save" /></template>
    <template #empty><EmptyState icon="lu:panel-right" :text="t('selectCollection')" :hint="t('selectHint')" /></template>
  </MasterDetailLayout>
</template>

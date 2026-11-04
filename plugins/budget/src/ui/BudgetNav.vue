<script setup lang="ts">
import { useNavHost } from '@arxhub/plugin-shell/ui'
import { IconButton, ScrollArea, Strip } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import BudgetSectionList from './BudgetSectionList.vue'

const host = useNavHost()
</script>
<template>
  <div class="budget-navigation">
    <Strip :title="t('screen.sections')" flush-actions>
      <template #actions><IconButton v-if="host" size="lg" :icon="host.icon" :tooltip="host.label" @click="host.dismiss()" /></template>
    </Strip>
    <ScrollArea><BudgetSectionList /></ScrollArea>
  </div>
</template>
<style scoped>
.budget-navigation { display: flex; flex-direction: column; height: 100%; min-height: 0; }
</style>

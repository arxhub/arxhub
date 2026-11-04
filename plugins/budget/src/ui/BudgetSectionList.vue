<script setup lang="ts">
import { useNavHost } from '@arxhub/plugin-shell/ui'
import { TreeView } from '@arxhub/uikit/core'
import { useArxHub } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { BudgetExtension } from '../budget-extension'
import { t } from '../i18n/messages'
import type { BudgetSection } from './budget-ui'
import { budgetView } from './budget-view'

defineProps<{ marked?: boolean }>()
const view = budgetView(useArxHub().extensions.get(BudgetExtension))
const host = useNavHost()
const nodes = computed(() => [
  { data: null, id: 'overview', label: t('screen.overview'), icon: 'lu:chart-pie' },
  { data: null, id: 'transactions', label: t('transactions.title'), icon: 'lu:list' },
  { data: null, id: 'accounts', label: t('accounts.title'), icon: 'lu:wallet' },
  { data: null, id: 'categories', label: t('categories.title'), icon: 'lu:tags' },
  { data: null, id: 'places', label: t('places.title'), icon: 'lu:map-pin' },
])
function select(id: string) {
  view.navigate(id as BudgetSection)
  host?.navigated?.()
}
</script>
<template>
  <TreeView :nodes="nodes" :label="t('screen.sections')" :selected-id="view.section.value" :mark-selected="marked" @activate="select($event.id)" />
</template>

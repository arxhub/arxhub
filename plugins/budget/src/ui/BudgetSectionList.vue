<script setup lang="ts">
import { useNavHost } from '@arxhub/plugin-shell/ui'
import { TreeView } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetSection } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

const marked = useShellFrame() === 'mobile'
const { budget } = useBudgetUi()
const view = budgetView(budget)
const host = useNavHost()
const nodes = computed(() => [
  { data: null, id: 'overview', label: t('screen.overview'), icon: 'lu:chart-pie' },
  ...(marked && budget.data.value.accounts.length
    ? [{ data: null, id: 'report', label: t('summary.totals'), icon: 'lu:chart-column' }]
    : []),
  { data: null, id: 'transactions', label: t('transactions.title'), icon: 'lu:list' },
  { data: null, id: 'accounts', label: t('accounts.title'), icon: 'lu:wallet' },
  { data: null, id: 'categories', label: t('categories.title'), icon: 'lu:tags' },
  { data: null, id: 'places', label: t('places.title'), icon: 'lu:map-pin' },
])
function select(id: string) {
  if (id === 'report') {
    view.navigate('overview')
    view.selectWallet()
    view.reportOpen.value = true
  } else view.navigate(id as BudgetSection)
  host?.navigated?.()
}
</script>
<template>
  <TreeView :nodes="nodes" :label="t('screen.sections')" :selected-id="marked && view.reportOpen.value ? 'report' : view.section.value" :mark-selected="marked" @activate="select($event.id)" />
</template>

<script setup lang="ts">
import { Button } from '@arxhub/uikit/core'
import { useArxHub } from '@arxhub/uikit/hooks'
import { BudgetExtension } from '../budget-extension'
import { t } from '../i18n/messages'
import AccountsView from './AccountsView.vue'
import BudgetSummary from './BudgetSummary.vue'
import { budgetView } from './budget-view'
import CategoriesView from './CategoriesView.vue'
import PlacesView from './PlacesView.vue'
import TransactionsView from './TransactionsView.vue'

defineProps<{ columns?: boolean }>()
const budget = useArxHub().extensions.get(BudgetExtension)
const view = budgetView(budget)
</script>
<template>
  <div class="content" :class="{ columns: columns && view.section.value === 'overview' && !view.statistic.value }">
    <template v-if="view.section.value === 'overview'">
      <BudgetSummary :data="budget.data.value" :month="view.month.value" :currency="view.currency.value" :statistic="view.statistic.value" @statistics="view.showStatistics($event)" @transactions="view.showTransactions($event)" @back="view.statistic.value = null" />
      <TransactionsView v-if="!view.statistic.value" :month="view.month.value" :currency="view.currency.value" @add="view.addTransaction()" @edit="view.editTransaction($event)" />
    </template>
    <template v-else-if="view.section.value === 'transactions'">
      <Button v-if="Object.keys(view.filter.value).length" variant="ghost" icon="lu:arrow-left" @click="view.back()">{{ t('screen.back') }}</Button>
      <TransactionsView :month="view.month.value" :currency="view.currency.value" :filter="view.filter.value" @add="view.addTransaction()" @edit="view.editTransaction($event)" />
    </template>
    <AccountsView v-else-if="view.section.value === 'accounts'" />
    <CategoriesView v-else-if="view.section.value === 'categories'" />
    <PlacesView v-else-if="view.section.value === 'places'" />
  </div>
</template>
<style scoped>
.content { display: flex; flex-direction: column; gap: 24px; min-width: 0; }
.content.columns { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr)); align-items: start; gap: 32px; }
</style>

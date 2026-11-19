<script setup lang="ts">
import { Button } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import AccountsView from './AccountsView.vue'
import BudgetSummary from './BudgetSummary.vue'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'
import CategoriesView from './CategoriesView.vue'
import PlacesView from './PlacesView.vue'
import TransactionsView from './TransactionsView.vue'

defineProps<{ columns?: boolean }>()
const { budget } = useBudgetUi()
const view = budgetView(budget)
const wallet = view.wallet
</script>
<template>
  <div class="content" :class="{ columns: columns && view.section.value === 'overview' && !view.statistic.value }">
    <template v-if="view.section.value === 'overview'">
      <BudgetSummary v-model:balance-currency="view.balanceCurrency.value" :data="budget.data.value" :month="view.month.value" :range="view.range.value" :statistic="view.statistic.value" :statistic-currency="view.statisticCurrency.value" :desktop="columns" @statistics="(kind, currency) => view.showStatistics(kind, currency)" @transactions="view.showTransactions($event)" @back="view.statistic.value = null" />
      <TransactionsView v-if="!view.statistic.value" :month="view.month.value" :range="view.range.value" :filter="wallet ? { accountId: wallet.id } : undefined" @add="view.addTransaction(undefined, wallet?.id)" @edit="view.editTransaction($event)" />
    </template>
    <template v-else-if="view.section.value === 'transactions'">
      <Button v-if="Object.keys(view.filter.value).length" variant="ghost" icon="lu:arrow-left" @click="view.back()">{{ t('screen.back') }}</Button>
      <TransactionsView :month="view.month.value" :range="view.range.value" :filter="wallet ? { accountId: wallet.id, ...view.filter.value } : view.filter.value" @add="view.addTransaction(undefined, wallet?.id)" @edit="view.editTransaction($event)" />
    </template>
    <AccountsView v-else-if="view.section.value === 'accounts'" />
    <CategoriesView v-else-if="view.section.value === 'categories'" />
    <PlacesView v-else-if="view.section.value === 'places'" />
  </div>
</template>
<style scoped>
.content { display: flex; flex-direction: column; gap: 24px; min-width: 0; }
@container (min-width: 656px) {
  .content.columns { display: grid; grid-template-columns: minmax(224px, 28%) minmax(0, 1fr); align-items: start; gap: 32px; }
}
</style>

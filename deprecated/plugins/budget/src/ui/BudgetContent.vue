<script setup lang="ts">
import { Button, EmptyState } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import AccountsView from './AccountsView.vue'
import BudgetBalance from './BudgetBalance.vue'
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
      <div class="summary-column" data-testid="budget-summary">
        <EmptyState v-if="!budget.data.value.accounts.length" icon="lu:wallet" :text="t('summary.noAccounts')" />
        <BudgetBalance v-if="!view.statistic.value"><slot name="balance" /></BudgetBalance>
        <BudgetSummary v-if="!$slots.balance || view.statistic.value" />
      </div>
      <TransactionsView v-if="!view.statistic.value" :month="view.month.value" :range="view.range.value" :filter="wallet ? { accountId: wallet.id } : undefined" @add="view.addTransaction(undefined, wallet?.id)" @edit="view.editTransaction($event)">
        <template v-if="$slots.check" #check="row"><slot name="check" v-bind="row" /></template>
        <template v-if="$slots.meta" #meta="row"><slot name="meta" v-bind="row" /></template>
      </TransactionsView>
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
.summary-column { display: grid; align-content: start; gap: var(--space-2); min-width: 0; }
.content { display: flex; flex-direction: column; gap: 24px; min-width: 0; }
@container (min-width: 656px) {
  .content.columns { display: grid; grid-template-columns: minmax(224px, 28%) minmax(0, 1fr); align-items: start; gap: 32px; }
}
</style>

<script setup lang="ts">
import { Button, EmptyState, Row } from '@arxhub/uikit/core'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance, type BudgetData } from '../model'
import { money, type TransactionFilter, visibleTransactions } from './budget-ui'

const props = defineProps<{ data: BudgetData; month: string; currency?: string; statistic?: 'income' | 'expense' | null }>()
const emit = defineEmits<{ statistics: [kind: 'income' | 'expense']; transactions: [filter: TransactionFilter]; back: [] }>()
const accounts = computed(() => props.data.accounts.filter((account) => !props.currency || account.currency === props.currency))
const transactions = computed(() => visibleTransactions(props.data, props.month, props.currency))
const totals = computed(() =>
  [...new Set(accounts.value.map((account) => account.currency))].map((currency) => {
    const entries = transactions.value.filter(
      (entry) => props.data.accounts.find((account) => account.id === entry.accountId)?.currency === currency,
    )
    return {
      currency,
      balance: accounts.value
        .filter((account) => account.currency === currency && account.includeInBalance)
        .reduce((sum, account) => sum + accountBalance(props.data, account.id), 0),
      income: entries.filter((entry) => entry.kind === 'income').reduce((sum, entry) => sum + entry.amount, 0),
      expense: entries.filter((entry) => entry.kind === 'expense').reduce((sum, entry) => sum + entry.amount, 0),
    }
  }),
)
const categories = computed(() => {
  const groups = new Map<string, { categoryId: string | null; currency: string; amount: number }>()
  for (const entry of transactions.value.filter((entry) => entry.kind === props.statistic)) {
    const currency = props.data.accounts.find((account) => account.id === entry.accountId)?.currency ?? ''
    const key = JSON.stringify([entry.categoryId, currency])
    const group = groups.get(key) ?? { categoryId: entry.categoryId, currency, amount: 0 }
    group.amount += entry.amount
    groups.set(key, group)
  }
  return [...groups.values()].sort((a, b) => b.amount - a.amount)
})
function categoryName(id: string | null) {
  return id === null
    ? t('common.uncategorized')
    : (props.data.categories.find((category) => category.id === id)?.name ?? t('common.unknownCategory'))
}
function share(amount: number, currency: string) {
  const total = categories.value.filter((entry) => entry.currency === currency).reduce((sum, entry) => sum + entry.amount, 0)
  return t('summary.share', { percent: Math.round((amount / total) * 100) })
}
</script>
<template>
  <section class="summary" data-testid="budget-summary">
    <template v-if="statistic">
      <Button variant="ghost" icon="lu:arrow-left" @click="emit('back')">{{ t('screen.back') }}</Button>
      <h2>{{ statistic === 'income' ? t('summary.incomeStats') : t('summary.expenseStats') }}</h2>
      <EmptyState v-if="!categories.length" icon="lu:chart-pie" :text="t('summary.noActivity')" />
      <Row v-for="entry in categories" :key="`${entry.categoryId}:${entry.currency}`" as="button" type="button" icon="lu:tag" @click="emit('transactions', { kind: statistic, categoryId: entry.categoryId, currency: entry.currency })">
        <span class="name">{{ categoryName(entry.categoryId) }}</span>
        <span class="muted">{{ share(entry.amount, entry.currency) }}</span>
        <span class="amount">{{ money(entry.amount, entry.currency) }}</span>
      </Row>
    </template>
    <template v-else>
      <EmptyState v-if="!accounts.length" icon="lu:wallet" :text="t('summary.noAccounts')" />
      <section v-for="total in totals" :key="total.currency" class="currency-summary">
        <div class="balance">
          <span class="muted">{{ t('summary.currentBalance') }} · {{ total.currency }}</span>
          <strong>{{ money(total.balance, total.currency) }}</strong>
          <span class="muted">{{ t('summary.balanceHint') }}</span>
        </div>
        <div class="monthly">
          <Row as="button" type="button" icon="lu:arrow-down-left" @click="emit('statistics', 'income')">
            <span class="name">{{ t('common.income') }}</span><span class="amount">+{{ money(total.income, total.currency) }}</span>
          </Row>
          <Row as="button" type="button" icon="lu:arrow-up-right" @click="emit('statistics', 'expense')">
            <span class="name">{{ t('summary.expenses') }}</span><span class="amount">−{{ money(total.expense, total.currency) }}</span>
          </Row>
          <Row plain><span class="name">{{ t('summary.net') }}</span><span class="amount">{{ money(total.income - total.expense, total.currency) }}</span></Row>
        </div>
      </section>
      <h2 v-if="accounts.length">{{ t('summary.balances') }}</h2>
      <div>
        <Row v-for="account in accounts" :key="account.id" as="button" type="button" :icon="account.icon" @click="emit('transactions', { accountId: account.id })">
          <span class="name">{{ account.name }}<span v-if="!account.includeInBalance" class="excluded">{{ t('summary.excluded') }}</span></span>
          <span class="amount">{{ money(accountBalance(data, account.id), account.currency) }}</span>
        </Row>
      </div>
    </template>
  </section>
</template>
<style scoped>
.summary { display: flex; flex-direction: column; align-items: stretch; gap: 16px; min-width: 0; }
.currency-summary { display: flex; flex-direction: column; gap: 16px; }
.balance { display: flex; flex-direction: column; gap: 4px; }
.balance strong { font-size: var(--font-size-xl); font-weight: var(--font-weight-semibold); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
h2 { margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-semibold); color: var(--gray-12); }
.muted, .excluded { color: var(--gray-11); font-size: var(--font-size-xs); }
.excluded { display: block; }
.name { flex: 1; min-width: 0; overflow-wrap: anywhere; text-align: start; }
.amount { font-variant-numeric: tabular-nums; font-size: var(--font-size-sm); text-align: end; overflow-wrap: anywhere; }
</style>

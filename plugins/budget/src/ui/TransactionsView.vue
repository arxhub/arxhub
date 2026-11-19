<script setup lang="ts">
import { Button, EmptyState, Row } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction } from '../model'
import { accountCurrency, type DateRange, displayDay, money, type TransactionFilter, visibleTransactions } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'

import { budgetView } from './budget-view'

const props = defineProps<{ month: string; range?: DateRange | null; currency?: string; filter?: TransactionFilter }>()
const emit = defineEmits<{
  add: []
  edit: [transaction: BudgetTransaction]
}>()

const { budget } = useBudgetUi()
const view = budgetView(budget)
const touch = useShellFrame() === 'mobile'
const buttonSize = touch ? 'lg' : 'md'
const filterLabel = computed(() => {
  if (props.filter?.accountId && view.wallet.value?.id !== props.filter.accountId) return accountName(props.filter.accountId)
  if (props.filter?.categoryId !== undefined) return categoryName(props.filter.categoryId)
  return ''
})
const transactions = computed(() => visibleTransactions(budget.data.value, props.month, props.currency, props.filter, props.range))

function accountName(id: string): string {
  return budget.data.value.accounts.find((entry) => entry.id === id)?.name ?? t('common.unknownAccount')
}

function categoryName(id: string | null): string {
  if (id === null) return t('common.uncategorized')
  return budget.data.value.categories.find((entry) => entry.id === id)?.name ?? t('common.unknownCategory')
}

function placeName(id: string | null): string | null {
  if (!id) return null
  return budget.data.value.places.find((entry) => entry.id === id)?.name ?? t('common.unknownPlace')
}

function details(transaction: BudgetTransaction): string[] {
  const result: string[] = []
  const place = placeName(transaction.placeId)
  if (place) result.push(place)
  if (transaction.items.length) result.push(t('transactions.items', { count: transaction.items.length }))
  if (transaction.attachments.length) result.push(t('transactions.photos', { count: transaction.attachments.length }))
  if (transaction.fiscalReceipt) result.push(t('transactions.fiscalReceipt'))
  return result
}

function title(transaction: BudgetTransaction) {
  return (
    transaction.title || transaction.note || (transaction.kind === 'transfer' ? t('common.transfer') : categoryName(transaction.categoryId))
  )
}

function metadata(entry: BudgetTransaction): string {
  const parts = touch ? [displayDay(entry.date)] : [entry.time]
  if (entry.kind === 'transfer' && entry.toAccountId) {
    parts.push(`${accountName(entry.accountId)} → ${accountName(entry.toAccountId)}`)
  } else {
    if (!props.filter?.accountId) parts.push(accountName(entry.accountId))
    if ((!touch || props.filter?.accountId) && (entry.title || entry.note)) parts.push(categoryName(entry.categoryId))
  }
  return [...parts, ...(touch ? [] : details(entry))].filter(Boolean).join(' · ')
}

function displayAmount(transaction: BudgetTransaction): string {
  const currency = accountCurrency(budget.data.value, transaction.accountId)
  if (transaction.kind === 'transfer' && props.filter?.accountId) {
    const outgoing = transaction.accountId === props.filter.accountId
    return (outgoing ? '−' : '+') + money(transaction.amount, currency)
  }
  const prefix = transaction.kind === 'income' ? '+' : ''
  return prefix + money(transaction.kind === 'expense' ? -transaction.amount : transaction.amount, currency)
}
</script>

<template>
  <section class="section" :class="{ touch, journal: !touch }" data-testid="budget-transactions" aria-labelledby="budget-transactions-heading">
    <div class="section-head">
      <div>
        <h2 id="budget-transactions-heading">{{ t('transactions.title') }}<template v-if="filterLabel"> · {{ filterLabel }}</template><span class="journal-count"> · {{ transactions.length }}</span></h2>
      </div>
    </div>

    <EmptyState v-if="transactions.length === 0" icon="lu:receipt" :text="range ? t('transactions.emptyPeriod') : t('transactions.empty')">
      <template #actions><Button :size="buttonSize" @click="emit('add')">{{ t('transactions.addFirst') }}</Button></template>
    </EmptyState>
    <div v-else class="list">
      <Row
        v-for="transaction in transactions"
        :key="transaction.id"
        class="transaction-row"
        as="button"
        type="button"
        :disabled="budget.busy.value"
        @click="emit('edit', transaction)"
        :list="touch ? 'two-line' : false"
        wrap
        :data-transaction-id="transaction.id"
      >
        <span v-if="!touch" class="journal-date">{{ displayDay(transaction.date) }}</span>
        <div class="transaction-content">
          <div class="row-title-line">
            <span class="row-title">{{ title(transaction) }}</span>
            <span class="amount" :class="transaction.kind">{{ displayAmount(transaction) }}</span>
          </div>
          <span class="row-meta">{{ metadata(transaction) }}</span>
        </div>
      </Row>
    </div>
  </section>
</template>

<style scoped>
.section {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

h2 {
  margin: 0;
}

h2 {
  color: var(--gray-12);
  font-size: var(--font-size-lg);
  font-weight: var(--font-weight-semibold);
}

.list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
  gap: 8px;
}

.transaction-content {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
  gap: 4px;
}

.row-title-line {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.row-title {
  flex-grow: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--gray-12);
  font-weight: var(--font-weight-medium);
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: start;
}

.row-meta {
  text-align: start;
  color: var(--gray-11);
  font-size: var(--font-size-sm);
  overflow-wrap: anywhere;
}

.amount {
  flex-shrink: 0;
  font-variant-numeric: tabular-nums;
  font-size: var(--font-size-sm);
  font-weight: var(--font-weight-medium);
  overflow-wrap: anywhere;
}

.journal { container-type: inline-size; min-width: 0; gap: var(--space-2); }
.journal h2 { padding-block-start: var(--space-2); line-height: var(--line-height-tight); padding-inline: var(--space-2); font-size: var(--font-size-md); }
.journal-count, .journal-date { color: var(--gray-11); font-weight: var(--font-weight-normal); }
.journal-date { flex: 0 0 4.5em; font-variant-numeric: tabular-nums; text-align: start; }
.journal .list { gap: 0; border-block-start: 1px solid var(--gray-6); }
.journal .transaction-content { gap: 0; }
.journal .row-title-line { display: grid; grid-template-columns: minmax(0, 1fr) auto; }
.journal .amount { max-width: 100%; text-align: end; }
.amount.income { color: var(--success-11); }
.amount.expense { color: var(--danger-11); }

@container (min-width: 608px) {
  .journal .transaction-content {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(8em, auto);
    align-items: baseline;
    column-gap: 16px;
  }
  .journal .row-title-line { display: contents; }
  .journal .row-title { grid-area: 1 / 1; }
  .journal .row-meta { grid-area: 1 / 2; }
  .journal .amount { grid-area: 1 / 3; }
}
.touch .list { gap: 0; }
.touch .transaction-content { width: 100%; align-items: stretch; }
.touch .row-title-line { display: grid; grid-template-columns: minmax(0, 1fr) fit-content(48%); }
.touch .row-title { white-space: normal; overflow-wrap: anywhere; }
.touch .amount { text-align: end; }

</style>

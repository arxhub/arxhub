<script setup lang="ts">
import { Button, EmptyState, Icon, Row, SearchField } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction } from '../model'
import {
  accountCurrency,
  type DateRange,
  displayDay,
  indexJournal,
  searchJournal,
  type TransactionFilter,
  transactionAmount,
  visibleTransactions,
} from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'
import JournalFilters from './JournalFilters.vue'
import MobileTransactionHistory from './MobileTransactionHistory.vue'

const props = defineProps<{
  month: string
  embedded?: boolean
  searching?: boolean
  range?: DateRange | null
  currency?: string
  filter?: TransactionFilter
}>()
const emit = defineEmits<{
  add: []
  edit: [transaction: BudgetTransaction]
}>()

const { budget } = useBudgetUi()
const view = budgetView(budget)
const touch = useShellFrame() === 'mobile'
const filterLabel = computed(() => {
  if (props.filter?.accountId && view.wallet.value?.id !== props.filter.accountId) return accountName(props.filter.accountId)
  if (props.filter?.categoryId !== undefined) return categoryName(props.filter.categoryId)
  return ''
})
const journal = computed(() => view.activeJournal)
const currencies = computed(() => [...new Set(budget.data.value.accounts.map((account) => account.currency))])
const filtered = computed(() => Boolean(journal.value.query.trim() || Object.keys(journal.value.filter).length))
const filterNames = computed(() => {
  const { kind, categoryId, currency } = journal.value.filter
  return [kind && t(`common.${kind}`), categoryId !== undefined && categoryName(categoryId), currency].filter(Boolean)
})
const scopedEntries = computed(() =>
  visibleTransactions(
    budget.data.value,
    props.month,
    props.currency,
    {
      ...journal.value.filter,
      ...props.filter,
    },
    props.range,
  ),
)
const searchIndex = computed(() => indexJournal(scopedEntries.value, budget.data.value, props.filter?.accountId))
const transactions = computed(() => (journal.value.query.trim() ? searchJournal(searchIndex.value, journal.value.query) : scopedEntries.value))

const criteriaLabel = computed(() => {
  const query = journal.value.query.trim()
  const summary = touch ? (!props.searching && query ? `«${query}»` : '') : t('transactions.found', { count: transactions.value.length })
  return [summary, ...filterNames.value].filter(Boolean)
})

function resetJournal() {
  journal.value.query = ''
  journal.value.filter = {}
}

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

function metadata(entry: BudgetTransaction) {
  const parts: { text: string; destination?: boolean }[] = []
  if (entry.time) parts.push({ text: entry.time })
  if (entry.kind === 'transfer' && entry.toAccountId) {
    parts.push({ text: accountName(entry.accountId) }, { text: accountName(entry.toAccountId), destination: true })
  } else {
    if (!props.filter?.accountId) parts.push({ text: accountName(entry.accountId) })
    if (entry.title || entry.note) parts.push({ text: categoryName(entry.categoryId) })
  }
  return [...parts, ...details(entry).map((text) => ({ text, destination: false }))]
}
</script>

<template>
  <section class="section" :class="{ touch, journal: !touch }" data-testid="budget-transactions" :aria-labelledby="embedded || touch ? undefined : 'budget-transactions-heading'" :aria-label="embedded || touch ? t('transactions.title') : undefined">
    <div v-if="!embedded && !touch" class="section-head">
      <div>
        <h2 id="budget-transactions-heading">{{ t('transactions.title') }}<template v-if="filterLabel"> <Icon name="lu:dot" :size="14" /> {{ filterLabel }}</template><span class="journal-count"> <Icon name="lu:dot" :size="14" /> {{ transactions.length }}</span></h2>
      </div>
    </div>

    <div class="journal-tools">
      <slot v-if="$slots.period" name="period" />
      <h2 v-else-if="touch && (filtered || !embedded)" aria-live="polite">{{ t('transactions.found', { count: transactions.length }) }}</h2>
      <h2 v-else-if="touch">{{ t('transactions.title') }}<span class="journal-count"> <Icon name="lu:dot" :size="14" /> {{ transactions.length }}</span></h2>
      <SearchField v-else v-model="journal.query" :placeholder="t('transactions.search')" :aria-label="t('transactions.search')" />
      <JournalFilters v-model="journal.filter" :context="filter" :categories="budget.data.value.categories" :currencies="currencies" />
    </div>
    <slot name="summary" />
    <span v-if="$slots.period && filtered" class="journal-count" aria-live="polite">{{ t('transactions.found', { count: transactions.length }) }}</span>
    <div v-if="filtered && criteriaLabel.length" class="filter-status">
      <span role="status"><template v-for="(label, index) in criteriaLabel" :key="index"><Icon v-if="index" name="lu:dot" :size="14" /> {{ label }} </template></span>
      <Button variant="ghost" @click="resetJournal">{{ t('transactions.reset') }}</Button>
    </div>
    <EmptyState v-if="!transactions.length && filtered" icon="lu:search" :text="t('transactions.noMatches')" />
    <EmptyState v-else-if="transactions.length === 0" icon="lu:receipt" :text="range ? t('transactions.emptyPeriod') : t('transactions.empty')">
      <template v-if="!touch" #actions><Button @click="emit('add')">{{ t('transactions.addFirst') }}</Button></template>
    </EmptyState>
    <MobileTransactionHistory v-else-if="touch" :transactions="transactions" :show-month="!embedded || (!!range && range.start.slice(0, 7) !== range.end.slice(0, 7))" :account-id="filter?.accountId" @edit="emit('edit', $event)" />
    <div v-else class="list" :class="{ checkable: !!$slots.check }">
      <template v-for="transaction in transactions" :key="transaction.id">
        <span v-if="$slots.check" class="check"><slot name="check" :transaction="transaction" :label="title(transaction)" /></span>
        <Row
          class="transaction-row"
          as="button"
          type="button"
          :disabled="budget.busy.value"
          @click="emit('edit', transaction)"
          wrap
          :data-transaction-id="transaction.id"
        >
          <span class="journal-date">{{ displayDay(transaction.date) }}</span>
          <div class="transaction-content">
            <div class="row-title-line">
              <span class="row-title">{{ title(transaction) }}</span>
              <span class="amount" :class="transaction.kind">{{ transactionAmount(transaction, accountCurrency(budget.data.value, transaction.accountId), filter?.accountId) }}</span>
            </div>
            <span class="row-meta">
              <slot name="meta" :transaction="transaction"><template v-for="(part, index) in metadata(transaction)" :key="index">
                <Icon v-if="part.destination" name="lu:arrow-right" :size="14" :aria-label="t('transaction.toAccount')" />
                <Icon v-else-if="index" name="lu:dot" :size="14" /> {{ part.text }}
              </template></slot>
            </span>
          </div>
        </Row>
      </template>
    </div>
  </section>
</template>

<style scoped>
.section {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.journal-tools { display: flex; align-items: center; min-width: 0; gap: var(--space-2); }
.journal-tools > :first-child { flex: 1; min-width: 0; }
.touch { min-width: 0; gap: var(--space-2); }
.touch .journal-tools {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  align-items: stretch;
  gap: 0;
  margin-inline: calc(-1 * var(--size-xs-half));
  min-height: var(--size-xl);
}
.touch .journal-tools h2 { align-self: center; padding-inline: var(--size-xs-half); font-size: var(--font-size-md); overflow-wrap: anywhere; }
.touch .journal-tools h2:has(button) { align-self: stretch; padding: 0; }
.touch .journal-tools > :deep(button) {
  justify-content: start;
  height: auto;
  padding-inline: var(--size-xs-half);
  white-space: normal;
  overflow-wrap: anywhere;
}
.touch .journal-tools > :deep(.filter-trigger > :first-child) { order: 1; margin-inline-start: auto; }
.filter-status { display: flex; justify-content: space-between; align-items: center; gap: var(--space-2); color: var(--gray-11); font-size: var(--font-size-sm); }
.section :deep(.lucide-dot), .journal-count :deep(svg), .row-meta :deep(svg) { display: inline-block; vertical-align: middle; }
.filter-status span { overflow-wrap: anywhere; min-width: 0; }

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
.journal .list.checkable { display: grid; grid-template-columns: auto minmax(0, 1fr); column-gap: 4px; }
.check { display: grid; }
.checkable .transaction-row:focus-visible { outline-offset: -2px; }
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
</style>

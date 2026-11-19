<script setup lang="ts">
import { Icon, Row } from '@arxhub/uikit/core'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction } from '../model'
import { displayDay, money, transactionAmount } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'

const props = defineProps<{ transactions: BudgetTransaction[]; accountId?: string; showMonth?: boolean }>()
defineEmits<{ edit: [transaction: BudgetTransaction] }>()
const { budget } = useBudgetUi()
const accounts = computed(() => new Map(budget.data.value.accounts.map((account) => [account.id, account])))
const categories = computed(() => new Map(budget.data.value.categories.map((category) => [category.id, category])))
const days = computed(() =>
  Array.from(
    Map.groupBy(props.transactions, (entry) => entry.date),
    ([date, entries]) => {
      const net = new Map<string, number>()
      for (const entry of entries) {
        if (entry.kind === 'transfer') continue
        const currency = accounts.value.get(entry.accountId)!.currency
        net.set(currency, (net.get(currency) ?? 0) + (entry.kind === 'income' ? entry.amount : -entry.amount))
      }
      const rows = entries.map((entry) => ({ entry, category: categories.value.get(entry.categoryId ?? '') }))
      return { date, label: displayDay(date, { day: 'numeric', month: 'long' }), rows, net }
    },
  ),
)
function accountName(id: string | null) {
  return (id && accounts.value.get(id)?.name) || t('common.unknownAccount')
}
</script>

<template>
  <div class="history">
    <section v-for="day in days" :key="day.date" class="day" :data-day="day.date">
      <header class="day-head">
        <h3 :aria-label="day.label">
          <time :datetime="day.date"><strong>{{ displayDay(day.date, { day: 'numeric' }) }}</strong>{{ displayDay(day.date, showMonth ? { month: 'short' } : { weekday: 'short' }) }}</time>
        </h3>
      </header>
      <Row v-for="{ entry, category } in day.rows" :key="entry.id" class="transaction" as="button" type="button" list wrap
        :data-transaction-id="entry.id" :disabled="budget.busy.value" @click="$emit('edit', entry)">
        <span class="entry">
          <span class="entry-head">
            <span class="row-title">
              <Icon v-if="!entry.title && !entry.note && entry.kind !== 'transfer'" class="category-icon" :name="category?.icon || 'lu:tag'" :size="16" :style="{ color: `var(--${category?.tone ?? 'gray'}-11, var(--gray-11))` }" />
              {{ entry.title || entry.note || (entry.kind === 'transfer' ? t('common.transfer') : category?.name ?? t('common.uncategorized')) }}
            </span>
            <span class="amount" :class="entry.kind">{{ transactionAmount(entry, accounts.get(entry.accountId)!.currency, accountId) }}</span>
          </span>
          <span class="entry-details">
            <span v-if="entry.kind === 'transfer'" class="row-meta">{{ accountName(entry.accountId) }} <Icon name="lu:arrow-right" :size="14" :aria-label="t('transaction.toAccount')" /> {{ accountName(entry.toAccountId) }}</span>
            <span v-else class="metadata">
              <span v-if="entry.title || entry.note" class="row-meta"><Icon class="category-icon" :name="category?.icon || 'lu:tag'" :size="16" :style="{ color: `var(--${category?.tone ?? 'gray'}-11, var(--gray-11))` }" />{{ category?.name ?? t('common.uncategorized') }}</span>
              <span v-if="!accountId" class="account-meta"><Icon name="lu:wallet" :size="14" /> {{ accountName(entry.accountId) }}</span>
            </span>
            <time v-if="entry.time" :datetime="entry.time">{{ entry.time }}</time>
          </span>
        </span>
      </Row>
      <div v-if="day.rows.length > 1 && day.net.size === 1" class="day-net">
        <span>{{ t('summary.dayTotal') }}</span>
        <span v-for="[currency, amount] in day.net" :key="currency">{{ amount > 0 ? '+' : '' }}{{ money(amount, currency) }}</span>
      </div>
    </section>
  </div>
</template>

<style scoped>
.history { display: grid; min-width: 0; gap: var(--space-2); margin-inline: calc(-1 * var(--size-xs-half)); }
.day { display: grid; grid-template-columns: max-content minmax(0, 1fr); }
/* The date labels the day. A tap on it belongs to the first transaction underneath. */
.day-head {
  grid-area: 1 / 1;
  align-self: center;
  z-index: 1;
  pointer-events: none;
  min-width: var(--size-md);
  margin-inline-start: var(--size-xs-half);
  color: var(--gray-11);
  background: var(--gray-3);
  border-radius: var(--radius-xs);
}
.day-head h3 { margin: 0; font-weight: var(--font-weight-normal); }
.day-head time { display: grid; justify-items: center; padding: calc(var(--space-2) / 2); font-size: var(--font-size-xs); line-height: var(--line-height-tight); }
.day-head strong { color: var(--gray-12); font-size: var(--font-size-lg); font-weight: var(--font-weight-medium); font-variant-numeric: tabular-nums; }
.day > .transaction { grid-column: 1 / -1; display: grid; grid-template-columns: subgrid; column-gap: 0; align-items: center; }
.day-head + .transaction { grid-row: 1; }
.day-net, .entry-details { color: var(--gray-11); font-size: var(--font-size-sm); }
.day-net { grid-column: 1 / -1; display: flex; justify-content: end; gap: var(--space-2); flex-wrap: wrap; margin-inline: var(--size-xs-half); font-variant-numeric: tabular-nums; }
.entry { grid-column: 2; margin-inline-start: var(--size-xs-half); display: grid; min-width: 0; gap: 4px; text-align: start; line-height: var(--line-height-tight); overflow-wrap: anywhere; }
.entry-head { display: grid; align-items: baseline; gap: var(--space-2); grid-template-columns: minmax(0, 1fr) fit-content(48%); }
.row-title, .amount { font-weight: var(--font-weight-medium); }
.row-title :deep(svg), .row-title :deep(.icon-glyph) { vertical-align: text-bottom; color: var(--gray-11); }
.amount { text-align: end; font-variant-numeric: tabular-nums; }
.income { color: var(--success-11); }
.expense { color: var(--danger-11); }
.entry-details { display: flex; align-items: baseline; gap: var(--space-2); }
.entry-details time { margin-inline-start: auto; flex: none; font-variant-numeric: tabular-nums; }
.metadata, .row-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
.account-meta { display: inline-flex; align-items: center; gap: 4px; min-width: 0; }
</style>

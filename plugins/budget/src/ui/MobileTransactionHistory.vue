<script setup lang="ts">
import { Icon, Row } from '@arxhub/uikit/core'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction } from '../model'
import { displayDay, money, transactionAmount } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'

const props = defineProps<{ transactions: BudgetTransaction[]; accountId?: string }>()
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
      return { date, rows, net }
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
        <h3><time :datetime="day.date">{{ displayDay(day.date, { day: 'numeric', month: 'long' }) }}</time></h3>
        <div v-if="day.rows.length > 1 && day.net.size" class="day-net" :aria-label="t('summary.netCalculation')">
          <span v-for="[currency, amount] in day.net" :key="currency">{{ amount > 0 ? '+' : '' }}{{ money(amount, currency) }}</span>
        </div>
      </header>
      <Row v-for="{ entry, category } in day.rows" :key="entry.id" as="button" type="button" list wrap
        :data-transaction-id="entry.id" :disabled="budget.busy.value" @click="$emit('edit', entry)">
        <span class="entry">
          <span class="entry-head">
            <span class="row-title">
              <Icon v-if="!entry.title && !entry.note && entry.kind !== 'transfer'" :name="category?.icon || 'lu:tag'" :size="16" />
              {{ entry.title || entry.note || (entry.kind === 'transfer' ? t('common.transfer') : category?.name ?? t('common.uncategorized')) }}
            </span>
            <span class="amount" :class="entry.kind">{{ transactionAmount(entry, accounts.get(entry.accountId)!.currency, accountId) }}</span>
          </span>
          <span class="entry-details">
            <span v-if="entry.kind === 'transfer'" class="row-meta"><Icon name="lu:arrow-left-right" :size="16" />{{ accountName(entry.accountId) }} → {{ accountName(entry.toAccountId) }}</span>
            <span v-else class="metadata">
              <span v-if="entry.title || entry.note" class="row-meta"><Icon :name="category?.icon || 'lu:tag'" :size="16" />{{ category?.name ?? t('common.uncategorized') }}</span>
              <span v-if="!accountId">{{ accountName(entry.accountId) }}</span>
            </span>
            <time v-if="entry.time" :datetime="entry.time">{{ entry.time }}</time>
          </span>
        </span>
      </Row>
    </section>
  </div>
</template>

<style scoped>
.history, .day { display: grid; min-width: 0; }
.history { margin-inline: calc(-1 * var(--size-xs-half)); }
.day { grid-template-columns: minmax(0, 1fr); }
.day-head, .entry-head { display: flex; justify-content: space-between; align-items: baseline; gap: var(--space-2); }
.day-head { flex-wrap: wrap; padding: calc(var(--space-2) / 2) var(--size-xs-half); background: var(--gray-3); }
.day-head h3 { margin: 0; color: var(--gray-11); font-size: var(--font-size-sm); font-weight: var(--font-weight-medium); }
.day-net, .entry-details { color: var(--gray-11); font-size: var(--font-size-sm); }
.day-net { display: grid; margin-inline-start: auto; min-width: 0; overflow-wrap: anywhere; text-align: end; font-variant-numeric: tabular-nums; }
.entry { display: grid; width: 100%; min-width: 0; gap: 4px; text-align: start; line-height: var(--line-height-tight); overflow-wrap: anywhere; }
.entry-head { display: grid; grid-template-columns: minmax(0, 1fr) fit-content(48%); }
.row-title, .amount { font-weight: var(--font-weight-medium); }
.row-title :deep(svg), .row-title :deep(.icon-glyph) { vertical-align: text-bottom; color: var(--gray-11); }
.amount { text-align: end; font-variant-numeric: tabular-nums; }
.income { color: var(--success-11); }
.expense { color: var(--danger-11); }
.entry-details { display: flex; align-items: baseline; gap: var(--space-2); }
.entry-details time { margin-inline-start: auto; flex: none; font-variant-numeric: tabular-nums; }
.metadata, .row-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
.metadata > :not(:first-child)::before { content: '·'; margin-inline-end: 4px; }
</style>

<script setup lang="ts">
import { Button, EmptyState, Icon, Row } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { money, visibleTransactions } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

defineProps<{ glance?: boolean; report?: boolean }>()
const { budget, convertAmount } = useBudgetUi()
const view = budgetView(budget)
const { wallet, month, range, statistic, statisticCurrency } = view
const { data } = budget
const desktop = useShellFrame() === 'desktop'
const activity = computed(() => {
  const accountCurrencies = new Map(data.value.accounts.map((account) => [account.id, account.currency]))
  const entries = visibleTransactions(
    data.value,
    month.value,
    desktop && statistic.value ? statisticCurrency.value : undefined,
    { accountId: wallet.value?.id },
    range.value,
  )
    .filter((entry) => entry.kind !== 'transfer')
    .map((entry) => ({
      kind: entry.kind,
      categoryId: entry.categoryId,
      currency: accountCurrencies.get(entry.accountId)!,
      amount: entry.amount,
    }))
  if (desktop) return { entries, currencies: view.currencies.value, estimated: false }

  const codes = new Set(entries.map((entry) => entry.currency))
  const target = codes.size === 1 ? entries[0].currency : view.reportingCurrency.value
  if (!target) return { entries: [], currencies: [], estimated: false }
  const converted = []
  let income = 0
  let expense = 0
  for (const entry of entries) {
    const amount = entry.currency === target ? entry.amount : convertAmount?.(entry.amount, entry.currency, target)
    if (amount === undefined || !Number.isSafeInteger(entry.kind === 'income' ? income + amount : expense + amount)) {
      // Without a common valuation, frequency is the comparable measure across wallets.
      return { entries: entries.map((item) => ({ ...item, amount: 1, currency: '' })), currencies: [''], estimated: false }
    }
    if (entry.kind === 'income') income += amount
    else expense += amount
    converted.push({ ...entry, amount, currency: target })
  }
  return { entries: converted, currencies: [target], estimated: codes.size > 1 }
})
function displayAmount(amount: number, currency: string, sign = '') {
  if (!currency) return t('summary.operationCount', { count: amount })
  return (activity.value.estimated ? '≈ ' : '') + sign + money(amount, currency)
}
const totals = computed(() =>
  activity.value.currencies.map((currency) => {
    const entries = activity.value.entries.filter((entry) => entry.currency === currency)
    return {
      currency,
      income: entries.filter((entry) => entry.kind === 'income').reduce((sum, entry) => sum + entry.amount, 0),
      expense: entries.filter((entry) => entry.kind === 'expense').reduce((sum, entry) => sum + entry.amount, 0),
    }
  }),
)
const categories = computed(() => {
  const groups = new Map<string, { categoryId: string | null; currency: string; amount: number }>()
  for (const entry of activity.value.entries.filter((entry) => entry.kind === (statistic.value ?? 'expense'))) {
    const currency = entry.currency
    const key = JSON.stringify([entry.categoryId, currency])
    const group = groups.get(key) ?? { categoryId: entry.categoryId, currency, amount: 0 }
    group.amount += entry.amount
    groups.set(key, group)
  }
  return [...groups.values()]
    .sort((a, b) => b.amount - a.amount)
    .map((group) => {
      const category = data.value.categories.find((item) => item.id === group.categoryId)
      return { ...group, category, tone: category?.tone ?? 'gray' }
    })
})
function segmentsFor(currency: string) {
  const ranked = categories.value.filter((group) => group.currency === currency && group.amount > 0)
  const limit = ranked.length > 4 ? 3 : 4
  const segments = ranked.slice(0, limit).map(({ tone, amount }) => ({ tone, amount }))
  const rest = ranked.slice(limit).reduce((sum, group) => sum + group.amount, 0)
  if (rest) segments.push({ tone: 'gray', amount: rest })
  return segments
}
function share(amount: number, currency: string) {
  const total = categories.value.filter((entry) => entry.currency === currency).reduce((sum, entry) => sum + entry.amount, 0)
  return t('summary.share', { percent: total ? Math.round((amount / total) * 100) : 0 })
}
</script>
<template>
  <section class="summary" :class="{ overview: !statistic, mobile: !desktop }">
    <template v-if="statistic">
      <Button v-if="desktop" class="back" variant="ghost" icon="lu:arrow-left" @click="view.statistic.value = null">{{ t('screen.back') }}</Button>
      <h2 v-if="desktop">{{ statistic === 'income' ? t('summary.incomeStats') : t('summary.expenseStats') }}</h2>
    </template>
    <div v-else-if="glance" class="glance">
      <Button v-for="total in totals" :key="total.currency" class="category-chart" variant="ghost" block
        data-budget-link="chart" :aria-label="t('summary.totals')"
        :aria-description="t('summary.incomes') + ' ' + displayAmount(total.income, total.currency) + ', ' + t('summary.expenses') + ' ' + displayAmount(total.expense, total.currency)"
        @click="view.reportOpen.value = true">
        <span class="flow-labels"><span>{{ t('summary.incomes') }}</span><span>{{ t('summary.expenses') }}</span></span>
        <span class="flow-values"><span>{{ displayAmount(total.income, total.currency) }}</span><span>{{ displayAmount(total.expense, total.currency) }}</span></span>
        <span v-if="total.expense" class="segments" aria-hidden="true">
          <span v-for="(segment, index) in segmentsFor(total.currency)" :key="index" :style="{ flexGrow: segment.amount, backgroundColor: `var(--${segment.tone}-9, var(--gray-9))` }" />
        </span>
        <span v-else class="empty-chart">{{ t('summary.totals') }} <Icon name="lu:chevron-right" :size="16" /></span>
      </Button>
    </div>
    <template v-else>
      <section v-for="total in totals" :key="total.currency" class="currency-summary period-summary" :aria-label="t('summary.periodTotals')">
        <h2>{{ !total.currency ? t('summary.byCount') : t('summary.periodTotals') }}<template v-if="desktop && totals.length > 1"> <Icon name="lu:dot" :size="14" /> {{ total.currency }}</template></h2>
        <div class="monthly">
          <div class="period-actions">
            <Row v-for="kind in (['income', 'expense'] as const)" :key="kind" as="button" type="button"
              :data-budget-link="kind + total.currency" @click="view.showStatistics(kind, desktop ? total.currency : undefined)">
              <span class="name">{{ t(kind === 'income' ? 'common.income' : 'summary.expenses') }}
                <Icon class="detail-arrow" name="lu:chevron-right" :size="14" />
              </span>
              <span class="amount" :class="total[kind] ? kind : undefined">{{ displayAmount(total[kind], total.currency, total[kind] ? (kind === 'income' ? '+' : '−') : '') }}</span>
            </Row>
          </div>
          <div v-if="total.currency" class="period-net">
            <Row plain flush>
              <span class="name">{{ t('summary.netCalculation') }}</span>
              <span class="amount" :class="{ positive: total.income > total.expense, negative: total.income < total.expense }">{{ displayAmount(total.income - total.expense, total.currency, total.income > total.expense ? '+' : '') }}</span>
            </Row>
          </div>
        </div>
      </section>
    </template>
    <template v-if="statistic || report">
      <h2 v-if="report">{{ t('summary.expenseStats') }}</h2>
      <EmptyState v-if="!categories.length" icon="lu:chart-pie" :text="report ? t('summary.noExpenses') : range ? t('summary.noPeriodActivity') : t('summary.noActivity')" />
      <div v-else class="category-list">
        <Row v-for="entry in categories" :key="`${entry.categoryId}:${entry.currency}`" as="button" type="button" list :data-budget-link="JSON.stringify([entry.categoryId, entry.currency])" @click="view.showTransactions({ kind: statistic ?? 'expense', categoryId: entry.categoryId, ...(desktop ? { currency: entry.currency } : {}) })">
          <Icon :name="entry.category?.icon || 'lu:tag'" :size="16" :style="{ color: `var(--${entry.tone}-11, var(--gray-11))` }" />
          <span class="name">{{ entry.category?.name ?? t(entry.categoryId === null ? 'common.uncategorized' : 'common.unknownCategory') }}</span>
          <span class="muted">{{ share(entry.amount, entry.currency) }}</span>
          <span class="amount">{{ displayAmount(entry.amount, entry.currency) }}</span>
        </Row>
      </div>
    </template>
  </section>
</template>
<style scoped>
.summary { display: flex; flex-direction: column; align-items: stretch; gap: 16px; min-width: 0; }
.currency-summary { display: flex; flex-direction: column; gap: 16px; }
.overview, .summary.mobile { gap: var(--space-2); }
.period-summary { gap: var(--space-2); padding: var(--space-2); }
.summary:not(.mobile) .period-summary, .summary:not(.mobile) .period-net { border-block-start: 1px solid var(--gray-6); }
.period-summary .period-actions { margin-inline: calc(-1 * var(--space-2)); }
.period-summary h2 { line-height: var(--line-height-tight); }
.period-summary .name { display: flex; align-items: center; gap: 4px; }
.detail-arrow { flex-shrink: 0; color: var(--gray-11); }
.period-net { margin-block-start: 4px; padding-block-start: var(--space-2); }
.period-net .name, .period-net .amount { color: var(--gray-12); font-weight: var(--font-weight-semibold); }
.period-summary .income, .period-net .positive { color: var(--success-11); }
.period-summary .expense, .period-net .negative { color: var(--danger-11); }
h2 { margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-semibold); color: var(--gray-12); }
.muted { color: var(--gray-11); font-size: var(--font-size-sm); }
.name { flex: 1; min-width: 0; overflow-wrap: anywhere; text-align: start; }
.amount { font-variant-numeric: tabular-nums; font-size: var(--font-size-sm); text-align: end; overflow-wrap: anywhere; }
.mobile .period-summary { padding: 0 0 var(--space-2); }
.mobile .period-summary h2 { margin-inline: calc(-1 * var(--size-xs-half)); padding: var(--space-2) var(--size-xs-half); background: var(--gray-3); }
.category-list { display: contents; }
.mobile .category-list { display: block; }
.mobile .period-actions, .mobile .category-list { margin-inline: calc(-1 * var(--size-xs-half)); }
.mobile .period-summary .income, .mobile .period-net .positive { color: var(--success-12); }
.glance { display: grid; min-width: 0; margin-inline: calc(-1 * var(--size-xs-half)); }
.flow-labels, .flow-values { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: var(--size-xs-half); text-align: start; }
.flow-labels { font-weight: var(--font-weight-normal); }
.flow-labels, .empty-chart { color: var(--gray-11); font-size: var(--font-size-sm); }
.flow-values { white-space: normal; color: var(--gray-12); font-size: var(--font-size-md); font-weight: var(--font-weight-medium); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.category-chart { flex-direction: column; align-items: stretch; justify-content: center; gap: 4px; height: auto; min-height: var(--size-xl); padding: var(--space-2) var(--size-xs-half); border: 0; line-height: var(--line-height-tight); }
.category-chart:focus-visible { outline-offset: -2px; }
.segments { display: flex; gap: 2px; height: var(--space-2); overflow: hidden; border-radius: var(--radius-xs); }
.empty-chart { display: flex; align-items: center; gap: var(--space-2); }
.segments > span { flex-basis: 0; }
</style>

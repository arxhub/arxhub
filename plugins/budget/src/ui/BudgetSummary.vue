<script setup lang="ts">
import { Button, EmptyState, Icon, Row } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed, useId } from 'vue'
import { t } from '../i18n/messages'
import { money, visibleTransactions } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'

import { budgetView } from './budget-view'
import MobileBalanceCurrency from './MobileBalanceCurrency.vue'

const legendId = useId()
const props = defineProps<{ glance?: boolean }>()
const { budget } = useBudgetUi()
const view = budgetView(budget)
const { wallet, month, range, statistic, statisticCurrency } = view
const { data } = budget
const desktop = useShellFrame() === 'desktop'
const accounts = computed(() => (wallet.value ? [wallet.value] : data.value.accounts))
const transactions = computed(() =>
  visibleTransactions(
    data.value,
    month.value,
    wallet.value?.currency || (props.glance ? view.displayCurrency.value : statistic.value ? statisticCurrency.value : ''),
    { accountId: wallet.value?.id },
    range.value,
  ),
)
const totals = computed(() =>
  [...new Set(accounts.value.map((account) => account.currency))].map((currency) => {
    const entries = transactions.value.filter(
      (entry) => data.value.accounts.find((account) => account.id === entry.accountId)?.currency === currency,
    )
    return {
      currency,
      income: entries.filter((entry) => entry.kind === 'income').reduce((sum, entry) => sum + entry.amount, 0),
      expense: entries.filter((entry) => entry.kind === 'expense').reduce((sum, entry) => sum + entry.amount, 0),
    }
  }),
)
const categories = computed(() => {
  const groups = new Map<string, { categoryId: string | null; currency: string; amount: number }>()
  for (const entry of transactions.value.filter((entry) => entry.kind === (props.glance ? 'expense' : statistic.value))) {
    const currency = data.value.accounts.find((account) => account.id === entry.accountId)?.currency ?? ''
    const key = JSON.stringify([entry.categoryId, currency])
    const group = groups.get(key) ?? { categoryId: entry.categoryId, currency, amount: 0 }
    group.amount += entry.amount
    groups.set(key, group)
  }
  return [...groups.values()].sort((a, b) => b.amount - a.amount)
})
const currentTotal = computed(() => totals.value.find((total) => total.currency === view.displayCurrency.value))
const segments = computed(() => {
  const ranked = categories.value.filter((group) => group.amount > 0)
  const limit = ranked.length > 4 ? 3 : 4
  const segments = ranked.slice(0, limit).map((group) => {
    const category = data.value.categories.find((item) => item.id === group.categoryId)
    return { name: categoryName(group.categoryId), tone: category?.tone ?? 'gray', amount: group.amount }
  })
  const rest = ranked.slice(limit).reduce((sum, group) => sum + group.amount, 0)
  if (rest) segments.push({ name: t('summary.otherCategories'), tone: 'gray', amount: rest })
  return segments
})
function categoryName(id: string | null) {
  return id === null
    ? t('common.uncategorized')
    : (data.value.categories.find((category) => category.id === id)?.name ?? t('common.unknownCategory'))
}
function share(amount: number, currency: string) {
  const total = categories.value.filter((entry) => entry.currency === currency).reduce((sum, entry) => sum + entry.amount, 0)
  return t('summary.share', { percent: Math.round((amount / total) * 100) })
}
</script>
<template>
  <section class="summary" :class="{ overview: !statistic, mobile: !desktop }">
    <template v-if="statistic">
      <Button v-if="desktop" class="back" variant="ghost" icon="lu:arrow-left" @click="view.statistic.value = null">{{ t('screen.back') }}</Button>
      <h2 v-if="desktop">{{ statistic === 'income' ? t('summary.incomeStats') : t('summary.expenseStats') }}</h2>
      <EmptyState v-if="!categories.length" icon="lu:chart-pie" :text="range ? t('summary.noPeriodActivity') : t('summary.noActivity')" />
      <div v-else class="category-list">
        <Row v-for="entry in categories" :key="`${entry.categoryId}:${entry.currency}`" as="button" type="button" icon="lu:tag" list :data-budget-link="JSON.stringify([entry.categoryId, entry.currency])" @click="view.showTransactions({ kind: statistic, categoryId: entry.categoryId, currency: entry.currency })">
          <span class="name">{{ categoryName(entry.categoryId) }}</span>
          <span class="muted">{{ share(entry.amount, entry.currency) }}</span>
          <span class="amount">{{ money(entry.amount, entry.currency) }}</span>
        </Row>
      </div>
    </template>
    <div v-else-if="glance && currentTotal" class="glance">
      <div class="flow-line">
        <dl class="flows">
          <div><dt>{{ t('summary.incomes') }}</dt><dd>{{ money(currentTotal.income, currentTotal.currency) }}</dd></div>
          <div><dt>{{ t('summary.expenses') }}</dt><dd>{{ money(currentTotal.expense, currentTotal.currency) }}</dd></div>
        </dl>
        <MobileBalanceCurrency v-if="view.currencies.value.length > 1" activity />
      </div>
      <Button v-if="segments.length" class="category-chart" variant="ghost" block data-budget-link="category-chart"
        :aria-describedby="legendId" :aria-label="t('summary.chart', { currency: currentTotal.currency })" @click="view.showStatistics('expense', currentTotal.currency)">
        <span class="segments" aria-hidden="true">
          <span v-for="(segment, index) in segments" :key="index" :style="{ flexGrow: segment.amount, backgroundColor: `var(--${segment.tone}-9, var(--gray-9))` }" />
        </span>
        <span :id="legendId" class="chart-caption">
          <span v-for="(segment, index) in segments" :key="index" class="legend-item"><i :style="{ backgroundColor: `var(--${segment.tone}-9, var(--gray-9))` }" />{{ segment.name }} · {{ share(segment.amount, currentTotal.currency) }}</span>
        </span>
      </Button>
    </div>
    <template v-else>
        <section v-for="total in totals" :key="total.currency" class="currency-summary period-summary" :aria-label="t('summary.periodTotals')">
        <h2>{{ !desktop ? total.currency : t('summary.periodTotals') }}<template v-if="desktop && totals.length > 1"> · {{ total.currency }}</template></h2>
        <div class="monthly">
          <div class="period-actions">
            <Row v-for="kind in (['income', 'expense'] as const)" :key="kind" as="button" type="button"
              :data-budget-link="kind + total.currency" @click="view.showStatistics(kind, total.currency)">
              <span class="name">{{ t(kind === 'income' ? 'common.income' : 'summary.expenses') }}
                <Icon class="detail-arrow" name="lu:chevron-right" :size="14" />
              </span>
              <span class="amount" :class="total[kind] ? kind : undefined">{{ total[kind] ? (kind === 'income' ? '+' : '−') : '' }}{{ money(total[kind], total.currency) }}</span>
            </Row>
          </div>
          <div class="period-net">
            <Row plain flush>
              <span class="name">{{ t('summary.netCalculation') }}</span>
              <span class="amount" :class="{ positive: total.income > total.expense, negative: total.income < total.expense }">{{ total.income > total.expense ? '+' : '' }}{{ money(total.income - total.expense, total.currency) }}</span>
            </Row>
          </div>
        </div>
        </section>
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
.glance { display: grid; min-width: 0; margin-bottom: var(--space-2); }
.flow-line { display: flex; align-items: center; gap: var(--space-2); flex-wrap: wrap; }
.flows { flex: 1 1 10em; min-width: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: var(--size-xs-half); margin: 0; }
.flows dt, .chart-caption { color: var(--gray-11); font-size: var(--font-size-sm); }
.flows dd { color: var(--gray-12); margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-medium); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.category-chart { flex-direction: column; align-items: stretch; gap: 4px; height: auto; min-height: var(--size-xl); padding: 0; }
.segments { display: flex; gap: 2px; height: var(--space-2); overflow: hidden; border-radius: var(--radius-xs); }
.segments > span { flex-basis: 0; }
.chart-caption { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 4px var(--space-2); text-align: start; font-weight: var(--font-weight-normal); line-height: var(--line-height-tight); white-space: normal; }
.legend-item { display: flex; align-items: center; gap: 4px; min-width: 0; overflow-wrap: anywhere; }
.legend-item i { flex: none; width: var(--space-2); height: var(--space-2); border-radius: 50%; }
</style>

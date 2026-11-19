<script setup lang="ts">
import { BottomSheet, Button, Dropdown, EmptyState, Icon, MenuItem, Row } from '@arxhub/uikit/core'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance, type BudgetData } from '../model'
import { monthName } from '../months'
import { type DateRange, money, type TransactionFilter, visibleTransactions } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'

import { budgetView } from './budget-view'

const { budget, estimateBalance } = useBudgetUi()
const props = defineProps<{
  data: BudgetData
  month: string
  range?: DateRange | null
  statistic?: 'income' | 'expense' | null
  statisticCurrency?: string
  desktop?: boolean
}>()
const view = budgetView(budget)
const wallet = view.wallet
const choosingCurrency = ref(false)
const expanded = view.periodTotalsExpanded
const emit = defineEmits<{ statistics: [kind: 'income' | 'expense', currency?: string]; transactions: [filter: TransactionFilter]; back: [] }>()
const accounts = computed(() => (wallet.value ? [wallet.value] : props.data.accounts))
const transactions = computed(() =>
  visibleTransactions(
    props.data,
    props.month,
    wallet.value?.currency || (props.statistic ? props.statisticCurrency : ''),
    { accountId: wallet.value?.id },
    props.range,
  ),
)
const totals = computed(() =>
  [...new Set(accounts.value.map((account) => account.currency))].map((currency) => {
    const entries = transactions.value.filter(
      (entry) => props.data.accounts.find((account) => account.id === entry.accountId)?.currency === currency,
    )
    return {
      currency,
      balance: accounts.value
        .filter((account) => account.currency === currency && (wallet.value || account.includeInBalance))
        .reduce((sum, account) => sum + accountBalance(props.data, account.id), 0),
      income: entries.filter((entry) => entry.kind === 'income').reduce((sum, entry) => sum + entry.amount, 0),
      expense: entries.filter((entry) => entry.kind === 'expense').reduce((sum, entry) => sum + entry.amount, 0),
    }
  }),
)
const balanceCurrency = defineModel<string>('balanceCurrency', { default: '' })
const activeBalance = computed(() => totals.value.find((total) => total.currency === balanceCurrency.value) ?? totals.value[0])
const combined = computed(() => {
  const currency = activeBalance.value?.currency
  if (wallet.value || !currency) return
  const included = props.data.accounts.filter((account) => account.includeInBalance)
  const missing = [...new Set(included.map((account) => account.currency).filter((code) => code !== currency))]
  if (missing.length) return estimateBalance ? estimateBalance(currency) : { missing }
  const amount = Number(included.reduce((sum, account) => sum + BigInt(accountBalance(props.data, account.id)), 0n))
  return Number.isSafeInteger(amount) ? { amount, converted: false } : null
})
const balanceAmount = computed(() =>
  wallet.value ? activeBalance.value?.balance : combined.value && 'amount' in combined.value ? combined.value.amount : undefined,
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
  <section class="summary" :class="{ overview: !statistic, mobile: !desktop }" data-testid="budget-summary">
    <template v-if="statistic">
      <Button variant="ghost" icon="lu:arrow-left" @click="emit('back')">{{ t('screen.back') }}</Button>
      <h2>{{ statistic === 'income' ? t('summary.incomeStats') : t('summary.expenseStats') }}</h2>
      <EmptyState v-if="!categories.length" icon="lu:chart-pie" :text="range ? t('summary.noPeriodActivity') : t('summary.noActivity')" />
      <Row v-for="entry in categories" :key="`${entry.categoryId}:${entry.currency}`" as="button" type="button" icon="lu:tag" list @click="emit('transactions', { kind: statistic, categoryId: entry.categoryId, currency: entry.currency })">
        <span class="name">{{ categoryName(entry.categoryId) }}</span>
        <span class="muted">{{ share(entry.amount, entry.currency) }}</span>
        <span class="amount">{{ money(entry.amount, entry.currency) }}</span>
      </Row>
    </template>
    <template v-else>
      <EmptyState v-if="!accounts.length" icon="lu:wallet" :text="t('summary.noAccounts')" />
      <section v-if="activeBalance" class="current-balance" data-testid="budget-current-balance">
        <div class="balance-head">
          <h2>{{ t(wallet ? 'summary.walletBalance' : 'summary.totalBalance') }}</h2>
          <Dropdown v-if="desktop && totals.length > 1" placement="bottom-end">
            <template #trigger>
              <Button size="sm" variant="ghost" icon="lu:chevron-down" :aria-label="t('summary.balanceCurrency', { currency: activeBalance.currency })">{{ activeBalance.currency }}</Button>
            </template>
            <MenuItem v-for="total in totals" :key="total.currency" :value="total.currency"
              :aria-current="total.currency === activeBalance.currency ? 'true' : undefined" @select="balanceCurrency = total.currency">
              {{ total.currency }}
            </MenuItem>
          </Dropdown>
          <Button v-else-if="totals.length > 1" variant="ghost" icon="lu:chevron-down" aria-haspopup="dialog"
            :aria-label="t('summary.balanceCurrency', { currency: activeBalance.currency })" @click="choosingCurrency = true">{{ activeBalance.currency }}</Button>
        </div>
        <div class="balance balance-total" :class="{ negative: balanceAmount !== undefined && balanceAmount < 0 }">
          <strong v-if="balanceAmount !== undefined">{{ combined && 'converted' in combined && combined.converted ? '≈ ' : '' }}{{ money(balanceAmount, activeBalance.currency) }}</strong>
          <span v-else class="muted">{{ combined && 'missing' in combined ? t('summary.missingRates', { currencies: combined.missing.join(', ') }) : t('summary.unavailableBalance') }}</span>
        </div>
        <span v-if="wallet && !wallet.includeInBalance" class="muted">{{ t('summary.excluded') }}</span>
      </section>
      <BottomSheet v-if="!desktop" :open="choosingCurrency" :title="t('screen.currency')" @close="choosingCurrency = false">
        <Row v-for="total in totals" :key="total.currency" as="button" type="button" list :label="total.currency"
          :checked="activeBalance?.currency === total.currency" :aria-current="activeBalance?.currency === total.currency ? 'true' : undefined"
          @click="balanceCurrency = total.currency; choosingCurrency = false" />
      </BottomSheet>
      <Row v-if="!desktop && totals.length > 1" as="button" type="button" flush :aria-expanded="expanded"
        @click="expanded = !expanded">
        <span class="name">{{ t('summary.periodTotals') }}</span><span class="muted">{{ monthName(month) }}</span>
        <Icon :name="expanded ? 'lu:chevron-up' : 'lu:chevron-down'" :size="16" />
      </Row>
      <template v-if="desktop || totals.length === 1 || expanded">
        <section v-for="total in totals" :key="total.currency" class="currency-summary period-summary" :aria-label="t('summary.periodTotals')">
        <h2>{{ !desktop && totals.length > 1 ? total.currency : t('summary.periodTotals') }}<template v-if="desktop && totals.length > 1"> · {{ total.currency }}</template><template v-if="!desktop && totals.length === 1"> · {{ monthName(month) }}</template></h2>
        <div class="monthly">
          <div class="period-actions">
            <Row v-for="kind in (['income', 'expense'] as const)" :key="kind" as="button" type="button"
              :flush="!desktop"
              @click="emit('statistics', kind, total.currency)">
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
    </template>
  </section>
</template>
<style scoped>
.summary { display: flex; flex-direction: column; align-items: stretch; gap: 16px; min-width: 0; }
.currency-summary { display: flex; flex-direction: column; gap: 16px; }
.overview { gap: var(--space-2); }
.period-summary { gap: var(--space-2); border-block-start: 1px solid var(--gray-6); padding: var(--space-2); }
.period-summary .period-actions { margin-inline: calc(-1 * var(--space-2)); }
.period-summary h2 { line-height: var(--line-height-tight); }
.period-summary .name { display: flex; align-items: center; gap: 4px; }
.detail-arrow { flex-shrink: 0; color: var(--gray-11); }
.period-net { border-block-start: 1px solid var(--gray-6); margin-block-start: 4px; padding-block-start: var(--space-2); }
.period-net .name, .period-net .amount { color: var(--gray-12); font-weight: var(--font-weight-semibold); }
.period-summary .income, .period-net .positive { color: var(--success-11); }
.period-summary .expense, .period-net .negative { color: var(--danger-11); }
.balance { display: flex; flex-direction: column; gap: 4px; color: var(--gray-12); }
.balance strong { font-size: var(--font-size-2xl); line-height: var(--line-height-tight); font-weight: var(--font-weight-semibold); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
h2 { margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-semibold); color: var(--gray-12); }
.muted { color: var(--gray-11); font-size: var(--font-size-sm); }
.current-balance { display: grid; gap: var(--space-2); padding: var(--space-2); }
.balance-head h2 { line-height: var(--line-height-tight); }
.balance-head { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 4px; }
.balance-total.negative { color: var(--danger-11); }
.name { flex: 1; min-width: 0; overflow-wrap: anywhere; text-align: start; }
.amount { font-variant-numeric: tabular-nums; font-size: var(--font-size-sm); text-align: end; overflow-wrap: anywhere; }
.mobile .current-balance, .mobile .period-summary { padding-inline: 0; }
.mobile .period-actions { margin-inline: 0; }
</style>

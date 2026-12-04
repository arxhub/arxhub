<script setup lang="ts">
import { Button, ConcealedValue, Dropdown, MenuItem } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance } from '../model'
import { money } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

defineProps<{ compact?: boolean }>()

const { budget, estimateBalance } = useBudgetUi()
const { wallet, balanceCurrency, balanceHidden, currencies, displayCurrency, reportingCurrency } = budgetView(budget)
const desktop = useShellFrame() === 'desktop'
const currency = desktop ? displayCurrency : reportingCurrency
const combined = computed(() => {
  if (wallet.value || !currency.value) return
  const data = budget.data.value
  const included = data.accounts.filter((account) => account.includeInBalance)
  const missing = [...new Set(included.map((account) => account.currency).filter((code) => code !== currency.value))]
  if (missing.length) return estimateBalance ? estimateBalance(currency.value) : { missing }
  const amount = Number(included.reduce((sum, account) => sum + BigInt(accountBalance(data, account.id)), 0n))
  return Number.isSafeInteger(amount) ? { amount, converted: false } : null
})
const balanceAmount = computed(() =>
  wallet.value
    ? accountBalance(budget.data.value, wallet.value.id)
    : combined.value && 'amount' in combined.value
      ? combined.value.amount
      : undefined,
)
const balanceText = computed(() => {
  const value = balanceAmount.value
  if (value !== undefined) {
    const estimated = combined.value && 'converted' in combined.value && combined.value.converted
    return (estimated ? '≈ ' : '') + money(value, currency.value)
  }
  if (combined.value && 'missing' in combined.value)
    return desktop ? t('summary.missingRates', { currencies: combined.value.missing.join(', ') }) : t('summary.needsRates')
  return t('summary.unavailableBalance')
})
</script>
<template>
  <section v-if="!desktop && currency" class="mobile-balance" :class="{ compact, unavailable: balanceAmount === undefined }" :data-testid="compact ? undefined : 'budget-current-balance'">
    <div class="balance-heading">
      <component :is="compact ? 'h1' : 'h2'" class="caption">{{ t(wallet ? 'summary.walletBalance' : 'summary.totalBalance') }}</component>
      <ConcealedValue v-if="balanceAmount !== undefined" v-model:hidden="balanceHidden" class="balance-toggle"
        :show-label="t('summary.showBalance')" :hide-label="t('summary.hideBalance')">
        <strong :class="{ negative: balanceAmount < 0 }">{{ balanceText }}</strong>
      </ConcealedValue>
      <span v-else class="muted">{{ balanceText }}</span>
    </div>
    <span v-if="!compact && wallet && !wallet.includeInBalance" class="muted">{{ t('summary.excluded') }}</span>
  </section>
  <section v-else-if="currency" class="current-balance" data-testid="budget-current-balance">
    <div class="balance-layout">
      <div class="balance-head">
        <h2>{{ t(wallet ? 'summary.walletBalance' : 'summary.totalBalance') }}</h2>
        <Dropdown v-if="currencies.length > 1" placement="bottom-end">
          <template #trigger>
            <Button size="sm" variant="ghost" icon="lu:chevron-down" :aria-label="t('summary.balanceCurrency', { currency })">{{ currency }}</Button>
          </template>
          <MenuItem v-for="code in currencies" :key="code" :value="code"
            :aria-current="code === currency ? 'true' : undefined" @select="balanceCurrency = code">
            {{ code }}
          </MenuItem>
        </Dropdown>
      </div>
      <div class="balance balance-total" :class="{ negative: balanceAmount !== undefined && balanceAmount < 0 }">
        <strong v-if="balanceAmount !== undefined">{{ balanceText }}</strong>
        <span v-else class="muted">{{ balanceText }}</span>
      </div>
    </div>
    <slot />
    <span v-if="wallet && !wallet.includeInBalance" class="muted">{{ t('summary.excluded') }}</span>
  </section>
</template>
<style scoped>
.current-balance { min-width: 0; display: grid; gap: var(--space-2); padding: var(--space-2); }
.balance-layout { display: grid; gap: var(--space-2); }
.balance-head { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 4px; }
h2 { margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-semibold); color: var(--gray-12); line-height: var(--line-height-tight); }
.balance { color: var(--gray-12); }
.balance strong { font-size: var(--font-size-2xl); line-height: var(--line-height-tight); font-weight: var(--font-weight-semibold); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.mobile-balance { min-width: 0; line-height: var(--line-height-tight); overflow-wrap: anywhere; }
.balance-heading { position: relative; width: fit-content; max-width: 100%; }
.caption, .muted { color: var(--gray-11); font-size: var(--font-size-sm); font-weight: var(--font-weight-normal); }
.caption { margin: 0; }
.unavailable.compact .caption { color: var(--gray-12); font-size: var(--font-size-xl); font-weight: var(--font-weight-semibold); }
.balance-heading .balance-toggle { min-height: 0; color: var(--gray-11); font-size: var(--font-size-2xl); }
.compact .balance-toggle { font-size: var(--font-size-xl); }
.balance-toggle::after { content: ''; position: absolute; inset: 50% 0 auto; height: max(100%, var(--size-xl)); transform: translateY(-50%); }
.balance-toggle strong { color: var(--gray-12); font-weight: var(--font-weight-semibold); letter-spacing: var(--letter-spacing-tight); font-variant-numeric: tabular-nums; }
.balance-toggle strong.negative, .balance-total.negative { color: var(--danger-11); }
</style>

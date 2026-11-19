<script setup lang="ts">
import { Button, Dropdown, MenuItem } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance } from '../model'
import { money } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

import MobileBalanceCurrency from './MobileBalanceCurrency.vue'

defineProps<{ compact?: boolean }>()

const { budget, estimateBalance } = useBudgetUi()
const { wallet, balanceCurrency, currencies, displayCurrency: currency } = budgetView(budget)
const desktop = useShellFrame() === 'desktop'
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
  return combined.value && 'missing' in combined.value
    ? t('summary.missingRates', { currencies: combined.value.missing.join(', ') })
    : t('summary.unavailableBalance')
})
</script>
<template>
  <span v-if="compact && currency" class="header-balance" :class="{ negative: balanceAmount !== undefined && balanceAmount < 0, unavailable: balanceAmount === undefined }">{{ balanceText }}</span>
  <section v-else-if="currency" class="current-balance" :class="{ mobile: !desktop }" data-testid="budget-current-balance">
    <div class="balance-layout">
      <div class="balance-head">
        <h2>{{ t(wallet ? 'summary.walletBalance' : 'summary.totalBalance') }}</h2>
        <Dropdown v-if="desktop && currencies.length > 1" placement="bottom-end">
          <template #trigger>
            <Button size="sm" variant="ghost" icon="lu:chevron-down" :aria-label="t('summary.balanceCurrency', { currency })">{{ currency }}</Button>
          </template>
          <MenuItem v-for="code in currencies" :key="code" :value="code"
            :aria-current="code === currency ? 'true' : undefined" @select="balanceCurrency = code">
            {{ code }}
          </MenuItem>
        </Dropdown>
        <MobileBalanceCurrency v-else-if="!desktop && currencies.length > 1" />
      </div>
      <div class="balance balance-total" :class="{ negative: balanceAmount !== undefined && balanceAmount < 0 }">
        <strong v-if="balanceAmount !== undefined">{{ balanceText }}</strong>
        <span v-else class="muted">{{ balanceText }}</span>
      </div>
    </div>
    <span v-if="wallet && !wallet.includeInBalance" class="muted">{{ t('summary.excluded') }}</span>
  </section>
</template>
<style scoped>
.current-balance { min-width: 0; }
.current-balance:not(.mobile) { display: grid; gap: var(--space-2); padding: var(--space-2); }
.balance-layout { display: grid; gap: var(--space-2); }
.mobile .balance-layout { gap: 0; }
.balance-head { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 4px; }
h2 { margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-semibold); color: var(--gray-12); line-height: var(--line-height-tight); }
.balance { color: var(--gray-12); }
.balance strong { font-size: var(--font-size-2xl); line-height: var(--line-height-tight); font-weight: var(--font-weight-semibold); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.header-balance { color: var(--gray-12); font-size: var(--font-size-xl); font-weight: var(--font-weight-semibold); font-variant-numeric: tabular-nums; line-height: var(--line-height-tight); white-space: normal; overflow-wrap: anywhere; }
.header-balance.unavailable { color: var(--gray-11); font-size: var(--font-size-sm); font-weight: var(--font-weight-normal); }
.header-balance.negative, .balance-total.negative { color: var(--danger-11); }
.muted, .mobile h2 { color: var(--gray-11); font-size: var(--font-size-sm); }
.mobile h2 { font-weight: var(--font-weight-medium); }
</style>

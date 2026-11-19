<script setup lang="ts">
import { Button, Dropdown, Icon, MenuItem } from '@arxhub/uikit/core'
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
      <Button v-if="balanceAmount !== undefined" class="balance-toggle" variant="ghost"
        :aria-label="balanceHidden ? t('summary.showBalance') : balanceText + ', ' + t('summary.hideBalance')" @click="balanceHidden = !balanceHidden">
        <span class="balance-value" :class="{ concealed: balanceHidden }" :aria-hidden="balanceHidden || undefined">
          <strong :class="{ negative: !balanceHidden && balanceAmount < 0 }">{{ balanceHidden ? balanceText.replace(/\p{Nd}/gu, '8') : balanceText }}</strong>
        </span>
        <Icon :name="balanceHidden ? 'lu:eye-off' : 'lu:eye'" :size="16" />
      </Button>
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
.balance-toggle {
  display: flex;
  align-items: center;
  max-width: 100%;
  gap: var(--space-2);
  height: auto;
  padding: 0;
  border: 0;
  color: var(--gray-11);
  font-size: var(--font-size-2xl);
  line-height: var(--line-height-tight);
  text-align: start;
  white-space: normal;
}
.compact .balance-toggle { font-size: var(--font-size-xl); }
.balance-toggle::after { content: ''; position: absolute; inset: 50% 0 auto; height: max(100%, var(--size-xl)); transform: translateY(-50%); }
.balance-toggle strong { color: var(--gray-12); font-weight: var(--font-weight-semibold); letter-spacing: var(--letter-spacing-tight); font-variant-numeric: tabular-nums; }
.balance-toggle strong.negative, .balance-total.negative { color: var(--danger-11); }
.balance-value { position: relative; min-width: 0; isolation: isolate; border-radius: var(--radius-sm); }
.balance-value strong { display: block; transition: filter var(--duration-normal) ease-out, opacity var(--duration-normal) ease-out; }
.balance-value::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: linear-gradient(145deg, color-mix(in srgb, var(--gray-1) 55%, transparent), var(--gray-a4));
  box-shadow: inset 0 1px 0 var(--gray-a5);
  opacity: 0;
  transition: opacity var(--duration-normal) ease-out;
}
.balance-value.concealed { overflow: hidden; user-select: none; }
.balance-value.concealed strong { filter: blur(.22em); opacity: .65; }
.balance-value.concealed::after { opacity: 1; }
@media (prefers-reduced-motion: reduce) {
  .balance-value strong, .balance-value::after { transition: none; }
}
</style>

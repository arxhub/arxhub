<script setup lang="ts">
import { BottomSheet, Button, Dropdown, Icon, MenuItem, Row } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance } from '../model'
import { money } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

const { budget, estimateBalance } = useBudgetUi()
const { wallet, balanceCurrency } = budgetView(budget)
const desktop = useShellFrame() === 'desktop'
const choosingCurrency = ref(false)
const currencies = computed(() =>
  wallet.value ? [wallet.value.currency] : [...new Set(budget.data.value.accounts.map((account) => account.currency))],
)
const currency = computed(() => (currencies.value.includes(balanceCurrency.value) ? balanceCurrency.value : currencies.value[0]))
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
</script>
<template>
  <section v-if="currency" class="current-balance" :class="{ mobile: !desktop }" data-testid="budget-current-balance">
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
        <Button v-else-if="currencies.length > 1" variant="ghost" aria-haspopup="dialog"
          :aria-label="t('summary.balanceCurrency', { currency })" @click="choosingCurrency = true">{{ currency }}<Icon name="lu:chevron-down" :size="16" /></Button>
      </div>
      <div class="balance balance-total" :class="{ negative: balanceAmount !== undefined && balanceAmount < 0 }">
        <strong v-if="balanceAmount !== undefined">{{ combined && 'converted' in combined && combined.converted ? '≈ ' : '' }}{{ money(balanceAmount, currency) }}</strong>
        <span v-else class="muted">{{ combined && 'missing' in combined ? t('summary.missingRates', { currencies: combined.missing.join(', ') }) : t('summary.unavailableBalance') }}</span>
      </div>
    </div>
    <span v-if="wallet && !wallet.includeInBalance" class="muted">{{ t('summary.excluded') }}</span>
  </section>
  <BottomSheet v-if="!desktop" :open="choosingCurrency" :title="t('screen.currency')" @close="choosingCurrency = false">
    <Row v-for="code in currencies" :key="code" as="button" type="button" list :label="code"
      :checked="currency === code" :aria-current="currency === code ? 'true' : undefined"
      @click="balanceCurrency = code; choosingCurrency = false" />
  </BottomSheet>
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
.balance-total.negative { color: var(--danger-11); }
.muted, .mobile h2 { color: var(--gray-11); font-size: var(--font-size-sm); }
.mobile h2 { font-weight: var(--font-weight-medium); }
</style>

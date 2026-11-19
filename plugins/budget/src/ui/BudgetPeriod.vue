<script setup lang="ts">
import { Button, Dropdown, Icon, MenuItem } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import { accountBalance } from '../model'
import { isValidMonth, money } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'
import MonthPicker from './MonthPicker.vue'

const { budget } = useBudgetUi()
const view = budgetView(budget)
const wallet = view.wallet
</script>
<template>
  <div v-if="view.section.value === 'overview' || view.section.value === 'transactions'" class="period">
    <MonthPicker :month="view.month.value" :range="view.range.value" @month="view.showMonth($event)" @range="view.showRange($event)" />
    <span v-if="!isValidMonth(view.month.value)" class="month-error" role="alert">{{ t('screen.monthRange') }}</span>
    <Dropdown v-if="budget.data.value.accounts.length > 1">
      <template #trigger>
        <Button class="wallet-trigger currency-trigger" align="start" variant="secondary" :aria-label="t('summary.walletChoice', { name: wallet?.name ?? t('summary.allWallets') })">
          <Icon :name="wallet?.icon ?? 'lu:wallet'" :size="14" :style="wallet ? { color: `var(--${wallet.tone}-11)` } : undefined" />
          <span class="wallet-name">{{ wallet?.name ?? t('summary.allWallets') }}</span><Icon name="lu:chevron-down" :size="14" />
        </Button>
      </template>
      <MenuItem value="all-wallets" :aria-current="!wallet ? 'true' : undefined" @select="view.selectWallet()">
        <Icon name="lu:wallet" :size="14" />{{ t('summary.allWallets') }}
      </MenuItem>
      <MenuItem v-for="account in budget.data.value.accounts" :key="account.id" :value="account.id"
        :aria-current="wallet?.id === account.id ? 'true' : undefined" @select="view.selectWallet(account.id)">
        <Icon :name="account.icon" :size="14" :style="{ color: `var(--${account.tone}-11)` }" />
        <span class="wallet-name">{{ account.name }}</span><span class="wallet-amount">{{ money(accountBalance(budget.data.value, account.id), account.currency) }}</span>
      </MenuItem>
    </Dropdown>
    <span v-else-if="wallet" class="wallet-name">{{ wallet.name }}</span>
  </div>
</template>
<style scoped>
.period { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; margin-bottom: 24px; }
.currency-trigger { border-radius: var(--radius-sm); }
.currency-trigger:focus-visible { outline-offset: -2px; }
.wallet-trigger { width: min(208px, 100%); }
.wallet-name { flex: 1; min-width: 0; max-width: 224px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.wallet-amount { font-variant-numeric: tabular-nums; white-space: nowrap; }
.month-error { color: var(--danger-11); font-size: var(--font-size-sm); }
</style>

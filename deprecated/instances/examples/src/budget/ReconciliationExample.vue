<script setup lang="ts">
import { locale } from '@arxhub/i18n'
import { type BudgetData, type BudgetTransaction, formatAmount, parseAmount } from '@arxhub/plugin-budget'
import { DesktopBudgetPage } from '@arxhub/plugin-budget/ui'
import { Checkbox, Field, Icon, Input } from '@arxhub/uikit/core'
import { computed, reactive, ref, watch } from 'vue'
import { t } from '../i18n/messages'

const props = defineProps<{ data: BudgetData }>()
const bank = ref('12480')
const account = computed(() => props.data.accounts[0])
const statementDay = '2026-11-20'
const ledger = computed(() => {
  const wallet = account.value
  const entries = props.data.transactions
    .filter((entry) => entry.date <= statementDay && (entry.accountId === wallet.id || entry.toAccountId === wallet.id))
    .toSorted((a, b) => a.date.localeCompare(b.date) || (a.time ?? '').localeCompare(b.time ?? '') || a.id.localeCompare(b.id))
  let balance = wallet.openingBalance
  const after = new Map<string, number>()
  for (const entry of entries) {
    balance += entry.kind === 'income' || entry.toAccountId === wallet.id ? entry.amount : -entry.amount
    after.set(entry.id, balance)
  }
  return { after, balance, entries }
})
const marks = reactive(new Map<string, number>())
watch(ledger, ({ entries }) => {
  for (const [id, amount] of marks) {
    if (!entries.some((entry) => entry.id === id && entry.amount === amount)) marks.delete(id)
  }
})
function check(entry: BudgetTransaction, value: boolean) {
  if (value) marks.set(entry.id, entry.amount)
  else marks.delete(entry.id)
}
const money = (amount: number) => formatAmount(amount, account.value.currency, locale())
const difference = computed(() => {
  try {
    return ledger.value.balance - parseAmount(bank.value.replaceAll(/\s/g, ''), account.value.currency)
  } catch {
    return null
  }
})
</script>

<template>
  <DesktopBudgetPage>
    <template #balance>
      <Field :label="t('reconciliation.bank')" for="bank-balance" :hint="t('reconciliation.asOf')" :error="difference === null ? t('reconciliation.invalid') : null">
        <Input id="bank-balance" v-model="bank" inputmode="decimal" :invalid="difference === null" />
      </Field>
      <span v-if="difference !== null" class="difference" role="status">{{ difference === 0 ? t('reconciliation.matched') : t(difference > 0 ? 'reconciliation.above' : 'reconciliation.below', { amount: money(Math.abs(difference)) }) }}</span>
      <span class="progress" aria-live="polite">{{ t('reconciliation.progress', { checked: marks.size, total: ledger.entries.length }) }}</span>
    </template>
    <template #check="{ transaction, label }">
      <Checkbox v-if="ledger.after.has(transaction.id)" cell :model-value="marks.has(transaction.id)" :aria-label="t('reconciliation.check', { name: label })" @update:model-value="check(transaction, $event)" />
    </template>
    <template #meta="{ transaction }">
      <template v-if="transaction.time">{{ transaction.time }} <Icon name="lu:dot" :size="14" /></template>
      <template v-if="ledger.after.has(transaction.id)">{{ t('reconciliation.after') }} {{ money(ledger.after.get(transaction.id)!) }}</template>
    </template>
  </DesktopBudgetPage>
</template>
<style scoped>
.difference { font-size: var(--font-size-sm); font-weight: var(--font-weight-semibold); }
.progress { color: var(--gray-11); font-size: var(--font-size-sm); }
</style>

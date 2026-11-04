<script setup lang="ts">
import { Segmented } from '@arxhub/uikit/core'
import { useArxHub } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import { BudgetExtension } from '../budget-extension'
import { t } from '../i18n/messages'
import { isValidMonth } from './budget-ui'
import { budgetView } from './budget-view'
import MonthPicker from './MonthPicker.vue'

withDefaults(defineProps<{ monthPicker?: boolean }>(), { monthPicker: true })

const budget = useArxHub().extensions.get(BudgetExtension)
const view = budgetView(budget)
const currencies = computed(() => [
  { value: '', label: t('screen.allCurrencies') },
  ...[...new Set(budget.data.value.accounts.map((a) => a.currency))].map((value) => ({ value, label: value })),
])
</script>
<template>
  <div v-if="(view.section.value === 'overview' || view.section.value === 'transactions') && (monthPicker || currencies.length > 2)" class="period">
    <MonthPicker v-if="monthPicker" v-model="view.month.value" />
    <span v-if="!isValidMonth(view.month.value)" class="month-error" role="alert">{{ t('screen.monthRange') }}</span>
    <Segmented v-if="currencies.length > 2" v-model="view.currency.value" :options="currencies" :aria-label="t('screen.currency')" />
  </div>
</template>
<style scoped>
.period { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; margin-bottom: 24px; }
.month-error { color: var(--danger-11); font-size: var(--font-size-sm); }
</style>

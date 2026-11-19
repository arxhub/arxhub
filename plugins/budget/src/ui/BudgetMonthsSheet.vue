<script setup lang="ts">
import { Row, SectionLabel } from '@arxhub/uikit/core'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { budgetMonths, monthName } from '../months'
import { localMonth } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView, spentLabel } from './budget-view'

const emit = defineEmits<{ picked: [] }>()
const { budget } = useBudgetUi()
const view = budgetView(budget)
const current = localMonth()
const years = computed(() => budgetMonths(budget.data.value, current))

function detail(month: string, expenses: { currency: string; amount: number }[]): string {
  const spent = spentLabel(expenses)
  return month === current ? t('month.thisMonth', { spent }) : spent
}

function pick(month: string): void {
  view.showMonth(month)
  emit('picked')
}
</script>

<template>
  <nav :aria-label="t('month.list')" data-testid="budget-months">
    <template v-for="year in years" :key="year.year">
      <SectionLabel inset>{{ year.year }}</SectionLabel>
      <Row
        v-for="entry in year.months"
        :key="entry.month"
        as="button"
        type="button"
        icon="lu:calendar"
        :label="monthName(entry.month, false)"
        :detail="detail(entry.month, entry.expenses)"
        :selected="entry.month === view.month.value"
        :checked="entry.month === view.month.value"
        :aria-current="entry.month === view.month.value ? 'true' : undefined"
        :data-testid="`budget-month:${entry.month}`"
        @click="pick(entry.month)"
      />
    </template>
  </nav>
</template>


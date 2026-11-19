<script setup lang="ts">
import { BottomSheet, Button, Icon, Row } from '@arxhub/uikit/core'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

const props = defineProps<{ activity?: boolean }>()
const { budget } = useBudgetUi()
const { currencies, displayCurrency: currency, balanceCurrency } = budgetView(budget)
const choosingCurrency = ref(false)
const label = computed(() => t(props.activity ? 'summary.activityCurrency' : 'summary.balanceCurrency', { currency: currency.value }))
</script>
<template>
  <Button variant="ghost" aria-haspopup="dialog"
    :aria-label="label" @click="choosingCurrency = true">{{ currency }}<Icon name="lu:chevron-down" :size="16" /></Button>
  <BottomSheet :open="choosingCurrency" :title="t('screen.currency')" @close="choosingCurrency = false">
    <Row v-for="code in currencies" :key="code" as="button" type="button" list :label="code"
      :checked="currency === code" :aria-current="currency === code ? 'true' : undefined"
      @click="balanceCurrency = code; choosingCurrency = false" />
  </BottomSheet>
</template>

<script setup lang="ts">
import { Button, Field, ModalSurface, RadioGroup } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetCategory, TransactionKind } from '../model'
import type { TransactionFilter } from './budget-ui'

const props = defineProps<{ categories: BudgetCategory[]; currencies: string[]; context?: TransactionFilter }>()
const filter = defineModel<TransactionFilter>({ required: true })
const touch = useShellFrame() === 'mobile'
const open = ref(false)
const kind = ref('')
const category = ref('')
const currency = ref('')
const kinds: TransactionKind[] = ['income', 'expense', 'transfer']
const typeOptions = computed(() => [
  { value: 'all', label: t('transactions.allTypes') },
  ...kinds.map((value) => ({ value, label: t(`common.${value}`) })),
])
const categoryOptions = computed(() => [
  { value: 'all', label: t('transactions.allCategories') },
  { value: 'none', label: t('common.uncategorized') },
  ...props.categories.map((entry) => ({ value: 'id:' + entry.id, label: entry.name })),
])
const currencyOptions = computed(() => [
  { value: 'all', label: t('screen.allCurrencies') },
  ...props.currencies.map((value) => ({ value, label: value })),
])
const canPickCategory = computed(() => props.context?.categoryId === undefined && props.context?.kind !== 'transfer')
const canPickCurrency = computed(() => !props.context?.currency && !props.context?.accountId && props.currencies.length > 1)
const count = computed(() => Object.keys(filter.value).length)

const label = computed(() => (count.value ? `${t('transactions.filters')} · ${count.value}` : t('transactions.filters')))

function edit() {
  const current = filter.value
  kind.value = current.kind ?? 'all'
  category.value = current.categoryId === undefined ? 'all' : current.categoryId === null ? 'none' : 'id:' + current.categoryId
  currency.value = current.currency ?? 'all'
  open.value = true
}
function apply() {
  const next: TransactionFilter = {}
  const selectedKind = kinds.find((value) => value === kind.value)
  if (!props.context?.kind && selectedKind) next.kind = selectedKind
  if (canPickCategory.value && kind.value !== 'transfer' && category.value !== 'all') {
    next.categoryId = category.value === 'none' ? null : category.value.slice(3)
  }
  if (canPickCurrency.value && currency.value !== 'all') next.currency = currency.value
  filter.value = next
  open.value = false
}
</script>
<template>
  <Button v-if="!context?.kind || canPickCategory || canPickCurrency" variant="ghost" icon="lu:list-filter"
    aria-haspopup="dialog" :aria-label="label" :active="count > 0" @click="edit"><span v-if="!touch">{{ t('transactions.filters') }}</span><span v-if="count">{{ count }}</span></Button>
  <ModalSurface :open="open" size="sm" :title="t('transactions.filters')" @close="open = false">
    <Field v-if="!context?.kind" :label="t('transaction.type')">
      <RadioGroup v-model="kind" :options="typeOptions" :aria-label="t('transaction.type')" />
    </Field>
    <Field v-if="canPickCategory && kind !== 'transfer'" :label="t('transaction.category')">
      <RadioGroup v-model="category" :options="categoryOptions" :aria-label="t('transaction.category')" />
    </Field>
    <Field v-if="canPickCurrency" :label="t('screen.currency')">
      <RadioGroup v-model="currency" :options="currencyOptions" :aria-label="t('screen.currency')" />
    </Field>
    <template #footer>
      <Button variant="ghost" @click="kind = 'all'; category = 'all'; currency = 'all'">{{ t('transactions.reset') }}</Button>
      <Button @click="apply">{{ t('transactions.apply') }}</Button>
    </template>
  </ModalSurface>
</template>

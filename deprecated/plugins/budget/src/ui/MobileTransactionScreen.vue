<script setup lang="ts">
import { Button, IconButton, NumericKeypad, ScreenSurface } from '@arxhub/uikit/core'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction, TransactionKind } from '../model'
// biome-ignore lint/style/useImportType: TransactionForm also renders in the template
import TransactionForm from './TransactionForm.vue'

const props = defineProps<{ open: boolean; previous?: BudgetTransaction; initialKind?: TransactionKind; initialAccountId?: string }>()
defineEmits<{ 'update:open': [open: boolean]; saved: [] }>()
const editor = ref<InstanceType<typeof TransactionForm>>()
const keys = computed(() => [
  ...['7', '8', '9', '4', '5', '6', '1', '2', '3', '.', '0'].map((value) => ({ value, label: value })),
  { value: 'backspace', label: t('transaction.backspace'), icon: 'lu:delete' },
])
const actionLabel = computed(() => {
  if (editor.value?.saving) return t('common.saving')
  if (editor.value?.quickExpense && (editor.value.step === 'amount' || editor.value.step === 'details')) return t('transaction.addExpense')
  switch (editor.value?.step) {
    case 'place':
      return t('transaction.noPlace')
    case 'category':
      return t('transaction.skipCategory')
    case 'details':
      return props.previous ? t('transaction.done') : t('transaction.add')
    default:
      return t('transaction.continue')
  }
})
const screenTitle = computed(() => {
  if (props.previous) return t('transaction.dialogEdit')
  if (editor.value?.quickExpense && editor.value.step !== 'place') return editor.value.place?.name ?? t('transaction.newExpense')
  return t('transaction.dialogNew')
})
function advance() {
  const form = editor.value
  if (!form) return
  if (form.step === 'place') form.choosePlace('')
  else if (form.step !== 'details') form.next()
  else if (props.previous) form.handleOpen(false)
  else void form.save()
}
</script>

<template>
  <ScreenSurface focus-leading :open="open" :title="screenTitle" :can-close="!editor?.saving" @close="editor?.handleOpen(false)">
    <template #leading><IconButton size="xl" icon="lu:arrow-left" :aria-label="t('common.back')" :disabled="editor?.saving" @click="editor?.canBack ? editor.back() : editor?.handleOpen(false)" /></template>
    <TransactionForm ref="editor" v-bind="$props" :mobile-create="!previous" @update:open="$emit('update:open', $event)" @saved="$emit('saved')">
      <template #keypad="{ press, disabled }"><NumericKeypad :keys="keys" :flat="!previous" :disabled="disabled" @press="press" /></template>
    </TransactionForm>
    <template v-if="editor && !editor.calculator" #footer>
      <Button size="lg" class="commit" :disabled="editor.saving || (editor.step !== 'place' && !editor.ready)" @click="advance">{{ actionLabel }}</Button>
    </template>
  </ScreenSurface>
</template>

<style scoped>
.commit { width: 100%; }
</style>

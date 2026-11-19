<script setup lang="ts">
import { Button, IconButton, NumericKeypad, ScreenSurface } from '@arxhub/uikit/core'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction, TransactionKind } from '../model'
// biome-ignore lint/style/useImportType: TransactionForm also renders in the template
import TransactionForm from './TransactionForm.vue'

defineProps<{ open: boolean; previous?: BudgetTransaction; initialKind?: TransactionKind; initialAccountId?: string }>()
defineEmits<{ 'update:open': [open: boolean]; saved: [] }>()
const editor = ref<InstanceType<typeof TransactionForm>>()
const keys = computed(() => [
  ...['7', '8', '9', '4', '5', '6', '1', '2', '3', '.', '0'].map((value) => ({ value, label: value })),
  { value: 'backspace', label: t('transaction.backspace'), icon: 'lu:delete' },
])
</script>

<template>
  <ScreenSurface focus-leading :open="open" :title="previous ? t('transaction.dialogEdit') : t('transaction.dialogNew')" :can-close="!editor?.saving" @close="editor?.handleOpen(false)">
    <template #leading><IconButton size="xl" icon="lu:arrow-left" :aria-label="t('common.back')" :disabled="editor?.saving" @click="editor?.canBack ? editor.back() : editor?.handleOpen(false)" /></template>
    <TransactionForm ref="editor" v-bind="$props" @update:open="$emit('update:open', $event)" @saved="$emit('saved')">
      <template #keypad="{ press, disabled }"><NumericKeypad :keys="keys" :disabled="disabled" @press="press" /></template>
    </TransactionForm>
    <template v-if="!editor?.calculator && editor?.step !== 'place'" #footer>
      <Button size="lg" class="commit" :disabled="editor?.saving || !editor?.ready" @click="editor?.step === 'details' ? (previous ? editor.handleOpen(false) : editor.save()) : editor?.next()">{{ editor?.saving ? t('common.saving') : editor?.step === 'details' ? (previous ? t('transaction.done') : t('transaction.add')) : editor?.step === 'category' ? t('transaction.skipCategory') : t('transaction.continue') }}</Button>
    </template>
  </ScreenSurface>
</template>

<style scoped>
.commit { width: 100%; }
</style>

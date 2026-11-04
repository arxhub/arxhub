<script setup lang="ts">
import { BottomSheet, Button, IconButton, NumericKeypad } from '@arxhub/uikit/core'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction, TransactionKind } from '../model'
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
  <BottomSheet :open="open" :title="previous ? t('transaction.dialogEdit') : t('transaction.dialogNew')" inset footer-inset @close="editor?.handleOpen(false)">
    <template v-if="editor?.canBack" #leading><IconButton icon="lu:chevron-left" :aria-label="t('common.back')" :disabled="editor?.saving" @click="editor?.back()" /></template>
    <TransactionForm ref="editor" v-bind="$props" @update:open="$emit('update:open', $event)" @saved="$emit('saved')">
      <template #keypad="{ press, disabled }"><NumericKeypad :keys="keys" :disabled="disabled" @press="press" /></template>
    </TransactionForm>
    <template v-if="!editor?.calculator && editor?.step !== 'place'" #footer>
      <Button size="lg" class="commit" :disabled="editor?.saving || !editor?.ready" @click="editor?.step === 'details' ? (previous ? editor.handleOpen(false) : editor.save()) : editor?.next()">{{ editor?.saving ? t('common.saving') : editor?.step === 'details' ? (previous ? t('transaction.done') : t('transaction.add')) : editor?.step === 'category' ? t('transaction.skipCategory') : t('transaction.continue') }}</Button>
    </template>
  </BottomSheet>
</template>

<style scoped>
.commit { width: 100%; }
</style>

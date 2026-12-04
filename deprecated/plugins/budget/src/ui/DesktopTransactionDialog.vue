<script setup lang="ts">
import { Button, Dialog } from '@arxhub/uikit/core'
import { ref } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction, TransactionKind } from '../model'
import TransactionForm from './TransactionForm.vue'

defineProps<{ open: boolean; previous?: BudgetTransaction; initialKind?: TransactionKind; initialAccountId?: string }>()
defineEmits<{ 'update:open': [open: boolean]; saved: [] }>()
const editor = ref<InstanceType<typeof TransactionForm>>()
</script>

<template>
  <Dialog :open="open" :title="previous ? t('transaction.dialogEdit') : t('transaction.dialogNew')" :close-on-escape="!editor?.saving" :close-on-interact-outside="!editor?.saving" @update:open="editor?.handleOpen($event)">
    <TransactionForm ref="editor" v-bind="$props" @update:open="$emit('update:open', $event)" @saved="$emit('saved')" />
    <template #footer>
      <Button variant="secondary" :disabled="editor?.saving" @click="editor?.handleOpen(false)">{{ t('common.cancel') }}</Button>
      <Button v-if="editor?.canBack" variant="secondary" :disabled="editor?.saving" @click="editor?.back()">{{ t('common.back') }}</Button>
      <Button v-if="!editor?.calculator && editor?.step !== 'place'" :disabled="editor?.saving || !editor?.ready" @click="editor?.step === 'details' ? (previous ? editor.handleOpen(false) : editor.save()) : editor?.next()">{{ editor?.saving ? t('common.saving') : editor?.step === 'details' ? (previous ? t('transaction.done') : t('transaction.add')) : editor?.step === 'category' ? t('transaction.skipCategory') : t('transaction.continue') }}</Button>
    </template>
  </Dialog>
</template>

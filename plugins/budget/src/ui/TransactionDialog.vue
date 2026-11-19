<script setup lang="ts">
import { useShellFrame } from '@arxhub/uikit/hooks'
import type { BudgetTransaction, TransactionKind } from '../model'
import DesktopTransactionDialog from './DesktopTransactionDialog.vue'
import MobileTransactionScreen from './MobileTransactionScreen.vue'

defineProps<{ open: boolean; previous?: BudgetTransaction; initialKind?: TransactionKind; initialAccountId?: string }>()
defineEmits<{ 'update:open': [open: boolean]; saved: [] }>()
const surface = useShellFrame() === 'mobile' ? MobileTransactionScreen : DesktopTransactionDialog
</script>

<template>
  <component :is="surface" v-bind="$props" @update:open="$emit('update:open', $event)" @saved="$emit('saved')" />
</template>

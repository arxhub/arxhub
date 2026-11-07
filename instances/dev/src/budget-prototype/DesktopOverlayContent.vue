<script setup lang="ts">
import { Button, Field, Input } from '@arxhub/uikit/core'
import { nextTick, watch } from 'vue'
import type { Prototype } from './controller'
import { t } from './messages'
import OverlayContent from './OverlayContent.vue'

const { c } = defineProps<{ c: Prototype }>()
const s = c.state
watch(
  () => s.overlay,
  async (overlay) => {
    await nextTick()
    if (overlay === 'amount' || overlay === 'calculator' || overlay === 'category' || overlay === 'account' || overlay === 'recipient')
      document.querySelector<HTMLInputElement>('[data-screen] input')?.focus()
  },
)
function amountKey(event: KeyboardEvent) {
  if (event.ctrlKey || event.metaKey || event.altKey) return
  if (/^[0-9.,]$/.test(event.key)) {
    event.preventDefault()
    c.key(event.key === ',' ? '.' : event.key)
  } else if (event.key === 'Backspace') {
    event.preventDefault()
    c.erase()
  } else if (event.key === 'Delete') {
    event.preventDefault()
    s.amount = ''
    s.freshAmount = false
  } else if (event.key === 'Enter') {
    event.preventDefault()
    c.confirmAmount()
  }
}
function calculatorKey(event: KeyboardEvent) {
  if (event.key !== 'Enter') return
  event.preventDefault()
  if (event.ctrlKey || event.metaKey) c.useResult()
  else c.evaluate()
}
</script>

<template>
  <div v-if="s.overlay === 'amount' || s.overlay === 'calculator'" class="desktop-amount" :data-screen="s.overlay">
    <Field :label="s.overlay === 'amount' ? `${t('amount')} · ${c.account(s.draft?.accountId ?? '')?.currency}` : t('calculator')">
      <Input v-if="s.overlay === 'amount'" v-model="s.amount" data-testid="amount-input" autofocus @keydown="amountKey" />
      <Input v-else v-model="s.expression" data-testid="calculator-input" autofocus @keydown="calculatorKey" @update:model-value="s.result = null" />
    </Field>
    <p>{{ c.account(s.draft?.accountId ?? '')?.name }}</p>
    <output v-if="s.overlay === 'calculator'" data-testid="calculator-result">{{ s.result === null ? '—' : c.money(s.result, c.account(s.draft?.accountId ?? '')?.currency) }}</output>
    <Button v-else variant="secondary" icon="lu:calculator" @click="s.expression = ''; s.result = null; c.open('calculator')">{{ t('calculator') }}</Button>
    <p v-if="s.error" role="alert" class="error">{{ s.error }}</p>
  </div>
  <OverlayContent v-else :c="c" />
</template>

<style scoped>
.desktop-amount { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; min-width: 0; padding: 16px; }
.desktop-amount :deep(.field) { width: 100%; }
p { margin: 0; color: var(--gray-11); font-size: var(--font-size-sm); overflow-wrap: anywhere; }
output { min-height: var(--size-xs); font-size: var(--font-size-xl); font-variant-numeric: tabular-nums; }
.error { color: var(--danger-11); }
</style>

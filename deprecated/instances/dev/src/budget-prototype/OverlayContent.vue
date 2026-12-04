<script setup lang="ts">
import { Button, Field, IconButton, Input, Row, SearchField, Segmented } from '@arxhub/uikit/core'
import { computed, nextTick, watch } from 'vue'
import type { Prototype } from './controller'
import { t } from './messages'

const { c } = defineProps<{ c: Prototype }>()
const s = c.state
const source = computed(() => c.account(s.draft?.accountId ?? ''))
const filteredCategories = computed(() => s.categories.filter((entry) => entry.name.toLowerCase().includes(s.search.toLowerCase())))
const filteredAccounts = computed(() => s.accounts.filter((entry) => entry.name.toLowerCase().includes(s.search.toLowerCase())))
const keypad = computed(() =>
  s.overlay === 'calculator'
    ? ['7', '8', '9', '/', '4', '5', '6', '*', '1', '2', '3', '-', '0', '.', '(', ')', '+']
    : ['7', '8', '9', '4', '5', '6', '1', '2', '3', '.', '0'],
)
const titleInput = computed(() => s.overlay === 'edit' && !c.existing() && s.draft?.kind !== 'transfer' && !s.draft?.title)
watch(
  () => s.overlay,
  async (overlay) => {
    await nextTick()
    if (overlay === 'edit' && titleInput.value) document.querySelector<HTMLInputElement>('[data-testid="transaction-title"]')?.focus()
  },
)
function amountKey(event: KeyboardEvent) {
  if (event.ctrlKey || event.metaKey || event.altKey) return
  if (/^[0-9.]$/.test(event.key)) {
    event.preventDefault()
    c.key(event.key)
  }
  if (event.key === 'Backspace') {
    event.preventDefault()
    c.erase()
  }
  if (event.key === 'Enter') {
    event.preventDefault()
    c.confirmAmount()
  }
}
function recipientReason(id: string) {
  return id === source.value?.id ? t('sameAccount') : c.account(id)?.currency !== source.value?.currency ? t('differentCurrency') : ''
}
</script>

<template>
  <div class="overlay-content" :data-screen="s.overlay">
    <template v-if="s.overlay === 'choose'">
      <Row v-for="kind in (['expense','income','transfer'] as const)" :key="kind" as="button" :label="t(kind)" :icon="kind === 'transfer' ? 'lu:arrow-left-right' : kind === 'expense' ? 'lu:arrow-up-right' : 'lu:arrow-down-left'" @click="c.start(kind)" />
    </template>
    <template v-else-if="s.overlay === 'amount' || s.overlay === 'calculator'">
      <Field :label="s.overlay === 'amount' ? `${t('amount')} · ${source?.currency}` : t('calculator')">
        <Input v-if="s.overlay === 'amount'" v-model="s.amount" inputmode="none" data-testid="amount-input" autofocus @keydown="amountKey" />
        <Input v-else v-model="s.expression" inputmode="none" data-testid="calculator-input" autofocus @update:model-value="s.result = null" />
      </Field>
      <p class="account-name">{{ source?.name }}</p>
      <output v-if="s.overlay === 'calculator'" class="result" data-testid="calculator-result">{{ s.result === null ? '—' : c.money(s.result, source?.currency) }}</output>
      <div class="keypad" :class="{ calculator: s.overlay === 'calculator' }">
        <Button v-for="key in keypad" :key="key" size="lg" variant="secondary" :data-testid="`key-${key}`" @click="c.key(key)">{{ key }}</Button>
        <IconButton size="xl" icon="lu:delete" :aria-label="t('erase')" @click="c.erase()"
        />
        <Button v-if="s.overlay === 'calculator'" variant="secondary" @click="s.expression = ''; s.result = null">{{ t('clear') }}</Button>
      </div>
      <Button v-if="s.overlay === 'amount'" variant="secondary" icon="lu:calculator" @click="s.expression = ''; s.result = null; c.open('calculator')">{{ t('calculator') }}</Button>
    </template>
    <template v-else-if="s.overlay === 'category'">
      <SearchField v-model="s.search" :placeholder="t('search')" />
      <Row as="button" :label="t('skip')" icon="lu:circle-minus" @click="c.chooseCategory(null)" />
      <Row v-for="entry in filteredCategories" :key="entry.id" as="button" :label="entry.name" :icon="entry.icon" :checked="s.draft?.categoryId === entry.id" @click="c.chooseCategory(entry.id)" />
      <p v-if="!filteredCategories.length && s.search">{{ t('noResults') }}</p>
      <Row as="button" :label="t('createCategory')" icon="lu:plus" @click="c.create('newCategory')" />
    </template>
    <template v-else-if="s.overlay === 'account' || s.overlay === 'recipient'">
      <SearchField v-model="s.search" :placeholder="t('search')" />
      <Row v-for="entry in filteredAccounts" :key="entry.id" as="button" :label="entry.name" :detail="s.overlay === 'recipient' && recipientReason(entry.id) ? recipientReason(entry.id) : c.money(c.balance(entry.id), entry.currency)" icon="lu:wallet" :disabled="s.overlay === 'recipient' && !!recipientReason(entry.id)" :checked="(s.overlay === 'recipient' ? s.draft?.toAccountId : s.draft?.accountId) === entry.id" @click="c.chooseAccount(entry.id)" />
      <p v-if="!filteredAccounts.length">{{ t('noResults') }}</p>
      <Row as="button" :label="t('createAccount')" icon="lu:plus" @click="c.create('newAccount')" />
    </template>
    <template v-else-if="s.overlay === 'edit' && s.draft">
      <Row plain :label="t(s.draft.kind)" />
      <Row as="button" :label="t('amount')" :detail="c.money(s.draft.amount, source?.currency)" icon="lu:banknote" next data-testid="edit-amount" @click="c.editAmount()" />
      <Row as="button" :label="t('account')" :detail="source?.name" icon="lu:wallet" next @click="c.open('account')" />
      <Row v-if="s.draft.kind === 'transfer'" as="button" :label="t('recipient')" :detail="c.account(s.draft.toAccountId ?? '')?.name ?? '—'" icon="lu:arrow-left-right" next @click="c.open('recipient')" />
      <Row as="button" :label="t('category')" :detail="c.category(s.draft.categoryId)?.name ?? t('noCategory')" icon="lu:tag" next @click="c.open('category')" />
      <Field :label="t('title')"><Input :model-value="s.draft.title" data-testid="transaction-title" :autofocus="titleInput || undefined" @update:model-value="c.update({title: $event ?? ''})" /></Field>
      <Field :label="t('description')"><Input :model-value="s.draft.description" @update:model-value="c.update({description: $event ?? ''})" /></Field>
      <div class="date-fields">
        <Field :label="t('date')"><Input :model-value="s.draft.date" type="date" @update:model-value="c.update({date: $event ?? ''})" /></Field>
        <Field :label="t('time')"><Input :model-value="s.draft.time" type="time" @update:model-value="c.update({time: $event ?? ''})" /></Field>
      </div>
      <p v-if="s.draft.fiscal">{{ t('legacy') }} · {{ s.draft.fiscal }}</p>
      <Row v-if="s.draft.photo" plain :label="t('photo')" icon="lu:image" />
      <p v-if="c.existing()" role="status">{{ t('saved') }}</p>
    </template>
    <template v-else-if="s.overlay === 'more'">
      <Row as="button" :label="t('duplicate')" icon="lu:copy" @click="c.duplicate()" />
      <Row as="button" :label="t('delete')" icon="lu:trash-2" tone="danger" @click="c.open('delete')" />
    </template>
    <template v-else-if="s.overlay === 'newAccount' || s.overlay === 'newCategory'">
      <Field :label="t('name')"><Input v-model="s.formName" autofocus data-testid="entity-name" /></Field>
      <template v-if="s.overlay === 'newAccount'">
        <Field :label="t('currency')"><Segmented v-model="s.formCurrency" :options="[{value:'RUB',label:'RUB'},{value:'USD',label:'USD'}]" /></Field>
        <Field :label="t('openingBalance')"><Input v-model="s.formBalance" inputmode="decimal" /></Field>
      </template>
    </template>
    <template v-else-if="s.overlay === 'balance'">
      <Field :label="t('currentBalance')"><Input v-model="s.formBalance" inputmode="decimal" data-testid="current-balance" /></Field>
      <p>{{ t('adjustmentHelp') }}</p>
      <output data-testid="adjustment-preview">{{ t('adjustment') }} · {{ c.balanceDelta() === null ? '—' : c.money(c.balanceDelta() ?? 0) }}</output>
    </template>
    <p v-if="s.error" role="alert" class="error">{{ s.error }}</p>
  </div>
</template>

<style scoped>
.overlay-content { display: flex; flex-direction: column; gap: 12px; min-width: 0; padding: 16px; }
.keypad { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
.keypad.calculator { grid-template-columns: repeat(4, minmax(0, 1fr)); }
/* Approved amount-keypad geometry: UX spec §11 uses 64px targets. */
.keypad :deep(.btn) { min-width: 0; padding-inline: 4px; height: var(--size-2xl); }
.keypad :deep(.icon-button) { width: 100%; height: var(--size-2xl); }
.account-name, p { margin: 0; color: var(--gray-11); font-size: var(--font-size-sm); overflow-wrap: anywhere; }
.result { min-height: var(--size-xs); font-size: var(--font-size-xl); font-variant-numeric: tabular-nums; }
.date-fields { display: flex; gap: 8px; }
.date-fields > * { flex: 1; min-width: 0; }
.error { color: var(--danger-11); }
</style>

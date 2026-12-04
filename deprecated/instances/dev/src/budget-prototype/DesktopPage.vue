<script setup lang="ts">
import { MiniAppShell } from '@arxhub/plugin-shell/ui'
import { Button, Field, Input, PageLayout, Row, Segmented, Strip } from '@arxhub/uikit/core'
import { computed } from 'vue'
import type { Prototype } from './controller'
import { t } from './messages'

const { c } = defineProps<{ c: Prototype }>()
const s = c.state
const selected = computed(() =>
  s.section === 'accountDetail' ? 'accounts' : s.section === 'history' || s.section === 'statistics' ? 'statistics' : s.section,
)
const entries = computed(() =>
  c.inContext().filter((entry) => s.section !== 'history' || (entry.categoryId === s.historyCategory && entry.kind === s.statsKind)),
)
const stats = computed(() =>
  [...s.categories.map((entry) => ({ id: entry.id as string | null, name: entry.name })), { id: null, name: t('noCategory') }]
    .map((entry) => ({
      ...entry,
      amount: c
        .inContext()
        .filter((tx) => tx.kind === s.statsKind && tx.categoryId === entry.id)
        .reduce((sum, tx) => sum + tx.amount, 0),
    }))
    .filter((entry) => entry.amount > 0),
)
const pie = computed(() => {
  const total = stats.value.reduce((sum, entry) => sum + entry.amount, 0)
  let offset = 0
  return stats.value
    .map((entry, index) => {
      const start = offset
      offset += (entry.amount / total) * 100
      return `var(--gray-${4 + (index % 6)}) ${start}% ${offset}%`
    })
    .join(', ')
})
const incomeTotal = computed(() => c.money(c.total('income')))
const expenseTotal = computed(() => c.money(c.total('expense')))
const balance = computed(() =>
  c.money(
    s.scope
      ? c.balance(s.scope)
      : s.accounts.filter((entry) => entry.currency === s.currency).reduce((sum, entry) => sum + c.balance(entry.id), 0),
  ),
)
function statsFor(kind: 'income' | 'expense') {
  s.statsKind = kind
  s.section = 'statistics'
}
</script>

<template>
  <MiniAppShell width-key="budget-prototype">
    <!-- shortcut: standalone navigation approximates TabType.nav; replace it when the Budget mini-app joins the shell. -->
    <template #rail><nav class="parts" :aria-label="t('prototypeParts')">
      <Strip :title="t('prototypeParts')" />
      <Row v-for="part in (['overview', 'accounts', 'categories'] as const)" :key="part" as="button" :label="t(part)" :selected="selected === part" @click="c.navigate(part)" />
      <Row v-if="s.section === 'statistics' || s.section === 'history'" as="button" :label="t('statistics')" :selected="selected === 'statistics'" @click="s.section = 'statistics'" />
    </nav></template>
    <PageLayout :title="t('prototype')" :description="t('notice')">
      <div class="page-content">
        <div class="page-controls">
          <Field :label="t('month')"><Input v-model="s.month" type="month" data-testid="month" /></Field>
          <Field :label="t('currency')"><Segmented v-model="s.currency" :options="[{ value: 'RUB', label: 'RUB' }, { value: 'USD', label: 'USD' }]" @update:model-value="s.scope = ''" /></Field>
        </div>
        <template v-if="s.section === 'accounts'">
          <Strip :title="t('accounts')"><template #actions><Button @click="c.create('newAccount')">{{ t('createAccount') }}</Button></template></Strip>
          <Row v-for="entry in s.accounts" :key="entry.id" as="button" :label="entry.name" :detail="c.money(c.balance(entry.id), entry.currency)" icon="lu:wallet" next @click="s.scope = entry.id; s.currency = entry.currency; s.section = 'accountDetail'" />
          <p v-if="!s.accounts.length">{{ t('noAccounts') }}</p>
        </template>
        <template v-else-if="s.section === 'categories'">
          <Strip :title="t('categories')"><template #actions><Button @click="c.create('newCategory')">{{ t('createCategory') }}</Button></template></Strip>
          <Row v-for="entry in s.categories" :key="entry.id" as="button" :label="entry.name" :icon="entry.icon" next @click="s.historyCategory = entry.id; s.statsKind = 'expense'; s.section = 'history'" />
        </template>
        <template v-else-if="s.section === 'statistics'">
          <Strip :title="t('statistics')"><template #actions><Button variant="secondary" @click="s.section = s.scope ? 'accountDetail' : 'overview'">{{ t('back') }}</Button></template></Strip>
          <div class="stats-kind"><Button :variant="s.statsKind === 'expense' ? 'primary' : 'secondary'" @click="s.statsKind = 'expense'">{{ t('expense') }}</Button><Button :variant="s.statsKind === 'income' ? 'primary' : 'secondary'" @click="s.statsKind = 'income'">{{ t('income') }}</Button></div>
          <div v-if="stats.length" class="distribution" :style="{ background: `conic-gradient(${pie})` }" role="img" :aria-label="t('statistics')" />
          <Row v-for="entry in stats" :key="entry.id ?? 'none'" as="button" :label="entry.name" :detail="`${c.money(entry.amount)} · ${Math.round(entry.amount / c.total(s.statsKind) * 100)}%`" next @click="s.historyCategory = entry.id; s.section = 'history'" />
          <p v-if="!stats.length">{{ t('noTransactions') }}</p>
        </template>
        <template v-else>
          <Strip v-if="s.section === 'history'" :title="`${t('history')} · ${c.category(s.historyCategory)?.name ?? t('noCategory')}`"><template #actions><Button variant="secondary" @click="s.section = 'statistics'">{{ t('back') }}</Button></template></Strip>
          <Strip v-else :title="s.scope ? c.account(s.scope)?.name : t('overview')"><template v-if="s.scope" #actions><Button variant="secondary" @click="c.navigate('accounts')">{{ t('back') }}</Button></template></Strip>
          <div class="overview-grid" :class="{ 'history-only': s.section === 'history' }">
            <section v-if="s.section !== 'history'" class="summary" :aria-label="t('balance')">
              <div class="balance"><span>{{ t('balance') }}</span><strong data-testid="balance">{{ balance }}</strong><Button v-if="s.scope" variant="secondary" @click="c.adjustBalance()">{{ t('editBalance') }}</Button></div>
              <Row as="button" :label="t('income')" :detail="incomeTotal" icon="lu:arrow-down-left" next data-testid="income-total" @click="statsFor('income')" />
              <Row as="button" :label="t('expense')" :detail="expenseTotal" icon="lu:arrow-up-right" next data-testid="expense-total" @click="statsFor('expense')" />
              <div v-if="s.scope" class="direct-actions"><Button @click="c.start('expense')">{{ t('expense') }}</Button><Button variant="secondary" @click="c.start('income')">{{ t('income') }}</Button><Button variant="secondary" @click="c.start('transfer')">{{ t('transfer') }}</Button></div>
            </section>
            <section class="ledger" :aria-label="t('transactions')">
              <Strip :title="t('transactions')" />
              <Row v-for="entry in entries" :key="entry.id" as="button" :data-testid="`transaction-${entry.id}`" :label="entry.title || c.category(entry.categoryId)?.name || t(entry.kind)" :detail="`${entry.date} · ${c.account(entry.accountId)?.name}${entry.toAccountId ? ' → ' + c.account(entry.toAccountId)?.name : ''}`" :icon="entry.kind === 'transfer' ? 'lu:arrow-left-right' : entry.kind === 'income' ? 'lu:arrow-down-left' : 'lu:arrow-up-right'" :hint="`${entry.kind === 'expense' ? '−' : entry.kind === 'income' ? '+' : ''}${c.money(entry.amount)}`" @click="c.edit(entry)" />
              <p v-if="!entries.length">{{ t('noTransactions') }}</p>
            </section>
          </div>
        </template>
      </div>
      <template #footer><Button v-if="s.section === 'accounts'" @click="c.create('newAccount')">{{ t('createAccount') }}</Button><Button v-else-if="s.section === 'history'" @click="c.start(s.statsKind, s.historyCategory)">{{ t(s.statsKind) }}</Button><Button v-else-if="s.accounts.length" data-testid="new-transaction" @click="c.open('choose')">{{ t('new') }}</Button><Button v-else @click="c.create('newAccount')">{{ t('createAccount') }}</Button></template>
    </PageLayout>
  </MiniAppShell>
</template>

<style scoped>
.parts { min-width: 0; }
.page-content { max-width: 960px; margin: 0 auto; display: flex; flex-direction: column; gap: 16px; }
.page-controls, .stats-kind, .direct-actions { display: flex; gap: 8px; flex-wrap: wrap; }
.page-controls > * { flex: 1; min-width: 160px; }
.overview-grid { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 24px; }
.overview-grid.history-only { grid-template-columns: minmax(0, 1fr); }
.summary, .ledger { min-width: 0; }
.distribution { width: 160px; height: 160px; border-radius: var(--radius-full); align-self: center; }
.balance { display: flex; flex-direction: column; align-items: flex-start; gap: 8px; padding: 16px 0; }
.balance strong { font-size: var(--font-size-xl); font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
p, .balance span { color: var(--gray-11); font-size: var(--font-size-sm); }
@media (max-width: 900px) { .overview-grid { grid-template-columns: minmax(0, 1fr); } }
</style>

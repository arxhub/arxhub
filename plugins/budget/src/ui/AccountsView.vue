<script setup lang="ts">
import { Button, EmptyState, IconButton, modals, Row } from '@arxhub/uikit/core'
import { toaster, useShellFrame } from '@arxhub/uikit/hooks'
import { computed, ref, watch } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance, type BudgetAccount } from '../model'
import AccountDialog from './AccountDialog.vue'
import { errorMessage, money } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

const { budget, logger } = useBudgetUi()
const touch = useShellFrame() === 'mobile'
const buttonSize = touch ? 'lg' : 'md'
const iconSize = touch ? 'xl' : 'md'
const view = budgetView(budget)
const dialogOpen = view.accountOpen
const editing = ref<BudgetAccount | undefined>()
const accounts = computed(() => budget.data.value.accounts.toSorted((a, b) => a.order - b.order))
watch(dialogOpen, (open) => {
  if (!open) editing.value = undefined
})

function create(): void {
  editing.value = undefined
  dialogOpen.value = true
}

function edit(account: BudgetAccount): void {
  editing.value = account
  dialogOpen.value = true
}

function used(account: BudgetAccount): boolean {
  return budget.data.value.transactions.some((entry) => entry.accountId === account.id || entry.toAccountId === account.id)
}

function confirmRemove(account: BudgetAccount): void {
  modals.openConfirmModal({
    title: t('accounts.removeQuestion'),
    children: t('common.removeTitle', { name: account.name }),
    labels: { confirm: t('accounts.remove'), cancel: t('common.cancel') },
    confirmProps: { danger: true },
    onConfirm: () => void remove(account),
  })
}

async function remove(account: BudgetAccount): Promise<void> {
  try {
    await budget.removeAccount(account)
    toaster.create({ title: t('accounts.removed'), description: account.name, type: 'success' })
  } catch (cause) {
    logger.error('[budget] could not remove account', cause)
    toaster.create({ title: t('accounts.removeFailed'), description: errorMessage(cause), type: 'error' })
  }
}
defineExpose({ create })
</script>

<template>
  <section class="section" :class="{ touch }" :aria-label="touch ? t('accounts.title') : undefined" :aria-labelledby="touch ? undefined : 'budget-accounts-heading'">
    <div class="section-head">
      <div>
        <h2 v-if="!touch" id="budget-accounts-heading">{{ t('accounts.title') }}</h2>
        <p>{{ t('accounts.description') }}</p>
      </div>
    </div>

    <EmptyState v-if="accounts.length === 0" icon="lu:wallet" :text="t('accounts.empty')">
      <template v-if="!touch" #actions><Button :size="buttonSize" @click="create">{{ t('accounts.createFirst') }}</Button></template>
    </EmptyState>
    <ul v-else class="list">
      <Row v-for="account in accounts" :key="account.id" as="li" plain wrap :data-account-id="account.id">
        <div class="row-main">
          <Button variant="ghost" :data-budget-link="account.id" @click="view.showTransactions({ accountId: account.id })">{{ account.name }}</Button>
          <span class="row-meta">{{
            t('accounts.meta', { currency: account.currency, balance: money(accountBalance(budget.data.value, account.id), account.currency) })
          }}</span>
        </div>
        <div class="row-actions">
          <Button variant="ghost" :size="buttonSize" :disabled="budget.busy.value" @click="view.addTransaction('expense', account.id)">{{ t('common.expense') }}</Button>
          <Button variant="ghost" :size="buttonSize" :disabled="budget.busy.value" @click="view.addTransaction('income', account.id)">{{ t('common.income') }}</Button>
          <IconButton icon="lu:arrow-right-left" :size="iconSize" :tooltip="t('common.transfer')" :disabled="budget.busy.value" @click="view.addTransaction('transfer', account.id)" />
          <IconButton
            icon="lu:pencil"
            :size="iconSize"
            :tooltip="t('accounts.edit')"
            :aria-label="t('accounts.editNamed', { name: account.name })"
            :disabled="budget.busy.value"
            @click="edit(account)"
          />
          <IconButton
            icon="lu:trash-2"
            :size="iconSize"
            :tooltip="t('accounts.remove')"
            :aria-label="t('accounts.removeNamed', { name: account.name })"
            :disabled="budget.busy.value || used(account)"
            @click="confirmRemove(account)"
          />
        </div>
      </Row>
    </ul>
    <p v-if="accounts.some(used)" class="footnote">{{ t('accounts.inUse') }}</p>
  </section>

  <AccountDialog v-model:open="dialogOpen" :previous="editing" />
</template>

<style scoped>
.section {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.section.touch .section-head {
  flex-direction: column;
}

h2,
.section-head p,
.footnote {
  margin: 0;
}

h2 {
  color: var(--gray-12);
  font-size: var(--font-size-lg);
  font-weight: var(--font-weight-semibold);
}

.section-head p,
.footnote {
  margin-top: 4px;
  color: var(--gray-11);
  font-size: var(--font-size-sm);
  line-height: var(--line-height-normal);
}

.list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.row-main {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.row-title {
  color: var(--gray-12);
  font-weight: var(--font-weight-medium);
}

.row-meta {
  color: var(--gray-11);
  font-size: var(--font-size-xs);
}

.row-actions {
  flex-wrap: wrap;
  display: flex;
  align-items: center;
  flex-shrink: 0;
  gap: 4px;
}
</style>

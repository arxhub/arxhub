<script setup lang="ts">
import { Button, EmptyState } from '@arxhub/uikit/core'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { errorMessage } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView, refreshBudget } from './budget-view'
import TransactionDialog from './TransactionDialog.vue'

const { budget, logger } = useBudgetUi()
const view = budgetView(budget)
const failure = computed(() => (budget.failure.value == null ? budget.error.value : errorMessage(budget.failure.value)))
</script>
<template>
  <div class="budget-page" data-testid="budget-page">
    <EmptyState role="status" v-if="budget.status.value === 'opening'" icon="lu:loader" :text="t('screen.opening')" :hint="t('screen.openingHint')" />
    <EmptyState role="alert" v-else-if="budget.status.value === 'failed'" icon="lu:triangle-alert" :text="t('screen.failed')" :hint="failure || t('screen.failedHint')">
      <template #actions><Button :disabled="budget.busy.value" @click="refreshBudget(budget, logger, false)">{{ t('common.retry') }}</Button></template>
    </EmptyState>
    <EmptyState v-else-if="budget.status.value === 'stopped'" :text="t('screen.stopped')" />
    <slot v-else />
    <TransactionDialog v-model:open="view.transactionOpen.value" :previous="view.editing.value" :initial-kind="view.newKind.value" :initial-account-id="view.newAccountId.value" />
  </div>
</template>
<style scoped>
.budget-page { height: 100%; min-height: 0; }
</style>

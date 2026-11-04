<script setup lang="ts">
import { Button, PageLayout } from '@arxhub/uikit/core'
import { useArxHub } from '@arxhub/uikit/hooks'
import { BudgetExtension } from '../budget-extension'
import { t } from '../i18n/messages'
import BudgetContent from './BudgetContent.vue'
import BudgetPeriod from './BudgetPeriod.vue'
import BudgetScreen from './BudgetScreen.vue'
import { budgetView, refreshBudget } from './budget-view'

const hub = useArxHub()
const budget = hub.extensions.get(BudgetExtension)
const view = budgetView(budget)
</script>
<template>
  <BudgetScreen>
    <PageLayout :title="t('type.title')">
      <template #actions>
        <Button variant="ghost" :disabled="budget.busy.value" @click="refreshBudget(budget, hub.logger, true)">{{ t('common.refresh') }}</Button>
        <Button :disabled="budget.busy.value" @click="view.section.value === 'accounts' ? view.accountOpen.value = true : view.addTransaction()">{{ view.section.value === 'accounts' ? t('accounts.new') : t('common.newTransaction') }}</Button>
      </template>
      <div class="desktop-budget"><BudgetPeriod /><BudgetContent columns /></div>
    </PageLayout>
  </BudgetScreen>
</template>
<style scoped>
.desktop-budget { max-width: 960px; }
</style>

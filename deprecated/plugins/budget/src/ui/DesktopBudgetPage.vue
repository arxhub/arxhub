<script setup lang="ts">
import { Button, PageLayout } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import BudgetContent from './BudgetContent.vue'
import BudgetPeriod from './BudgetPeriod.vue'
import BudgetScreen from './BudgetScreen.vue'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

const { budget } = useBudgetUi()
const view = budgetView(budget)
const wallet = view.wallet
</script>
<template>
  <BudgetScreen>
    <PageLayout :title="t('type.title')">
      <template #actions>
        <Button :disabled="budget.busy.value" @click="view.section.value === 'accounts' ? view.accountOpen.value = true : view.addTransaction(undefined, wallet?.id)">{{ view.section.value === 'accounts' ? t('accounts.new') : t('common.newTransaction') }}</Button>
      </template>
      <div class="desktop-budget" :class="{ overview: view.section.value === 'overview' && !view.statistic.value }">
        <BudgetPeriod />
        <BudgetContent columns>
          <template v-if="$slots.balance" #balance><slot name="balance" /></template>
          <template v-if="$slots.check" #check="row"><slot name="check" v-bind="row" /></template>
          <template v-if="$slots.meta" #meta="row"><slot name="meta" v-bind="row" /></template>
        </BudgetContent>
      </div>
    </PageLayout>
  </BudgetScreen>
</template>
<style scoped>
.desktop-budget { max-width: 960px; container-type: inline-size; }
.desktop-budget.overview { max-width: 1200px; }
</style>

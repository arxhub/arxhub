<script setup lang="ts">
import { BottomSheet, Button, Icon, PageLayout, Row } from '@arxhub/uikit/core'
import { ref } from 'vue'
import { t } from '../i18n/messages'
import BudgetAccountBalances from './BudgetAccountBalances.vue'
import BudgetContent from './BudgetContent.vue'
import BudgetScreen from './BudgetScreen.vue'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'

const { budget } = useBudgetUi()
const view = budgetView(budget)
const wallet = view.wallet
const choosingWallet = ref(false)

function selectWallet(id?: string) {
  view.selectWallet(id)
  choosingWallet.value = false
}
</script>
<template>
  <BudgetScreen>
    <PageLayout :title="t('type.title')">
      <div v-if="budget.data.value.accounts.length && (view.section.value === 'overview' || view.section.value === 'transactions')" class="scope">
        <Button v-if="budget.data.value.accounts.length > 1" variant="secondary" :icon="wallet?.icon ?? 'lu:wallet'" aria-haspopup="dialog"
          :aria-label="t('summary.walletChoice', { name: wallet?.name ?? t('summary.allWallets') })" @click="choosingWallet = true">
          <span class="wallet-name">{{ wallet?.name ?? t('summary.allWallets') }}</span><Icon name="lu:chevron-down" :size="16" />
        </Button>
        <span v-else>{{ wallet?.name }}</span>
      </div>
      <BudgetContent />
    </PageLayout>
    <BottomSheet :open="choosingWallet" :title="t('summary.wallets')" @close="choosingWallet = false">
      <Row as="button" type="button" icon="lu:wallet" :label="t('summary.allWallets')" list :checked="!wallet" :aria-current="!wallet ? 'true' : undefined" @click="selectWallet()" />
      <BudgetAccountBalances :accounts="budget.data.value.accounts" :data="budget.data.value" :selected-id="wallet?.id" @select="selectWallet" />
    </BottomSheet>
  </BudgetScreen>
</template>
<style scoped>
.scope { display: flex; margin-block-end: var(--space-2); align-items: center; }
.scope button { max-width: 100%; }
.wallet-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>

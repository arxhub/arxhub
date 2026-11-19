<script setup lang="ts">
import { BottomSheet, Button, EmptyState, Icon, PageLayout, Row } from '@arxhub/uikit/core'
import { computed, ref } from 'vue'
import { t } from '../i18n/messages'
import { monthName } from '../months'
import BudgetAccountBalances from './BudgetAccountBalances.vue'
import BudgetBalance from './BudgetBalance.vue'
import BudgetContent from './BudgetContent.vue'
import BudgetMonthsSheet from './BudgetMonthsSheet.vue'
import BudgetScreen from './BudgetScreen.vue'
import BudgetSummary from './BudgetSummary.vue'
import { displayDay } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'
import TransactionsView from './TransactionsView.vue'

const { budget } = useBudgetUi()
const view = budgetView(budget)
const wallet = view.wallet
const choosingWallet = ref(false)

const overview = computed(() => view.section.value === 'overview')
const reportVisible = computed(() => view.totalsOpen.value && overview.value && !view.statistic.value)
const periodLabel = computed(() => {
  const range = view.range.value
  return range ? `${displayDay(range.start)} – ${displayDay(range.end)}` : monthName(view.month.value)
})
const choosingMonth = ref(false)

function createAccount() {
  view.navigate('accounts')
  view.accountOpen.value = true
}

function selectWallet(id?: string) {
  view.selectWallet(id)
  choosingWallet.value = false
}
</script>
<template>
  <BudgetScreen>
    <PageLayout :title="t('type.title')">
      <template v-if="budget.data.value.accounts.length && (overview || view.section.value === 'transactions')" #actions>
        <Button v-if="budget.data.value.accounts.length > 1" class="wallet-trigger" align="start" variant="ghost" :icon="wallet?.icon"
          aria-haspopup="dialog" :aria-label="t('summary.walletChoice', { name: wallet?.name ?? t('summary.allWallets') })" @click="choosingWallet = true">
          <span class="wallet-name">{{ wallet?.name ?? t('summary.allWallets') }}</span><Icon name="lu:chevron-down" :size="16" />
        </Button>
        <span v-else class="wallet-name single">{{ wallet?.name }}</span>
      </template>

      <section v-if="overview" class="budget-overview" data-testid="budget-summary">
        <EmptyState v-if="!budget.data.value.accounts.length" icon="lu:wallet" :text="t('summary.noAccounts')">
          <template #actions><Button @click="createAccount">{{ t('accounts.createFirst') }}</Button></template>
        </EmptyState>
        <BudgetSummary v-else-if="view.statistic.value" />
        <template v-else>
          <BudgetBalance />
          <section class="period" :aria-label="periodLabel">
            <div class="period-summary-band">
              <div class="period-head">
                <Button variant="ghost" icon="lu:calendar" :aria-label="t('month.choosePeriod')" aria-haspopup="dialog" @click="choosingMonth = true">
                  {{ periodLabel }}
                </Button>
                <Button variant="ghost" aria-haspopup="dialog" @click="view.totalsOpen.value = true">{{ t('summary.totals') }}<Icon name="lu:chevron-right" :size="16" /></Button>
              </div>
              <BudgetSummary highlights />
            </div>
            <TransactionsView embedded :month="view.month.value" :range="view.range.value"
              :filter="wallet ? { accountId: wallet.id } : undefined" @add="view.addTransaction(undefined, wallet?.id)" @edit="view.editTransaction($event)" />
          </section>
        </template>
      </section>
      <BudgetContent v-else />
    </PageLayout>
    <BottomSheet :open="reportVisible" variant="full" inset :title="t('summary.totals')" @close="view.totalsOpen.value = false">
      <p class="report-period">{{ periodLabel }} · {{ wallet?.name ?? t('summary.allWallets') }}</p>
      <BudgetSummary />
    </BottomSheet>
    <BottomSheet :open="choosingMonth" :title="t('type.months')" @close="choosingMonth = false">
      <BudgetMonthsSheet v-if="choosingMonth" months-only @picked="choosingMonth = false" />
    </BottomSheet>
    <BottomSheet :open="choosingWallet" :title="t('summary.wallets')" @close="choosingWallet = false">
      <Row as="button" type="button" icon="lu:wallet" :label="t('summary.allWallets')" list :checked="!wallet" :aria-current="!wallet ? 'true' : undefined" @click="selectWallet()" />
      <BudgetAccountBalances :accounts="budget.data.value.accounts" :data="budget.data.value" :selected-id="wallet?.id" @select="selectWallet" />
    </BottomSheet>
  </BudgetScreen>
</template>
<style scoped>
.budget-overview, .period { display: grid; min-width: 0; align-content: start; }
.budget-overview { gap: var(--size-xs-half); }
.period { gap: var(--size-xs-half); }
.period-summary-band { margin-inline: calc(-1 * var(--size-xs-half)); background: var(--gray-2); }
.period-head { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: var(--space-2); }
.report-period { margin: 0; color: var(--gray-11); }
.wallet-trigger, .single { max-inline-size: min(58vw, 15rem); }
.wallet-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.single { color: var(--gray-11); }
</style>

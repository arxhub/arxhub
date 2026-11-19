<script setup lang="ts">
import { useStageVisible } from '@arxhub/plugin-shell/ui'
// biome-ignore lint/style/useImportType: PageLayout also renders in the template
import { BottomSheet, Button, EmptyState, Icon, IconButton, PageLayout, Row, SearchField } from '@arxhub/uikit/core'
import { useBackStack } from '@arxhub/uikit/hooks'
import { computed, nextTick, ref, useId, watch } from 'vue'
import { t } from '../i18n/messages'
import { monthName } from '../months'
import AccountsView from './AccountsView.vue'
import BudgetAccountBalances from './BudgetAccountBalances.vue'
import BudgetBalance from './BudgetBalance.vue'
import BudgetMonthsSheet from './BudgetMonthsSheet.vue'
import BudgetScreen from './BudgetScreen.vue'
import BudgetSummary from './BudgetSummary.vue'
import { displayDay } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import { budgetView } from './budget-view'
import CategoriesView from './CategoriesView.vue'
import PlacesView from './PlacesView.vue'
import TransactionsView from './TransactionsView.vue'

const { budget } = useBudgetUi()
const view = budgetView(budget)
const wallet = view.wallet
const choosingWallet = ref(false)
const balanceDescription = useId()

const overview = computed(() => view.section.value === 'overview')
const reportVisible = computed(() => view.reportOpen.value && overview.value && !view.statistic.value)
const periodLabel = computed(() => {
  const range = view.range.value
  return range ? `${displayDay(range.start)} – ${displayDay(range.end)}` : monthName(view.month.value)
})
const choosingMonth = ref(false)

const page = ref<InstanceType<typeof PageLayout>>()
const collection = ref<{ create(): void }>()
const searching = ref(false)
const section = view.section
const journal = computed(() => view.activeJournal)
const detail = computed(() => section.value === 'transactions' && Object.keys(view.filter.value).length > 0)
const depth = computed(
  () =>
    Number(view.reportOpen.value) +
    Number(Boolean(view.reportWalletId.value)) +
    Number(Boolean(view.statistic.value)) +
    Number(detail.value) +
    Number(searching.value),
)
const hasJournal = computed(
  () =>
    !!budget.data.value.accounts.length &&
    (section.value === 'transactions' || (overview.value && !view.statistic.value && !reportVisible.value)),
)
const title = computed(() => {
  if (detail.value) {
    const { categoryId, accountId } = view.filter.value
    if (categoryId === null) return t('common.uncategorized')
    if (categoryId) return budget.data.value.categories.find((c) => c.id === categoryId)?.name ?? t('common.unknownCategory')
    if (accountId) return budget.data.value.accounts.find((a) => a.id === accountId)?.name ?? t('common.unknownAccount')
  }
  if (overview.value && view.statistic.value) return t(view.statistic.value === 'income' ? 'summary.incomeStats' : 'summary.expenseStats')
  if (reportVisible.value) return t('summary.totals')
  return section.value === 'overview' ? t('type.title') : t(`${section.value}.title`)
})
const floatingAction = computed(() => {
  if (depth.value) return
  const current = section.value
  if (!hasJournal.value && (current === 'transactions' || current === 'overview')) return
  const label = current === 'transactions' || current === 'overview' ? t('common.newTransaction') : t(`${current}.new`)
  return { icon: 'lu:plus', label, disabled: budget.busy.value }
})
function add() {
  if (collection.value) collection.value.create()
  else view.addTransaction(undefined, wallet.value?.id)
}
function goUp() {
  if (searching.value) searching.value = false
  else if (detail.value) view.back()
  else if (view.statistic.value) view.statistic.value = null
  else if (view.reportWalletId.value) view.reportWalletId.value = undefined
  else view.reportOpen.value = false
}
const visible = useStageVisible()
useBackStack(
  () => visible.value && depth.value > 0,
  () => {
    goUp()
    if (depth.value > 0) return false
  },
)
watch(section, () => {
  searching.value = false
})
const positions = new Map<number, { top: number; link?: string }>()
watch(depth, async (next, previous) => {
  const viewport = page.value?.viewport
  if (!viewport) return
  if (next > previous)
    positions.set(previous, {
      top: viewport.scrollTop,
      link:
        reportVisible.value && view.reportWalletId.value
          ? 'report-wallet'
          : (document.activeElement as HTMLElement)?.closest<HTMLElement>('[data-budget-link]')?.dataset.budgetLink,
    })
  const target = next < previous ? positions.get(next) : undefined
  await nextTick()
  viewport.scrollTop = target?.top ?? 0
  if (target?.link) page.value?.$el.querySelector(`[data-budget-link="${CSS.escape(target.link)}"]`)?.focus({ preventScroll: true })
})

function createAccount() {
  view.navigate('accounts')
  view.accountOpen.value = true
}

function selectWallet(id?: string) {
  if (reportVisible.value) view.reportWalletId.value = id
  else view.selectWallet(id)
  choosingWallet.value = false
}
</script>
<template>
  <BudgetScreen>
    <PageLayout ref="page" :title="title" :floating-action="floatingAction" @action="add">
      <template v-if="depth" #leading><IconButton size="xl" icon="lu:arrow-left" :aria-label="t('screen.back')" @click="goUp" /></template>
      <template v-if="searching" #title>
        <SearchField v-model="journal.query" flush autofocus enterkeyhint="search" @keydown.enter.prevent="($event.target as HTMLInputElement).blur()" :placeholder="t('transactions.search')" :aria-label="t('transactions.search')" @keydown.esc="goUp" />
      </template>
      <template v-else-if="hasJournal && !detail" #title>
        <Button v-if="budget.data.value.accounts.length > 1" class="wallet-trigger" align="start" variant="ghost"
          :aria-describedby="balanceDescription" aria-haspopup="dialog" :aria-label="t('summary.walletChoice', { name: wallet?.name ?? t('summary.allWallets') })" @click="choosingWallet = true">
          <span class="wallet-caption"><span class="wallet-name">{{ wallet?.name ?? t('summary.allWallets') }}</span><Icon name="lu:chevron-down" :size="16" /></span>
          <span :id="balanceDescription"><BudgetBalance compact /></span>
        </Button>
        <div v-else class="wallet-trigger single"><span class="wallet-name">{{ wallet?.name }}</span><BudgetBalance compact /></div>
      </template>
      <template v-if="hasJournal && !searching" #actions>
        <IconButton size="xl" icon="lu:search" data-budget-link="search" :aria-label="t('transactions.search')" @click="searching = true" />
      </template>

      <section v-if="reportVisible" class="report" data-testid="budget-totals">
        <BudgetBalance />
        <p class="report-period">{{ periodLabel }} <Button v-if="!view.walletId.value && budget.data.value.accounts.length > 1" variant="ghost" icon="lu:wallet"
          data-budget-link="report-wallet" aria-haspopup="dialog" @click="choosingWallet = true">{{ wallet?.name ?? t('summary.allWallets') }} <Icon name="lu:chevron-down" :size="16" /></Button>
          <span v-else>{{ wallet?.name }}</span></p>
        <BudgetSummary report />
      </section>
      <section v-else-if="(overview && !searching) || (section === 'transactions' && !budget.data.value.accounts.length)" class="budget-overview" data-testid="budget-summary">
        <EmptyState v-if="!budget.data.value.accounts.length" icon="lu:wallet" :text="t('summary.noAccounts')">
          <template #actions><Button @click="createAccount">{{ t('accounts.createFirst') }}</Button></template>
        </EmptyState>
        <BudgetSummary v-else-if="view.statistic.value" />
        <TransactionsView v-else embedded :month="view.month.value" :range="view.range.value"
          :filter="wallet ? { accountId: wallet.id } : undefined" @edit="view.editTransaction($event)">
          <template #summary><BudgetSummary glance /></template>
          <template #period>
            <h1 class="period-title">
              <Button class="period-picker" align="start" variant="ghost" :aria-label="t('month.choosePeriod')" aria-haspopup="dialog" @click="choosingMonth = true">
                <span>{{ periodLabel }}</span><Icon name="lu:chevron-down" :size="16" />
              </Button>
            </h1>
          </template>
        </TransactionsView>
      </section>
      <TransactionsView v-else-if="searching || section === 'transactions'" :searching="searching" :month="view.month.value" :range="view.range.value"
        :filter="wallet ? { accountId: wallet.id, ...view.filter.value } : view.filter.value" @edit="view.editTransaction($event)" />
      <AccountsView v-else-if="section === 'accounts'" ref="collection" />
      <CategoriesView v-else-if="section === 'categories'" ref="collection" />
      <PlacesView v-else-if="section === 'places'" ref="collection" />
    </PageLayout>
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
.budget-overview, .report { min-width: 0; }
.report { display: grid; gap: var(--size-xs-half); }
.report-period { display: flex; align-items: center; flex-wrap: wrap; gap: var(--space-2); margin: 0; color: var(--gray-11); }
.report-period button { max-width: 100%; height: auto; min-height: var(--size-xl); white-space: normal; overflow-wrap: anywhere; }
.wallet-trigger { display: grid; align-content: center; justify-items: start; gap: 0; max-width: 100%; height: auto; min-height: var(--size-xl); padding-inline: 0; }
.wallet-caption { display: flex; align-items: center; gap: 4px; max-width: 100%; }
.wallet-trigger > span { min-width: 0; }
.wallet-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.single { min-width: 0; }
.wallet-name { color: var(--gray-11); font-size: var(--font-size-sm); }
.period-title { margin: 0; }
.period-picker { max-width: 100%; height: auto; min-height: var(--size-xl); padding-inline: 0; color: var(--gray-12); }
.period-picker span { font-size: var(--font-size-md); font-weight: var(--font-weight-medium); line-height: var(--line-height-tight); white-space: normal; overflow-wrap: anywhere; }
</style>

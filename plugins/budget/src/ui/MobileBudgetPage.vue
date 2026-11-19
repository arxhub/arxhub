<script setup lang="ts">
import { useStageVisible } from '@arxhub/plugin-shell/ui'
// biome-ignore lint/style/useImportType: PageLayout also renders in the template
import { Button, EmptyState, IconButton, PageLayout, SearchField } from '@arxhub/uikit/core'
import { useBackStack } from '@arxhub/uikit/hooks'
import { computed, nextTick, ref, watch, watchEffect } from 'vue'
import { t } from '../i18n/messages'
import { monthName } from '../months'
import AccountsView from './AccountsView.vue'
import BudgetBalance from './BudgetBalance.vue'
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

const overview = computed(() => view.section.value === 'overview')
const reportVisible = computed(() => view.reportOpen.value && overview.value && !view.statistic.value)
const periodLabel = computed(() => {
  const range = view.range.value
  return range ? `${displayDay(range.start)} – ${displayDay(range.end)}` : monthName(view.month.value)
})

const page = ref<InstanceType<typeof PageLayout>>()
const collection = ref<{ create(): void }>()
const searching = view.searching
const section = view.section
const journal = computed(() => view.activeJournal)
const detail = computed(() => section.value === 'transactions' && Object.keys(view.filter.value).length > 0)
const depth = computed(
  () =>
    Number(view.reportOpen.value) +
    Number(view.reportWalletId.value !== undefined) +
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
const visible = useStageVisible()
watchEffect((onCleanup) => {
  if (!visible.value || depth.value) return
  const current = section.value
  if (!hasJournal.value && (current === 'transactions' || current === 'overview')) return
  const label = current === 'transactions' || current === 'overview' ? t('common.newTransaction') : t(`${current}.new`)
  view.pageActions.value = [{ id: 'budget.add', icon: 'lu:plus', label, disabled: budget.busy.value, onSelect: add }]
  onCleanup(() => {
    view.pageActions.value = undefined
  })
})
function add() {
  if (collection.value) collection.value.create()
  else view.addTransaction(undefined, wallet.value?.id)
}
function goUp() {
  if (searching.value) searching.value = false
  else if (detail.value) view.back()
  else if (view.statistic.value) view.statistic.value = null
  else if (view.reportWalletId.value !== undefined) view.reportWalletId.value = undefined
  else view.reportOpen.value = false
}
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
      link: (document.activeElement as HTMLElement)?.closest<HTMLElement>('[data-budget-link]')?.dataset.budgetLink,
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
</script>
<template>
  <BudgetScreen>
    <PageLayout ref="page" :title="title">
      <template v-if="depth" #leading><IconButton size="xl" icon="lu:arrow-left" :aria-label="t('screen.back')" @click="goUp" /></template>
      <template v-if="searching" #title>
        <SearchField v-model="journal.query" flush autofocus enterkeyhint="search" @keydown.enter.prevent="($event.target as HTMLInputElement).blur()" :placeholder="t('transactions.search')" :aria-label="t('transactions.search')" @keydown.esc="goUp" />
      </template>
      <template v-else-if="hasJournal && !detail" #title>
        <div class="balance-heading"><span>{{ wallet ? t('summary.walletBalance') : t('summary.totalBalance') }}</span><BudgetBalance compact /></div>
      </template>
      <template v-if="hasJournal && !searching" #actions>
        <IconButton size="xl" icon="lu:search" data-budget-link="search" :aria-label="t('transactions.search')" @click="searching = true" />
      </template>

      <section v-if="reportVisible" class="report" data-testid="budget-totals">
        <BudgetBalance />
        <p class="report-period">{{ periodLabel }}</p>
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
            <h1 class="period-title">{{ periodLabel }}</h1>
          </template>
        </TransactionsView>
      </section>
      <TransactionsView v-else-if="searching || section === 'transactions'" :searching="searching" :month="view.month.value" :range="view.range.value"
        :filter="wallet ? { accountId: wallet.id, ...view.filter.value } : view.filter.value" @edit="view.editTransaction($event)" />
      <AccountsView v-else-if="section === 'accounts'" ref="collection" />
      <CategoriesView v-else-if="section === 'categories'" ref="collection" />
      <PlacesView v-else-if="section === 'places'" ref="collection" />
    </PageLayout>
  </BudgetScreen>
</template>
<style scoped>
.budget-overview, .report { min-width: 0; }
.report { display: grid; gap: var(--size-xs-half); }
.report-period { margin: 0; color: var(--gray-11); }
.balance-heading { display: grid; }
.balance-heading > span:first-child { color: var(--gray-11); font-size: var(--font-size-sm); }
.period-title { margin: 0; font-size: var(--font-size-md); font-weight: var(--font-weight-medium); }
</style>

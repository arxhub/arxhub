<script setup lang="ts">
import type { BudgetData, BudgetPlace } from '@arxhub/plugin-budget'
import {
  AccountDialog,
  BudgetMonthsSheet,
  BudgetNav,
  BudgetPage,
  BudgetSectionList,
  BudgetUiKey,
  type BudgetUiPort,
  budgetType,
  budgetView,
  CategoryDialog,
  TransactionDialog,
} from '@arxhub/plugin-budget/ui'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed, provide, ref, shallowRef } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import ShellExample from '../shell/ShellExample.vue'
import { addJournalMonth, type BalanceScenario, convertFixtureAmount, estimateFixtureBalance, extraBalanceAccounts } from './balance-fixture'
import ReconciliationExample from './ReconciliationExample.vue'

const props = defineProps<{
  state?: 'populated' | 'empty' | 'error' | 'opening'
  section?: 'overview' | 'transactions' | 'accounts' | 'categories' | 'places'
  surface?: 'page' | 'account' | 'category' | 'transaction' | 'nav' | 'months' | 'reconciliation'
  quickExpenseEntry?: boolean
  editing?: boolean
  balanceScenario?: BalanceScenario
}>()
const data = shallowRef<BudgetData>({
  version: 3,
  accounts:
    props.state === 'empty'
      ? []
      : [
          {
            id: 'cash',
            name: props.balanceScenario ? 'Сбербанк' : 'Наличные',
            currency: 'RUB',
            openingBalance: ['banks', 'overview'].includes(props.balanceScenario ?? '') ? 150000 : 250000,
            icon: props.balanceScenario ? 'lu:credit-card' : 'lu:wallet',
            tone: props.balanceScenario ? 'green' : 'cyan',
            order: 0,
            includeInBalance: true,
          },
          ...extraBalanceAccounts(props.balanceScenario),
        ],
  categories: props.state === 'empty' ? [] : [{ id: 'food', name: 'Продукты', icon: 'lu:shopping-cart', tone: 'green', order: 0 }],
  places: props.state === 'empty' ? [] : [{ id: 'shop', name: 'Магазин у дома', categoryId: 'food', latitude: 54.7104, longitude: 20.4522 }],
  transactions:
    props.state === 'empty'
      ? []
      : [
          {
            id: 'purchase',
            accountId: 'cash',
            categoryId: 'food',
            kind: 'expense',
            amount: 42850,
            date: '2026-07-01',
            note: 'Продукты на неделю',
            title: 'Покупки',
            time: '12:30',
            toAccountId: null,
            placeId: 'shop',
            items: [],
            attachments: [],
            fiscalReceipt: null,
          },
        ],
})
if (data.value.accounts.some((entry) => entry.id === 'second-bank')) {
  data.value.transactions.push({
    ...data.value.transactions[0],
    id: 'lunch',
    title: 'Обед в кафе',
    accountId: 'second-bank',
    amount: 50000,
    placeId: null,
    note: '',
  })
}
if (data.value.accounts.length && (props.balanceScenario === 'banks' || props.balanceScenario === 'overview')) addJournalMonth(data.value)
if (props.balanceScenario === 'overview' && data.value.accounts.length) {
  data.value.transactions.push(
    {
      ...data.value.transactions[0],
      id: 'museum',
      accountId: 'reserve',
      title: 'Билет в музей',
      date: '2026-07-19',
      amount: 1250,
      categoryId: 'leisure',
      placeId: null,
      note: '',
    },
    {
      ...data.value.transactions[0],
      id: 'book',
      accountId: 'dollars',
      title: 'Электронная книга',
      date: '2026-07-13',
      amount: 800,
      categoryId: 'leisure',
      placeId: null,
      note: '',
    },
  )
}
if (props.balanceScenario === 'portfolio') {
  for (const account of data.value.accounts.filter((item) => item.currency !== 'RUB')) {
    data.value.transactions.push({ ...data.value.transactions[0], id: account.id, accountId: account.id, title: account.name, amount: 100 })
  }
}
if (props.surface === 'reconciliation') {
  Object.assign(data.value.accounts[0], { name: 'Сбербанк', openingBalance: 1400000, icon: 'lu:credit-card' })
  const purchase = data.value.transactions[0]
  data.value.transactions = [
    { ...purchase, id: 'coffee', title: 'Кофейня', time: '09:15', amount: 70000 },
    { ...purchase, id: 'pharmacy', title: 'Аптека', time: '18:10', amount: 32000 },
  ].map((entry) => ({ ...entry, date: '2026-11-20', placeId: null, categoryId: null, note: '' }))
}
const status = ref<BudgetUiPort['status']['value']>(props.state === 'error' ? 'failed' : props.state === 'opening' ? 'opening' : 'ready')
const failure = shallowRef<unknown>(props.state === 'error' ? new Error('Не удалось открыть данные бюджета') : null)
function replace<T extends { id: string }>(rows: T[], value: T) {
  return rows.some((entry) => entry.id === value.id) ? rows.map((entry) => (entry.id === value.id ? value : entry)) : [...rows, value]
}
const port: BudgetUiPort = {
  data,
  status,
  failure,
  error: ref(null),
  busy: ref(false),
  async refresh() {
    status.value = 'ready'
    failure.value = null
  },
  async saveAccount(input, previous) {
    const value = {
      icon: 'lu:wallet',
      tone: 'cyan',
      order: data.value.accounts.length,
      includeInBalance: true,
      ...previous,
      ...input,
      id: previous?.id ?? crypto.randomUUID(),
    }
    data.value = { ...data.value, accounts: replace(data.value.accounts, value) }
    return value
  },
  async updateAccount(input, previous, balance) {
    return port.saveAccount({ ...input, openingBalance: previous.openingBalance + balance.target - balance.expected }, previous)
  },
  async removeAccount(previous) {
    data.value = { ...data.value, accounts: data.value.accounts.filter((entry) => entry.id !== previous.id) }
  },
  async saveCategory(input, previous) {
    const value = {
      icon: 'lu:tag',
      tone: 'cyan',
      order: data.value.categories.length,
      ...previous,
      ...input,
      id: previous?.id ?? crypto.randomUUID(),
    }
    data.value = { ...data.value, categories: replace(data.value.categories, value) }
    return value
  },
  async removeCategory(previous) {
    data.value = { ...data.value, categories: data.value.categories.filter((entry) => entry.id !== previous.id) }
  },
  async savePlace(input, previous) {
    const value: BudgetPlace = { categoryId: null, ...previous, ...input, id: previous?.id ?? crypto.randomUUID() }
    data.value = { ...data.value, places: replace(data.value.places, value) }
    return value
  },
  async removePlace(previous) {
    data.value = { ...data.value, places: data.value.places.filter((entry) => entry.id !== previous.id) }
  },
  async saveTransaction(input, previous) {
    const value = { title: '', time: null, toAccountId: null, ...previous, ...input, id: previous?.id ?? crypto.randomUUID() }
    data.value = { ...data.value, transactions: replace(data.value.transactions, value) }
    return value
  },
  async duplicateTransaction(previous, when) {
    return port.saveTransaction({ ...previous, ...when })
  },
  async removeTransaction(previous) {
    data.value = { ...data.value, transactions: data.value.transactions.filter((entry) => entry.id !== previous.id) }
  },
  async locate() {
    return { latitude: 54.7104, longitude: 20.4522, accuracy: 10 }
  },
  async scanReceiptPhoto() {
    return null
  },
  async addReceiptPhoto(file) {
    return { id: crypto.randomUUID(), path: 'receipts/example.png', name: file.name, mimeType: file.type, size: file.size }
  },
  async readReceiptPhoto() {
    return new Blob([], { type: 'image/png' })
  },
  async discardReceiptPhoto() {},
  async lookupReceipt(receipt) {
    return { fiscalReceipt: receipt, merchantName: 'Магазин у дома', address: 'Калининград', items: [] }
  },
}
const scenario = props.balanceScenario
provide(BudgetUiKey, {
  budget: port,
  quickExpenseEntry: props.quickExpenseEntry,
  convertAmount: scenario ? (minor, from, to) => convertFixtureAmount(minor, from, to, scenario) : undefined,
  estimateBalance: scenario ? (currency) => estimateFixtureBalance(data.value, currency, scenario) : undefined,
  logger: { info() {}, warn() {}, error() {} },
})
// biome-ignore lint/correctness/useHookAtTopLevel: Vue script setup is the component setup function
const framed = useShellFrame() === 'mobile' && (!props.surface || props.surface === 'page')
const app = framed ? budgetType(port, BudgetPage, BudgetNav, BudgetSectionList) : undefined
const view = budgetView(port)
if (props.quickExpenseEntry) view.addTransaction('expense', data.value.accounts[0]?.id)
else view.month.value = props.surface === 'reconciliation' ? '2026-11' : '2026-07'
view.section.value = props.section ?? 'overview'
const open = ref(true)
const previousAccount = computed(() => (props.editing ? data.value.accounts[0] : undefined))
const previousCategory = computed(() => (props.editing ? data.value.categories[0] : undefined))
const previousTransaction = computed(() => (props.editing ? data.value.transactions[0] : undefined))
</script>
<template><ExampleOverlays v-if="!framed" />
  <AccountDialog v-if="surface === 'account'" v-model:open="open" :previous="previousAccount" />
  <CategoryDialog v-else-if="surface === 'category'" v-model:open="open" :previous="previousCategory" />
  <TransactionDialog v-else-if="surface === 'transaction'" v-model:open="open" :previous="previousTransaction" />
  <BudgetNav v-else-if="surface === 'nav'" />
  <BudgetMonthsSheet v-else-if="surface === 'months'" />
  <ShellExample v-else-if="app" :initial-app="app" />
  <ReconciliationExample v-else-if="surface === 'reconciliation'" :data="data" />
  <BudgetPage v-else />
</template>

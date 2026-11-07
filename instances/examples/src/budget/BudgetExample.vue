<script setup lang="ts">
import type { BudgetData, BudgetPlace } from '@arxhub/plugin-budget'
import {
  AccountDialog,
  BudgetMonthsSheet,
  BudgetNav,
  BudgetPage,
  BudgetUiKey,
  type BudgetUiPort,
  budgetView,
  CategoryDialog,
  TransactionDialog,
} from '@arxhub/plugin-budget/ui'
import { computed, provide, ref, shallowRef } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'

const props = defineProps<{
  state?: 'populated' | 'empty' | 'error' | 'opening'
  section?: 'overview' | 'transactions' | 'accounts' | 'categories' | 'places'
  surface?: 'page' | 'account' | 'category' | 'transaction' | 'nav' | 'months'
  editing?: boolean
}>()
const data = shallowRef<BudgetData>({
  version: 3,
  accounts:
    props.state === 'empty'
      ? []
      : [
          {
            id: 'cash',
            name: 'Наличные',
            currency: 'RUB',
            openingBalance: 250000,
            icon: 'lu:wallet',
            tone: 'cyan',
            order: 0,
            includeInBalance: true,
          },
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
provide(BudgetUiKey, { budget: port, logger: { info() {}, warn() {}, error() {} } })
const view = budgetView(port)
view.month.value = '2026-07'
view.section.value = props.section ?? 'overview'
const open = ref(true)
const previousAccount = computed(() => (props.editing ? data.value.accounts[0] : undefined))
const previousCategory = computed(() => (props.editing ? data.value.categories[0] : undefined))
const previousTransaction = computed(() => (props.editing ? data.value.transactions[0] : undefined))
</script>
<template><ExampleOverlays />
  <AccountDialog v-if="surface === 'account'" v-model:open="open" :previous="previousAccount" />
  <CategoryDialog v-else-if="surface === 'category'" v-model:open="open" :previous="previousCategory" />
  <TransactionDialog v-else-if="surface === 'transaction'" v-model:open="open" :previous="previousTransaction" />
  <BudgetNav v-else-if="surface === 'nav'" />
  <BudgetMonthsSheet v-else-if="surface === 'months'" />
  <BudgetPage v-else />
</template>

import type { Logger } from '@arxhub/logger'
import type { ObjectBar } from '@arxhub/plugin-shell'
import { toaster } from '@arxhub/uikit/hooks'
import { computed, reactive, ref, shallowRef } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetTransaction, TransactionKind } from '../model'
import { budgetMonths, monthName } from '../months'
import {
  type BudgetSection,
  type DateRange,
  errorMessage,
  isValidMonth,
  type JournalCriteria,
  localMonth,
  money,
  type TransactionFilter,
} from './budget-ui'
import type { BudgetUiPort } from './budget-ui-context'

// What the budget screen is looking at. It outlives the page because two things outside the page read and
// move it: the phone's band names the month and the second-tap sheet picks the
// month. State held in the page component would be three copies that disagree after the first tap.
export class BudgetView {
  constructor(private readonly budget: BudgetUiPort) {}

  readonly walletId = ref<string>()
  readonly reportOpen = ref(false)
  readonly reportWalletId = ref<string>()
  readonly wallet = computed(() => {
    const accounts = this.budget.data.value.accounts
    return accounts.length === 1 ? accounts[0] : accounts.find((account) => account.id === (this.reportWalletId.value ?? this.walletId.value))
  })

  private returnSection: BudgetSection = 'overview'
  readonly month = ref(localMonth())
  readonly range = ref<DateRange | null>(null)
  readonly section = ref<BudgetSection>('overview')
  readonly balanceCurrency = ref('')
  readonly currencies = computed(() =>
    this.wallet.value ? [this.wallet.value.currency] : [...new Set(this.budget.data.value.accounts.map((account) => account.currency))],
  )
  readonly displayCurrency = computed(() =>
    this.currencies.value.includes(this.balanceCurrency.value) ? this.balanceCurrency.value : this.currencies.value[0],
  )
  readonly reportingCurrency = computed(
    () =>
      this.wallet.value?.currency ??
      this.budget.data.value.accounts.find((account) => account.includeInBalance)?.currency ??
      this.currencies.value[0],
  )
  readonly filter = ref<TransactionFilter>({})
  readonly journal = reactive<JournalCriteria>({ query: '', filter: {} })
  private readonly detailJournal = reactive<JournalCriteria>({ query: '', filter: {} })
  get activeJournal(): JournalCriteria {
    return this.section.value === 'transactions' && Object.keys(this.filter.value).length ? this.detailJournal : this.journal
  }
  readonly statistic = ref<'income' | 'expense' | null>(null)
  readonly statisticCurrency = ref<string>()
  readonly newKind = ref<TransactionKind | undefined>()
  readonly newAccountId = ref<string | undefined>()
  readonly accountOpen = ref(false)
  readonly transactionOpen = ref(false)
  readonly editing = shallowRef<BudgetTransaction | undefined>()

  addTransaction(kind?: TransactionKind, accountId?: string): void {
    this.newKind.value = kind
    this.newAccountId.value = accountId
    this.editing.value = undefined
    this.transactionOpen.value = true
  }

  editTransaction(transaction: BudgetTransaction): void {
    this.editing.value = transaction
    this.transactionOpen.value = true
  }

  selectWallet(id?: string): void {
    if (this.wallet.value?.id === id) return
    this.walletId.value = id
    if (this.wallet.value) delete this.journal.filter.currency
    if (this.statistic.value || Object.keys(this.filter.value).length) this.navigate('overview')
  }

  navigate(section: BudgetSection): void {
    this.reportOpen.value = false
    this.reportWalletId.value = undefined
    this.section.value = section
    this.filter.value = {}
    this.statistic.value = null
  }

  showStatistics(kind: 'income' | 'expense', currency?: string): void {
    this.section.value = 'overview'
    this.statisticCurrency.value = currency
    this.statistic.value = kind
    this.filter.value = {}
  }

  showTransactions(filter: TransactionFilter): void {
    this.detailJournal.query = ''
    this.detailJournal.filter = {}
    this.returnSection = this.section.value
    this.filter.value = filter
    this.section.value = 'transactions'
  }

  back(): void {
    this.filter.value = {}
    this.section.value = this.returnSection
  }

  // A month is shown by the two sections that have one; picking it from anywhere else would change what
  // is not on screen.
  showMonth(month: string): void {
    this.range.value = null
    this.month.value = month
    if (this.section.value !== 'overview' && this.section.value !== 'transactions') this.section.value = 'overview'
  }

  showRange(range: DateRange): void {
    this.month.value = range.start.slice(0, 7)
    this.range.value = range
  }
}

const views = new WeakMap<BudgetUiPort, BudgetView>()

export function budgetView(budget: BudgetUiPort): BudgetView {
  let view = views.get(budget)
  if (view == null) {
    view = new BudgetView(budget)
    views.set(budget, view)
  }
  return view
}

export function spentLabel(expenses: { currency: string; amount: number }[]): string {
  if (expenses.length === 0) return t('month.nothingSpent')
  if (expenses.length > 1) return t('month.currencyCount', { count: expenses.length })
  return money(expenses[0].amount, expenses[0].currency)
}

export async function refreshBudget(budget: BudgetUiPort, logger: Pick<Logger, 'error'>): Promise<void> {
  try {
    await budget.refresh()
  } catch (cause) {
    logger.error('[budget] could not refresh budget data', cause)
    toaster.create({ title: t('refresh.loadFailed'), description: errorMessage(cause), type: 'error' })
  }
}

// The month the page stands on, as the second line of Budget's row in "Open or switch to".
export function budgetSummary(budget: BudgetUiPort): string | undefined {
  return budget.status.value === 'ready' ? monthName(budgetView(budget).month.value) : undefined
}

export function budgetBar(budget: BudgetUiPort): ObjectBar | null {
  if (budget.status.value !== 'ready') return null
  const view = budgetView(budget)
  const data = budget.data.value
  const month = view.month.value
  const wallet = view.wallet.value
  const monthData = wallet ? { ...data, transactions: data.transactions.filter((entry) => entry.accountId === wallet.id) } : data
  const spent = isValidMonth(month)
    ? budgetMonths(monthData, month)
        .flatMap((year) => year.months)
        .find((entry) => entry.month === month)
    : undefined
  const section = view.section.value
  if (section === 'accounts' || section === 'categories' || section === 'places') {
    return {
      icon: section === 'accounts' ? 'lu:wallet' : section === 'categories' ? 'lu:tags' : 'lu:map-pin',
      name: t(`${section}.title`),
    }
  }
  return { icon: 'lu:calendar', name: monthName(month), sub: spent == null ? undefined : spentLabel(spent.expenses) }
}

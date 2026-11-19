import type { Logger } from '@arxhub/logger'
import type { ObjectBar } from '@arxhub/plugin-shell'
import { toaster } from '@arxhub/uikit/hooks'
import { computed, reactive, ref, shallowRef } from 'vue'
import { t } from '../i18n/messages'
import { accountBalance, type BudgetTransaction, type TransactionKind } from '../model'
import { monthName } from '../months'
import {
  type BudgetSection,
  type DateRange,
  displayDay,
  errorMessage,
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
  readonly pageActions = shallowRef<ObjectBar['actions']>()
  readonly searching = ref(false)
  readonly reportOpen = ref(false)
  // An open report can show all wallets (null), or inherit the journal selection (undefined).
  readonly reportWalletId = ref<string | null>()
  readonly wallet = computed(() => {
    const accounts = this.budget.data.value.accounts
    const id = this.reportWalletId.value === undefined ? this.walletId.value : this.reportWalletId.value
    return accounts.length === 1 ? accounts[0] : accounts.find((account) => account.id === id)
  })

  private returnSection: BudgetSection = 'overview'
  readonly month = ref(localMonth())
  readonly range = ref<DateRange | null>(null)
  readonly section = ref<BudgetSection>('overview')
  readonly balanceHidden = ref(false)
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
    this.searching.value = false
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
  const wallet = view.wallet.value
  const section = view.section.value
  if (section === 'accounts' || section === 'categories' || section === 'places') {
    return {
      icon: section === 'accounts' ? 'lu:wallet' : section === 'categories' ? 'lu:tags' : 'lu:map-pin',
      name: t(`${section}.title`),
      actions: view.pageActions.value,
    }
  }
  const range = view.range.value
  const period = range ? `${displayDay(range.start)} – ${displayDay(range.end)}` : monthName(view.month.value)
  if (!data.accounts.length) return { icon: 'lu:calendar', name: period }
  const root = !view.statistic.value && !Object.keys(view.filter.value).length
  return {
    icon: wallet?.icon ?? 'lu:wallet',
    name: wallet?.name ?? t('summary.allWallets'),
    sub: period,
    actions: view.pageActions.value,
    parts:
      root && data.accounts.length > 1
        ? {
            title: t('summary.wallets'),
            get items() {
              return [
                { id: '', title: t('summary.allWallets'), icon: 'lu:wallet', selected: !wallet },
                ...data.accounts.map((account) => {
                  const balance = money(accountBalance(data, account.id), account.currency)
                  return {
                    id: account.id,
                    title: account.name,
                    icon: account.icon,
                    subtitle: account.includeInBalance ? balance : `${balance} (${t('summary.excluded')})`,
                    selected: account.id === wallet?.id,
                  }
                }),
              ]
            },
            pick: (id) => {
              if (view.reportOpen.value) view.reportWalletId.value = id === (view.walletId.value ?? '') ? undefined : id || null
              else view.selectWallet(id || undefined)
            },
          }
        : undefined,
  }
}

import { reactive } from 'vue'
import { calculate, inputAmount, parseMinor } from './calculator'
import { fixtures, type Kind, type Transaction } from './fixtures'
import { t } from './messages'

// The fixture clock stays fixed when reviewing historical months.
const TODAY = '2026-10-25'

export type Overlay =
  | ''
  | 'choose'
  | 'edit'
  | 'amount'
  | 'calculator'
  | 'category'
  | 'account'
  | 'recipient'
  | 'more'
  | 'delete'
  | 'discard'
  | 'newAccount'
  | 'newCategory'
  | 'balance'
export function createPrototype(empty = false) {
  const state = reactive({
    ...fixtures(empty),
    section: 'overview',
    month: '2026-10',
    currency: 'RUB',
    scope: '',
    historyCategory: null as string | null,
    statsKind: 'expense' as Kind,
    overlay: '' as Overlay,
    draft: null as Transaction | null,
    amount: '',
    expression: '',
    result: null as number | null,
    search: '',
    error: '',
    freshAmount: true,
    formName: '',
    formCurrency: 'RUB',
    formBalance: '0',
    createFrom: '' as Overlay,
    lastAccount: '',
    categorySelected: false,
    saved: false,
  })
  const account = (id: string) => state.accounts.find((entry) => entry.id === id)
  const category = (id: string | null) => state.categories.find((entry) => entry.id === id)
  const money = (minor: number, currency = state.currency) =>
    new Intl.NumberFormat(undefined, { style: 'currency', currency }).format(minor / 100)
  const balance = (id: string): number =>
    (account(id)?.opening ?? 0) +
    state.transactions.reduce(
      (total, entry) =>
        total +
        (entry.accountId === id ? (entry.kind === 'income' ? entry.amount : -entry.amount) : 0) +
        (entry.kind === 'transfer' && entry.toAccountId === id ? entry.amount : 0),
      0,
    )
  const inContext = () =>
    state.transactions.filter(
      (entry) =>
        entry.date.startsWith(state.month) &&
        account(entry.accountId)?.currency === state.currency &&
        (!state.scope || entry.accountId === state.scope || entry.toAccountId === state.scope),
    )
  const total = (kind: Kind) =>
    inContext()
      .filter((entry) => entry.kind === kind)
      .reduce((sum, entry) => sum + entry.amount, 0)
  const validDraft = () => {
    const draft = state.draft
    return (
      !!draft &&
      draft.amount > 0 &&
      Number.isSafeInteger(draft.amount) &&
      !!account(draft.accountId) &&
      (draft.kind !== 'transfer' ||
        (!!draft.toAccountId &&
          draft.toAccountId !== draft.accountId &&
          account(draft.toAccountId)?.currency === account(draft.accountId)?.currency))
    )
  }
  const existing = () => !!state.draft && state.transactions.some((entry) => entry.id === state.draft?.id)
  function persist() {
    if (!existing() || !validDraft() || !state.draft) return
    const index = state.transactions.findIndex((entry) => entry.id === state.draft?.id)
    state.transactions[index] = { ...state.draft }
    state.saved = true
  }
  function update(patch: Partial<Transaction>) {
    if (!state.draft) return
    Object.assign(state.draft, patch)
    persist()
  }
  function open(overlay: Overlay) {
    state.error = ''
    state.search = ''
    state.overlay = overlay
  }
  function start(kind: Kind, categoryId: string | null = null) {
    const source =
      account(state.scope) ??
      (account(state.lastAccount)?.currency === state.currency ? account(state.lastAccount) : undefined) ??
      state.accounts.find((entry) => entry.currency === state.currency) ??
      state.accounts[0]
    if (!source) {
      state.createFrom = ''
      open('newAccount')
      return
    }
    state.draft = {
      id: crypto.randomUUID(),
      kind,
      amount: 0,
      accountId: source.id,
      toAccountId: null,
      categoryId,
      title: '',
      description: '',
      date: TODAY,
      time: '',
    }
    state.categorySelected = categoryId !== null
    state.saved = false
    editAmount()
  }
  function edit(entry: Transaction) {
    state.draft = { ...entry }
    state.saved = true
    state.categorySelected = true
    open('edit')
  }
  function editAmount() {
    state.amount = state.draft?.amount ? inputAmount(state.draft.amount) : ''
    state.freshAmount = true
    open('amount')
  }
  function key(value: string) {
    if (state.overlay === 'calculator') {
      state.expression += value
      state.result = null
      return
    }
    if (state.freshAmount) state.amount = ''
    state.freshAmount = false
    if (value === '.' && state.amount.includes('.')) return
    state.amount += value === '.' && !state.amount ? '0.' : value
  }
  function erase() {
    if (state.overlay === 'calculator') {
      state.expression = state.expression.slice(0, -1)
      state.result = null
    } else {
      state.amount = state.freshAmount ? '' : state.amount.slice(0, -1)
      state.freshAmount = false
    }
  }
  function confirmAmount() {
    const amount = parseMinor(state.amount)
    if (amount === null) {
      state.error = t('invalidAmount')
      return
    }
    update({ amount })
    open(state.categorySelected || existing() ? 'edit' : 'category')
  }
  function chooseCategory(id: string | null) {
    update({ categoryId: id })
    state.categorySelected = true
    open('edit')
  }
  function chooseAccount(id: string) {
    if (state.overlay === 'recipient') update({ toAccountId: id })
    else {
      const source = account(id)
      if (!source) return
      update({
        accountId: id,
        ...(state.draft?.kind === 'transfer' &&
        (state.draft.toAccountId === id || account(state.draft.toAccountId ?? '')?.currency !== source.currency)
          ? { toAccountId: null }
          : {}),
      })
      state.lastAccount = id
    }
    open('edit')
  }
  function back() {
    state.error = ''
    switch (state.overlay) {
      case 'calculator':
        open('amount')
        break
      case 'newAccount':
      case 'newCategory':
        open(state.createFrom)
        break
      case 'amount':
      case 'category':
      case 'account':
      case 'recipient':
      case 'more':
      case 'delete':
      case 'discard':
        open('edit')
        break
      case 'edit':
        if (existing()) {
          persist()
          open('')
        } else open('discard')
        break
      default:
        open('')
    }
  }
  function add() {
    if (!validDraft() || !state.draft) {
      state.error = t('incompatible')
      return
    }
    state.transactions.unshift({ ...state.draft })
    state.lastAccount = state.draft.accountId
    open('')
  }
  function duplicate() {
    if (!state.draft || !existing() || state.overlay !== 'more') return
    const { fiscal: _fiscal, ...copy } = state.draft
    state.transactions.unshift({ ...copy, id: crypto.randomUUID(), date: TODAY })
    open('')
  }
  function remove() {
    state.transactions = state.transactions.filter((entry) => entry.id !== state.draft?.id)
    open('')
  }
  function evaluate() {
    try {
      state.result = calculate(state.expression)
      state.error = ''
    } catch {
      state.result = null
      state.error = t('invalidExpression')
    }
  }
  function useResult() {
    if (state.result !== null) {
      state.amount = inputAmount(state.result)
      state.freshAmount = true
      open('amount')
    }
  }
  function create(what: 'newAccount' | 'newCategory') {
    state.createFrom = state.overlay
    state.formName = ''
    state.formCurrency = state.currency
    state.formBalance = '0'
    open(what)
  }
  function saveEntity() {
    if (!state.formName.trim()) return
    const id = crypto.randomUUID()
    if (state.overlay === 'newAccount') {
      const opening = parseMinor(state.formBalance, false)
      if (opening === null) {
        state.error = t('invalidAmount')
        return
      }
      state.accounts.push({ id, name: state.formName.trim(), currency: state.formCurrency, opening })
      if (state.createFrom === 'account') chooseAccount(id)
      else if (state.createFrom === 'recipient') {
        state.draft && update({ toAccountId: id })
        open('edit')
      } else {
        state.section = 'accounts'
        open('')
      }
    } else {
      state.categories.push({ id, name: state.formName.trim(), icon: 'lu:tag' })
      if (state.createFrom === 'category') chooseCategory(id)
      else open('')
    }
  }
  function adjustBalance() {
    state.formBalance = inputAmount(balance(state.scope))
    open('balance')
  }
  function balanceDelta() {
    const value = parseMinor(state.formBalance, false)
    return value === null ? null : value - balance(state.scope)
  }
  function saveBalance() {
    const delta = balanceDelta()
    if (delta === null) {
      state.error = t('invalidAmount')
      return
    }
    if (delta)
      state.transactions.unshift({
        id: crypto.randomUUID(),
        kind: delta > 0 ? 'income' : 'expense',
        amount: Math.abs(delta),
        accountId: state.scope,
        toAccountId: null,
        categoryId: null,
        title: t('adjustment'),
        description: '',
        date: TODAY,
        time: '',
      })
    open('')
  }
  function navigate(section: string) {
    state.section = section
    state.scope = ''
    state.historyCategory = null
  }
  const title = () =>
    state.overlay === 'edit'
      ? t(existing() ? 'edit' : 'new')
      : state.overlay === 'choose'
        ? t('new')
        : state.overlay === 'delete'
          ? t('deleteConfirm')
          : state.overlay === 'discard'
            ? t('discard')
            : state.overlay === 'balance'
              ? t('currentBalance')
              : state.overlay === 'newAccount'
                ? t('createAccount')
                : state.overlay === 'newCategory'
                  ? t('createCategory')
                  : state.overlay
                    ? t(state.overlay)
                    : ''
  return {
    state,
    account,
    category,
    money,
    balance,
    inContext,
    total,
    existing,
    validDraft,
    update,
    open,
    start,
    edit,
    editAmount,
    key,
    erase,
    confirmAmount,
    chooseCategory,
    chooseAccount,
    back,
    add,
    duplicate,
    remove,
    evaluate,
    useResult,
    create,
    saveEntity,
    adjustBalance,
    balanceDelta,
    saveBalance,
    navigate,
    title,
  }
}
export type Prototype = ReturnType<typeof createPrototype>

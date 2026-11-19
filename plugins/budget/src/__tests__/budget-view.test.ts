import { describe, expect, it } from 'vitest'
import { type BudgetTransaction, validateBudget } from '../model'
import { visibleTransactions } from '../ui/budget-ui'

const data = validateBudget({
  version: 2,
  accounts: [
    { id: 'a', name: 'Cash', currency: 'USD', openingBalance: 0 },
    { id: 'b', name: 'Bank', currency: 'USD', openingBalance: 0 },
    { id: 'c', name: 'Euros', currency: 'EUR', openingBalance: 0 },
  ],
  categories: [],
  places: [],
  transactions: [],
})
const transaction: BudgetTransaction = {
  id: 'expense',
  accountId: 'a',
  categoryId: null,
  kind: 'expense',
  amount: 100,
  date: '2026-11-04',
  time: null,
  title: '',
  note: '',
  toAccountId: null,
  placeId: null,
  items: [],
  attachments: [],
  fiscalReceipt: null,
}
const entries = {
  ...data,
  transactions: [
    transaction,
    { ...transaction, id: 'transfer', kind: 'transfer' as const, toAccountId: 'b', time: '10:00' },
    { ...transaction, id: 'eur', accountId: 'c', time: '11:00' },
    { ...transaction, id: 'old', date: '2026-10-31' },
  ],
}
describe('budget view projection', () => {
  it('keeps month and currency separate and sorts local time without timezone conversion', () => {
    expect(visibleTransactions(entries, '2026-11', 'USD').map((entry) => entry.id)).toEqual(['transfer', 'expense'])
  })
  it('shows incoming transfers when inspecting their receiving account', () => {
    expect(visibleTransactions(entries, '2026-11', '', { accountId: 'b' }).map((entry) => entry.id)).toEqual(['transfer'])
  })
  it('drills into uncategorized expenses without mixing transfers or currencies', () => {
    expect(
      visibleTransactions(entries, '2026-11', '', { categoryId: null, kind: 'expense', currency: 'USD' }).map((entry) => entry.id),
    ).toEqual(['expense'])
  })
  it('filters a custom period inclusively across months', () => {
    expect(visibleTransactions(entries, '2026-11', 'USD', {}, { start: '2026-10-31', end: '2026-11-04' }).map((entry) => entry.id))
      .toEqual(['transfer', 'expense', 'old'])
  })
})

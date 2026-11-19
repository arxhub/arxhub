import { describe, expect, it } from 'vitest'
import { type BudgetTransaction, validateBudget } from '../model'
import { indexJournal, searchJournal, transactionAmount, visibleTransactions } from '../ui/budget-ui'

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
  it('searches transfer destinations, notes, receipt items and amounts only inside the supplied rows', () => {
    const receipt = { ...transaction, note: 'Поездка', items: [{ id: 'tea', name: 'Мёд', quantity: '1', unitPrice: 100, total: 100 }] }
    expect(searchJournal(indexJournal([receipt], entries), '  МЕД   поездка 1.00 ')).toEqual([receipt])
    expect(searchJournal(indexJournal(entries.transactions, entries), 'BANK cash').map((entry) => entry.id)).toEqual(['transfer'])
    expect(searchJournal(indexJournal([receipt], entries), 'Bank')).toEqual([])
    const incoming = visibleTransactions(entries, '2026-11', '', { accountId: 'b' })
    expect(searchJournal(indexJournal(incoming, entries, 'b'), transactionAmount(incoming[0]!, 'USD', 'b'))).toEqual(incoming)
    expect(visibleTransactions(entries, '2026-11', '', { categoryId: null }).map((entry) => entry.id)).toEqual(['eur', 'expense'])
  })
  it('filters a custom period inclusively across months', () => {
    expect(visibleTransactions(entries, '2026-11', 'USD', {}, { start: '2026-10-31', end: '2026-11-04' }).map((entry) => entry.id)).toEqual([
      'transfer',
      'expense',
      'old',
    ])
  })
})

import { describe, expect, it } from 'vitest'
import { accountBalance, categoryTotals, monthlyTotals, parseBudget, serializeBudget, validateBudget } from '../model'

const legacy = {
  version: 2,
  accounts: [{ id: 'a', name: 'Cash', currency: 'USD', openingBalance: 100 }],
  categories: [{ id: 'c', name: 'Food', kind: 'expense' }],
  places: [],
  transactions: [],
}
const transaction = {
  id: 't',
  accountId: 'a',
  categoryId: null,
  kind: 'expense',
  amount: 25,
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

describe('budget v3', () => {
  it('migrates legacy records deterministically and writes only v3', () => {
    const data = validateBudget(legacy)
    expect(data.version).toBe(3)
    expect(data.accounts[0]).toMatchObject({ icon: 'lu:wallet', tone: 'gray', order: 0, includeInBalance: true })
    expect(data.categories[0]).not.toHaveProperty('kind')
    expect(parseBudget(serializeBudget(data))).toEqual(data)
  })
  it('accepts uncategorized expense and validates new stored fields strictly', () => {
    const data = validateBudget({ ...validateBudget(legacy), transactions: [transaction] })
    expect(accountBalance(data, 'a')).toBe(75)
    expect(() => validateBudget({ ...data, transactions: [{ ...transaction, time: '24:00' }] })).toThrow()
    const { title: _, ...incomplete } = transaction
    expect(() => validateBudget({ ...data, transactions: [incomplete] })).toThrow()
  })
  it('moves balances atomically and excludes transfers from monthly spending', () => {
    const data = validateBudget(legacy)
    data.accounts.push({ ...data.accounts[0], id: 'b', openingBalance: 0 })
    const moved = validateBudget({ ...data, transactions: [{ ...transaction, kind: 'transfer', toAccountId: 'b' }] })
    expect(accountBalance(moved, 'a')).toBe(75)
    expect(accountBalance(moved, 'b')).toBe(25)
    expect(monthlyTotals(moved, '2026-11')).toEqual([])
    expect(() => validateBudget({ ...moved, accounts: [data.accounts[0], { ...data.accounts[1], currency: 'EUR' }] })).toThrow()
    expect(() => validateBudget({ ...moved, transactions: [{ ...moved.transactions[0], toAccountId: 'a' }] })).toThrow()
  })
})

it('preserves all legacy purchase details without inventing titles or times', () => {
  const { title: _, time: __, toAccountId: ___, ...old } = transaction
  const data = validateBudget({
    ...legacy,
    transactions: [
      { ...old, categoryId: 'c', note: ' original note ', items: [{ id: 'i', name: 'Tea', quantity: '2', unitPrice: 10, total: 20 }] },
    ],
  })
  expect(data.transactions[0]).toMatchObject({
    title: '',
    time: null,
    toAccountId: null,
    note: ' original note ',
    items: [{ id: 'i', name: 'Tea', quantity: '2', unitPrice: 10, total: 20 }],
  })
})

it('separates common-category income/expense and nullable category IDs', () => {
  const data = validateBudget(legacy)
  data.categories.push({ ...data.categories[0], id: 'null' })
  const entries = validateBudget({
    ...data,
    transactions: [
      { ...transaction, id: 'expense', amount: 100 },
      { ...transaction, id: 'income', kind: 'income', amount: 20 },
      { ...transaction, id: 'named', categoryId: 'null', amount: 10 },
    ],
  })
  expect(categoryTotals(entries, '2026-11', 'expense')).toEqual([
    { categoryId: null, currency: 'USD', amount: 100 },
    { categoryId: 'null', currency: 'USD', amount: 10 },
  ])
  expect(categoryTotals(entries, '2026-11', 'income')).toEqual([{ categoryId: null, currency: 'USD', amount: 20 }])
  expect(() =>
    validateBudget({
      ...data,
      transactions: [
        { ...transaction, id: 'big-expense', amount: Number.MAX_SAFE_INTEGER },
        { ...transaction, id: 'big-income', kind: 'income', amount: Number.MAX_SAFE_INTEGER },
      ],
    }),
  ).not.toThrow()
})

it('migrates legacy place categories and validates v3 place associations', () => {
  const oldPlace = { id: 'shop', name: 'Shop', latitude: null, longitude: null }
  const migrated = validateBudget({ ...legacy, places: [oldPlace] })
  expect(migrated.places[0].categoryId).toBeNull()
  const linked = validateBudget({ ...migrated, places: [{ ...oldPlace, categoryId: 'c' }] })
  expect(parseBudget(serializeBudget(linked)).places[0].categoryId).toBe('c')
  expect(() => validateBudget({ ...migrated, places: [oldPlace] })).toThrow(/categoryId/)
  expect(() => validateBudget({ ...migrated, places: [{ ...oldPlace, categoryId: 'missing' }] })).toThrow(/missing category/)
})

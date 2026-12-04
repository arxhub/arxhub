import { describe, expect, it } from 'vitest'
import { calculate, parseMinor } from './calculator'
import { createPrototype } from './controller'

describe('prototype calculator', () => {
  it('keeps decimal arithmetic exact and rounds once', () => {
    expect(calculate('2*(3+4)')).toBe(1400)
    expect(calculate('0.1+0.2')).toBe(30)
    expect(calculate('1/3*3')).toBe(100)
    expect(calculate('1.005')).toBe(101)
    for (const expression of ['1/0', '2-3', '2+', '(2*3', 'alert(1)', '99999999999999999999999999'])
      expect(() => calculate(expression)).toThrow()
    for (const amount of ['0', '-1', '1.001', '9007199254740992', 'x']) expect(parseMinor(amount)).toBeNull()
  })
})

describe('prototype interactions', () => {
  it('keeps remembered accounts within the selected currency', () => {
    const c = createPrototype()
    c.state.lastAccount = 'card'
    c.state.currency = 'USD'
    c.start('expense')
    expect(c.state.draft?.accountId).toBe('usd')
  })
  it('adds without optional fields and retains confirmed amount on cancel', () => {
    const c = createPrototype()
    c.start('expense')
    c.state.amount = '125.50'
    c.confirmAmount()
    expect(c.state.overlay).toBe('category')
    c.chooseCategory(null)
    c.editAmount()
    c.key('9')
    expect(c.state.amount).toBe('9')
    c.back()
    c.editAmount()
    c.key('.')
    expect(c.state.amount).toBe('0.')
    c.back()
    c.editAmount()
    c.erase()
    expect(c.state.amount).toBe('')
    c.back()
    expect(c.state.draft?.amount).toBe(12550)
    c.add()
    expect(c.state.transactions[0]).toMatchObject({ amount: 12550, title: '', categoryId: null })
  })
  it('keeps a transfer atomic and out of income/expense totals', () => {
    const c = createPrototype()
    const income = c.total('income'),
      expense = c.total('expense')
    const card = c.balance('card'),
      cash = c.balance('cash')
    c.start('transfer')
    c.state.amount = '500'
    c.confirmAmount()
    c.chooseCategory(null)
    c.open('recipient')
    c.chooseAccount('card')
    expect(c.validDraft()).toBe(false)
    c.open('recipient')
    c.chooseAccount('usd')
    expect(c.validDraft()).toBe(false)
    c.open('recipient')
    c.chooseAccount('cash')
    c.add()
    expect(c.balance('card')).toBe(card - 50000)
    expect(c.balance('cash')).toBe(cash + 50000)
    expect(c.total('income')).toBe(income)
    expect(c.total('expense')).toBe(expense)
  })
  it('autosaves edits, cancels amount working copies, and duplicates once without fiscal identity', () => {
    const c = createPrototype()
    const original = c.state.transactions.find((entry) => entry.id === 'groceries')
    if (!original) throw new Error('Missing fixture')
    c.edit(original)
    expect(c.state.overlay).toBe('edit')
    c.update({ title: 'Changed' })
    expect(c.state.transactions.find((entry) => entry.id === original.id)?.title).toBe('Changed')
    c.open('more')
    c.duplicate()
    c.duplicate()
    expect(c.state.transactions).toHaveLength(5)
    expect(c.state.transactions[0].fiscal).toBeUndefined()
    expect(c.state.transactions[0].photo).toBe(true)
    expect(c.state.transactions.find((entry) => entry.id === original.id)?.fiscal).toBe(original.fiscal)
  })
  it('selects an inline-created category and previews a balance adjustment', () => {
    const c = createPrototype()
    c.start('expense')
    c.state.amount = '1'
    c.confirmAmount()
    c.create('newCategory')
    c.state.formName = 'New'
    c.saveEntity()
    expect(c.state.overlay).toBe('edit')
    expect(c.category(c.state.draft?.categoryId ?? null)?.name).toBe('New')
    c.state.scope = 'cash'
    const before = c.balance('cash')
    c.adjustBalance()
    c.state.formBalance = ((before - 10000) / 100).toFixed(2)
    expect(c.balanceDelta()).toBe(-10000)
    c.saveBalance()
    expect(c.state.transactions[0]).toMatchObject({ kind: 'expense', amount: 10000 })
  })
})

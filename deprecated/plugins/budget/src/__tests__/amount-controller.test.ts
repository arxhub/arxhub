import { expect, it } from 'vitest'
import { appendAmountKey, stepAfterAmount, stepAfterPlace } from '../ui/amount-controller'

it('starts a new number after a result, but continues arithmetic from the result', () => {
  expect(appendAmountKey('2+3', '7', '5.00')).toBe('7')
  expect(appendAmountKey('2+3', '*', '5.00')).toBe('5.00*')
  expect(appendAmountKey('2+3', 'backspace', '5.00')).toBe('5.0')
  expect(appendAmountKey('', '.', null)).toBe('0.')
  expect(appendAmountKey('12', 'backspace', null)).toBe('1')
})

it('asks a new or uncategorized place for its category before the amount', () => {
  expect(stepAfterPlace(null)).toBe('category')
  expect(stepAfterPlace('food')).toBe('amount')
  expect(stepAfterAmount('expense', false, true)).toBe('details')
  expect(stepAfterAmount('expense', false, false)).toBe('category')
  expect(stepAfterAmount('income', false, false)).toBe('category')
  expect(stepAfterAmount('transfer', false, false)).toBe('details')
  expect(stepAfterAmount('expense', true, false)).toBe('details')
})

import { describe, expect, it } from 'vitest'
import { calculate } from '../calculator'

describe('exact currency calculator', () => {
  it('honours precedence, parentheses and decimal arithmetic', () => {
    expect(calculate('2*(3+4)', 'RUB')).toBe(1400)
    expect(calculate('0.1 + 0,2', 'RUB')).toBe(30)
    expect(calculate('1/3*3', 'RUB')).toBe(100)
  })
  it('rounds once using the currency precision', () => {
    expect(calculate('1/8', 'RUB')).toBe(13)
    expect(calculate('1/8', 'KWD')).toBe(125)
    expect(calculate('3/2', 'JPY')).toBe(2)
  })
  it('rejects zero, negative, incomplete, overflowing and non-arithmetic input', () => {
    for (const value of ['1/0', '0', '-2', '2+', '(2', '2foo', '90071992547410', '1'.repeat(201)]) {
      expect(() => calculate(value, 'RUB')).toThrow()
    }
  })
})

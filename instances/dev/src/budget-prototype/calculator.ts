// Exact rational arithmetic; round once, when a positive result becomes two-decimal fixture money.
type Fraction = { n: bigint; d: bigint }
export function calculate(expression: string): number {
  const source = expression.replaceAll(',', '.').replaceAll(' ', '')
  let at = 0
  function atom(): Fraction {
    if (source[at] === '+' || source[at] === '-') {
      const sign = source[at++] === '-' ? -1n : 1n
      const value = atom()
      return { n: value.n * sign, d: value.d }
    }
    if (source[at] === '(') {
      at++
      const value = sum()
      if (source[at++] !== ')') throw new Error('parenthesis')
      return value
    }
    const token = /^(\d+(?:\.\d+)?)/.exec(source.slice(at))?.[0]
    if (!token || token.length > 32) throw new Error('number')
    at += token.length
    const [whole, fraction = ''] = token.split('.')
    return { n: BigInt(whole + fraction), d: 10n ** BigInt(fraction.length) }
  }
  function product(): Fraction {
    let value = atom()
    while (source[at] === '*' || source[at] === '/') {
      const op = source[at++]
      const right = atom()
      if (op === '/' && right.n === 0n) throw new Error('zero')
      value = op === '*' ? { n: value.n * right.n, d: value.d * right.d } : { n: value.n * right.d, d: value.d * right.n }
    }
    return value
  }
  function sum(): Fraction {
    let value = product()
    while (source[at] === '+' || source[at] === '-') {
      const op = source[at++]
      const right = product()
      value = { n: value.n * right.d + (op === '+' ? 1n : -1n) * right.n * value.d, d: value.d * right.d }
    }
    return value
  }
  if (source.length > 200) throw new Error('length')
  const value = sum()
  if (at !== source.length || value.n === 0n || value.n > 0n !== value.d > 0n) throw new Error('positive')
  const n = (value.n < 0n ? -value.n : value.n) * 100n
  const d = value.d < 0n ? -value.d : value.d
  const minor = n / d + ((n % d) * 2n >= d ? 1n : 0n)
  if (minor <= 0n || minor > BigInt(Number.MAX_SAFE_INTEGER)) throw new Error('range')
  return Number(minor)
}
export function parseMinor(value: string, positive = true): number | null {
  if (!/^[+-]?\d+(?:[.,]\d{1,2})?$/.test(value.trim())) return null
  const normalized = value.trim().replace(',', '.')
  const negative = normalized.startsWith('-')
  const [whole, fraction = ''] = normalized.replace(/^[+-]/, '').split('.')
  const minor = (BigInt(whole) * 100n + BigInt(fraction.padEnd(2, '0'))) * (negative ? -1n : 1n)
  if (minor > BigInt(Number.MAX_SAFE_INTEGER) || minor < BigInt(Number.MIN_SAFE_INTEGER) || (positive && minor <= 0n)) return null
  return Number(minor)
}
export function inputAmount(minor: number): string {
  const value = BigInt(minor)
  const magnitude = value < 0n ? -value : value
  return `${value < 0n ? '-' : ''}${magnitude / 100n}.${(magnitude % 100n).toString().padStart(2, '0')}`
}

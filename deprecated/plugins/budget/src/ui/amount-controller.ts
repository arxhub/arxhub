export function appendAmountKey(value: string, key: string, result: string | null): string {
  const base = result === null ? value : /^[\d.]$/.test(key) ? '' : result
  if (key === 'backspace') return base.slice(0, -1)
  if (key === '.' && base === '') return '0.'
  return base + key
}

export function stepAfterPlace(categoryId: string | null): 'category' | 'amount' {
  return categoryId === null ? 'category' : 'amount'
}

export function stepAfterAmount(kind: 'expense' | 'income' | 'transfer', editing: boolean, categoryChosen: boolean): 'details' | 'category' {
  return editing || kind === 'transfer' || (kind === 'expense' && categoryChosen) ? 'details' : 'category'
}

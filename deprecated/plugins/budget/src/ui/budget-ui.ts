import { describeError, formatDate, locale } from '@arxhub/i18n'
import { t } from '../i18n/messages'
import type { BudgetData, BudgetTransaction } from '../model'
import { currencyDigits, formatAmount } from '../money'

export type BudgetSection = 'overview' | 'transactions' | 'accounts' | 'categories' | 'places'
export interface DateRange {
  start: string
  end: string
}

export function localDate(now = new Date()): string {
  const year = String(now.getFullYear()).padStart(4, '0')
  const month = String(now.getMonth() + 1).padStart(2, '0')
  const day = String(now.getDate()).padStart(2, '0')
  return `${year}-${month}-${day}`
}

// A stored day (YYYY-MM-DD) is a calendar day, not an instant: read as a UTC day so no timezone moves it.
export function displayDay(day: string, options: Intl.DateTimeFormatOptions = { day: 'numeric', month: 'short' }): string {
  return formatDate(`${day}T00:00:00Z`, { ...options, timeZone: 'UTC' })
}

export function localMonth(now = new Date()): string {
  return localDate(now).slice(0, 7)
}

export function moveMonth(month: string, delta: number): string {
  if (!isValidMonth(month)) return month
  const [year, index] = month.split('-').map(Number)
  const absolute = year * 12 + index - 1 + delta
  const movedYear = Math.floor(absolute / 12)
  if (movedYear < 1 || movedYear > 9999) return month
  const movedMonth = (absolute % 12) + 1
  return `${String(movedYear).padStart(4, '0')}-${String(movedMonth).padStart(2, '0')}`
}

export function canMoveMonth(month: string, delta: number): boolean {
  return moveMonth(month, delta) !== month
}

export function isValidMonth(month: string): boolean {
  return /^(?!0000)\d{4}-(0[1-9]|1[0-2])$/.test(month)
}

export function amountInput(minor: number, currency: string): string {
  const digits = currencyDigits(currency)
  const scale = 10n ** BigInt(digits)
  const signed = BigInt(minor)
  const magnitude = signed < 0n ? -signed : signed
  const whole = magnitude / scale
  if (digits === 0) return `${signed < 0n ? '-' : ''}${whole}`
  const fraction = (magnitude % scale).toString().padStart(digits, '0')
  return `${signed < 0n ? '-' : ''}${whole}.${fraction}`
}

export function accountCurrency(data: BudgetData, accountId: string): string {
  return data.accounts.find((account) => account.id === accountId)?.currency ?? 'RUB'
}

export function errorMessage(error: unknown): string {
  return describeError(error)?.message || (error instanceof Error ? error.message : String(error))
}

// Money in the interface language; reading `locale()` makes a template calling it follow a switch.
export function money(minor: number, currency: string): string {
  return formatAmount(minor, currency, locale())
}

export function transactionAmount(transaction: BudgetTransaction, currency: string, accountId?: string): string {
  if (transaction.kind === 'transfer' && accountId) {
    const outgoing = transaction.accountId === accountId
    return (outgoing ? '−' : '+') + money(transaction.amount, currency)
  }
  const prefix = transaction.kind === 'income' ? '+' : ''
  return prefix + money(transaction.kind === 'expense' ? -transaction.amount : transaction.amount, currency)
}

export interface TransactionFilter {
  currency?: string
  accountId?: string
  categoryId?: string | null
  kind?: 'income' | 'expense' | 'transfer'
}

export interface JournalCriteria {
  query: string
  filter: TransactionFilter
}

function normalizeSearch(text: string): string {
  return text.normalize('NFKC').toLocaleLowerCase(locale()).replaceAll('ё', 'е').replaceAll('−', '-')
}

// The journal caches these strings across keystrokes. Formatting money belongs here, once per row.
export function indexJournal(entries: BudgetTransaction[], data: BudgetData, accountId?: string) {
  const accounts = new Map(data.accounts.map((account) => [account.id, account]))
  const categories = new Map(data.categories.map((category) => [category.id, category.name]))
  const places = new Map(data.places.map((place) => [place.id, place.name]))
  return entries.map((entry) => {
    const account = accounts.get(entry.accountId)
    const decimal = account && amountInput(entry.amount, account.currency)
    const fields = [
      entry.title,
      entry.note,
      entry.date,
      entry.time,
      t(`common.${entry.kind}`),
      account?.name,
      account?.currency,
      entry.toAccountId && accounts.get(entry.toAccountId)?.name,
      entry.categoryId ? categories.get(entry.categoryId) : entry.kind !== 'transfer' && t('common.uncategorized'),
      entry.placeId && places.get(entry.placeId),
      ...entry.items.map((item) => item.name),
      account && transactionAmount(entry, account.currency, accountId),
      decimal,
      decimal?.replace('.', ','),
    ]
    return { entry, text: normalizeSearch(fields.filter(Boolean).join(' ')) }
  })
}

export function searchJournal(index: ReturnType<typeof indexJournal>, query: string): BudgetTransaction[] {
  const words = normalizeSearch(query).trim().split(/\s+/)
  return index.filter((row) => words.every((word) => row.text.includes(word))).map((row) => row.entry)
}

export function visibleTransactions(
  data: BudgetData,
  month: string,
  currency = '',
  filter: TransactionFilter = {},
  range: DateRange | null = null,
) {
  return data.transactions
    .filter(
      (entry) =>
        (range ? entry.date >= range.start && entry.date <= range.end : entry.date.startsWith(`${month}-`)) &&
        (!(filter.currency || currency) || accountCurrency(data, entry.accountId) === (filter.currency || currency)) &&
        (!filter.accountId || entry.accountId === filter.accountId || entry.toAccountId === filter.accountId) &&
        (filter.categoryId === undefined || (entry.kind !== 'transfer' && entry.categoryId === filter.categoryId)) &&
        (!filter.kind || entry.kind === filter.kind),
    )
    .toSorted((left, right) => right.date.localeCompare(left.date) || (right.time ?? '').localeCompare(left.time ?? ''))
}

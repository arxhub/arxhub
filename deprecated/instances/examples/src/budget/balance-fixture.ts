import { accountBalance, type BudgetAccount, type BudgetData } from '@arxhub/plugin-budget'

export type BalanceScenario = 'overview' | 'single' | 'banks' | 'many' | 'missing' | 'portfolio'

export function extraBalanceAccounts(scenario?: BalanceScenario): BudgetAccount[] {
  if (!scenario || scenario === 'single') return []
  const secondBank: BudgetAccount = {
    id: 'second-bank',
    name: 'Т-Банк',
    currency: 'RUB',
    openingBalance: scenario === 'banks' || scenario === 'overview' ? 1450000 : 1550000,
    icon: 'lu:credit-card',
    tone: 'amber',
    order: 1,
    includeInBalance: true,
  }
  if (scenario === 'banks') return [secondBank]
  const accounts: BudgetAccount[] = [
    secondBank,
    {
      id: 'reserve',
      name: 'Резерв на поездки',
      currency: 'EUR',
      openingBalance: 10000,
      icon: 'lu:plane',
      tone: 'green',
      order: 1,
      includeInBalance: true,
    },
    {
      id: 'dollars',
      name: 'Долларовый счёт',
      currency: 'USD',
      openingBalance: 10000,
      icon: 'lu:banknote',
      tone: 'blue',
      order: 2,
      includeInBalance: true,
    },
    {
      id: 'deposit',
      name: 'Вклад',
      currency: 'RUB',
      openingBalance: 500000,
      icon: 'lu:landmark',
      tone: 'purple',
      order: 3,
      includeInBalance: false,
    },
  ]
  if (scenario === 'many' || scenario === 'portfolio') {
    const extra = scenario === 'portfolio' ? ['CHF', 'GBP', 'CAD', 'BTC', 'ETH'] : ['CHF', 'GBP', 'CAD', 'PLN', 'SEK']
    for (const currency of extra) {
      accounts.push({
        id: currency,
        name: `Счёт в ${currency}`,
        currency,
        openingBalance: currency === 'CHF' ? -123456789012 : 12500,
        icon: 'lu:wallet',
        tone: 'cyan',
        order: accounts.length + 1,
        includeInBalance: true,
      })
    }
  }
  return accounts
}

export function addJournalMonth(data: BudgetData) {
  data.categories.push(
    { id: 'transport', name: 'Транспорт', icon: 'lu:car', tone: 'blue', order: 1 },
    { id: 'leisure', name: 'Досуг', icon: 'lu:coffee', tone: 'amber', order: 2 },
    { id: 'home', name: 'Дом', icon: 'lu:house', tone: 'cyan', order: 3 },
    { id: 'work', name: 'Работа', icon: 'lu:briefcase', tone: 'green', order: 4 },
  )
  const entries = [
    ['04', '09:12', 'Такси до вокзала', 'transport', 35000],
    ['07', '18:40', 'Хлеб и молоко', 'food', 12500],
    ['10', '12:15', 'Подписка на музыку', 'leisure', 49900],
    ['14', '19:05', 'Продукты на неделю', 'food', 75000],
    ['17', '10:30', 'Кофе с собой', 'leisure', 32000],
    ['20', '08:15', 'Проезд в метро', 'transport', 11000],
    ['24', '17:20', 'Лампа для стола', 'home', 86000],
    ['28', '13:45', 'Обед в столовой', 'food', 48600],
  ] as const
  const common = { ...data.transactions[0], placeId: null, note: '' }
  for (const [day, time, title, categoryId, amount] of entries) {
    data.transactions.push({ ...common, id: `purchase-${day}`, date: `2026-07-${day}`, time, title, categoryId, amount })
  }
  data.transactions.push(
    { ...common, id: 'payment', kind: 'income', title: 'Оплата за проект', amount: 200000, date: '2026-07-08', categoryId: 'work' },
    { ...common, id: 'consultation', kind: 'income', title: 'Консультация', amount: 350000, date: '2026-07-26', categoryId: 'work' },
    {
      ...common,
      id: 'transfer',
      kind: 'transfer',
      title: '',
      amount: 100000,
      date: '2026-07-22',
      categoryId: null,
      toAccountId: 'second-bank',
    },
  )
}

// These demo currencies all have 100 minor units. Quotes are whole RUB per currency unit.
const rubQuotes: Readonly<Partial<Record<string, bigint>>> = {
  RUB: 1n,
  EUR: 100n,
  USD: 80n,
  CHF: 90n,
  GBP: 110n,
  CAD: 55n,
  PLN: 20n,
  SEK: 8n,
}

export function estimateFixtureBalance(data: BudgetData, target: string, scenario: BalanceScenario) {
  const included = data.accounts.filter((account) => account.includeInBalance)
  const quote = (currency: string) => (scenario === 'missing' && currency === 'USD' ? undefined : rubQuotes[currency])
  const targetQuote = quote(target)
  const missing = new Set<string>()
  if (!targetQuote) missing.add(target)
  let rubMinor = 0n
  for (const account of included) {
    const rate = quote(account.currency)
    if (rate) rubMinor += BigInt(accountBalance(data, account.id)) * rate
    else missing.add(account.currency)
  }
  if (!targetQuote || missing.size) return { missing: [...missing] }
  const amount = roundedQuote(rubMinor, targetQuote)
  return amount === undefined ? null : { amount, converted: true }
}

function roundedQuote(value: bigint, divisor: bigint) {
  const magnitude = value < 0n ? -value : value
  const rounded = (magnitude * 2n + divisor) / (divisor * 2n)
  const amount = Number(value < 0n ? -rounded : rounded)
  return Number.isSafeInteger(amount) ? amount : undefined
}

export function convertFixtureAmount(minor: number, from: string, to: string, scenario: BalanceScenario) {
  if (scenario === 'missing' && (from === 'USD' || to === 'USD')) return
  const source = rubQuotes[from]
  const target = rubQuotes[to]
  if (source && target) return roundedQuote(BigInt(minor) * source, target)
}

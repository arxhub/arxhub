export type Kind = 'expense' | 'income' | 'transfer'
export interface Account {
  id: string
  name: string
  currency: string
  opening: number
}
export interface Category {
  id: string
  name: string
  icon: string
}
export interface Transaction {
  id: string
  kind: Kind
  amount: number
  accountId: string
  toAccountId: string | null
  categoryId: string | null
  title: string
  description: string
  date: string
  time: string
  fiscal?: string
  photo?: boolean
}
export function fixtures(empty = false) {
  const accounts: Account[] = empty
    ? []
    : [
        { id: 'card', name: 'Основная карта для повседневных покупок и совместных семейных расходов', currency: 'RUB', opening: 1250000 },
        { id: 'cash', name: 'Наличные', currency: 'RUB', opening: 180000 },
        { id: 'usd', name: 'Travel savings', currency: 'USD', opening: 95000 },
      ]
  const categories: Category[] = empty
    ? []
    : [
        { id: 'food', name: 'Продукты и покупки для большой семьи на всю неделю', icon: 'lu:shopping-basket' },
        { id: 'salary', name: 'Работа', icon: 'lu:briefcase-business' },
        { id: 'coffee', name: 'Кофе', icon: 'lu:coffee' },
      ]
  const base = { description: '', time: '', date: '2026-10-25', toAccountId: null, categoryId: null, title: '' }
  const transactions: Transaction[] = empty
    ? []
    : [
        { ...base, id: 'salary', kind: 'income', amount: 8500000, accountId: 'card', categoryId: 'salary', title: 'Зарплата' },
        {
          ...base,
          id: 'groceries',
          kind: 'expense',
          amount: 12550,
          accountId: 'card',
          categoryId: 'food',
          title: 'Покупки на неделю',
          fiscal: '928244030083 / 4231 / 142539812',
          photo: true,
        },
        { ...base, id: 'coffee', kind: 'expense', amount: 35000, accountId: 'cash' },
        { ...base, id: 'transfer', kind: 'transfer', amount: 100000, accountId: 'card', toAccountId: 'cash' },
      ]
  return { accounts, categories, transactions }
}

import type { Meta, StoryObj } from '@storybook/vue3-vite'
import BudgetExample from '../../budget/BudgetExample.vue'
import ExampleFrame from '../../ExampleFrame.vue'

const meta = {
  id: 'plugins-budget-mobile',
  title: 'Mobile/Plugins/budget',
  tags: ['plugin:budget'],
  globals: { viewport: { value: 'mobile2', isRotated: false } },
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, BudgetExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="mobile"><BudgetExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { name: 'Обзор бюджета', render: render({ balanceScenario: 'overview' }) }
export const Portfolio: Story = { name: 'Обзор восьми валют', render: render({ balanceScenario: 'portfolio' }) }
export const Empty: Story = { render: render({ state: 'empty' }) }
export const Failure: Story = { render: render({ state: 'error' }) }
export const Opening: Story = { render: render({ state: 'opening' }) }
export const Accounts: Story = { render: render({ section: 'accounts' }) }
export const Categories: Story = { render: render({ section: 'categories' }) }
export const Places: Story = { render: render({ section: 'places' }) }
export const Transactions: Story = { render: render({ section: 'transactions' }) }
export const AccountNew: Story = { render: render({ surface: 'account' }) }
export const AccountEdit: Story = { render: render({ surface: 'account', editing: true }) }
export const CategoryNew: Story = { render: render({ surface: 'category' }) }
export const CategoryEdit: Story = { render: render({ surface: 'category', editing: true }) }
export const TransactionNew: Story = { name: 'Новая операция', render: render({ surface: 'transaction', balanceScenario: 'overview' }) }
export const CheckoutExpense: Story = { name: 'Расход у кассы', render: render({ quickExpenseEntry: true, balanceScenario: 'overview' }) }
export const TransactionEdit: Story = { render: render({ surface: 'transaction', editing: true }) }
export const Navigation: Story = { render: render({ surface: 'nav' }) }
export const Months: Story = { render: render({ surface: 'months' }) }

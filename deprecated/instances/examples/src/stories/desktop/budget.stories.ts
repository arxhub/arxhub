import type { Meta, StoryObj } from '@storybook/vue3-vite'
import BudgetExample from '../../budget/BudgetExample.vue'
import ExampleFrame from '../../ExampleFrame.vue'

const meta = {
  id: 'plugins-budget-desktop',
  title: 'Desktop/Plugins/budget',
  tags: ['plugin:budget'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, BudgetExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="desktop"><BudgetExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { name: 'Обзор бюджета', render: render({ balanceScenario: 'overview' }) }
export const Reconciliation: Story = { name: 'Сверка остатка', render: render({ surface: 'reconciliation' }) }
// Keep direct review links and regression fixtures while the sidebar presents one overview.
export const BalanceOverview: Story = { tags: ['!dev'], name: 'Остаток и счета', render: render({ balanceScenario: 'overview' }) }
export const BalanceSingle: Story = { tags: ['!dev'], name: 'Остаток · один кошелёк', render: render({ balanceScenario: 'single' }) }
export const BalanceBanks: Story = { tags: ['!dev'], name: 'Остаток · два банка в RUB', render: render({ balanceScenario: 'banks' }) }
export const BalanceMany: Story = { tags: ['!dev'], name: 'Остаток · восемь валют', render: render({ balanceScenario: 'many' }) }
export const BalanceMissing: Story = { tags: ['!dev'], name: 'Остаток · нет курса', render: render({ balanceScenario: 'missing' }) }
export const Empty: Story = { render: render({ balanceScenario: 'banks', state: 'empty' }) }
export const Failure: Story = { render: render({ balanceScenario: 'banks', state: 'error' }) }
export const Opening: Story = { render: render({ balanceScenario: 'banks', state: 'opening' }) }
export const Accounts: Story = { render: render({ section: 'accounts' }) }
export const Categories: Story = { render: render({ section: 'categories' }) }
export const Places: Story = { render: render({ section: 'places' }) }
export const Transactions: Story = { render: render({ section: 'transactions' }) }
export const AccountNew: Story = { render: render({ surface: 'account' }) }
export const AccountEdit: Story = { render: render({ surface: 'account', editing: true }) }
export const CategoryNew: Story = { render: render({ surface: 'category' }) }
export const CategoryEdit: Story = { render: render({ surface: 'category', editing: true }) }
export const TransactionNew: Story = { render: render({ surface: 'transaction' }) }
export const TransactionEdit: Story = { render: render({ surface: 'transaction', editing: true }) }
export const Navigation: Story = { render: render({ surface: 'nav' }) }
export const Months: Story = { render: render({ surface: 'months' }) }

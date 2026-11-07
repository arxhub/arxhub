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
export const Populated: Story = { render: render({}) }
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
export const TransactionNew: Story = { render: render({ surface: 'transaction' }) }
export const TransactionEdit: Story = { render: render({ surface: 'transaction', editing: true }) }
export const Navigation: Story = { render: render({ surface: 'nav' }) }
export const Months: Story = { render: render({ surface: 'months' }) }

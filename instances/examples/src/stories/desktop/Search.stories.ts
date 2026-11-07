import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import SearchExample from '../../search/SearchExample.vue'

const meta = {
  id: 'plugin-search-desktop',
  title: 'Desktop/Поиск',
  tags: ['plugin:search'],
  component: SearchExample,
  render: (args) => ({
    components: { ExampleFrame, SearchExample },
    setup: () => ({ args }),
    template: '<ExampleFrame frame="desktop"><SearchExample v-bind="args" /></ExampleFrame>',
  }),
} satisfies Meta<typeof SearchExample>
export default meta
type Story = StoryObj<typeof meta>
export const Search: Story = { name: 'Поиск', args: { surface: 'search' } }
export const Results: Story = { name: 'Результаты', args: { surface: 'finder' } }
export const Empty: Story = { name: 'Ничего не найдено', args: { surface: 'finder', state: 'empty' } }
export const QueryError: Story = { name: 'Ошибка поиска', args: { surface: 'finder', state: 'query-error' } }
export const Opening: Story = { name: 'Индекс открывается', args: { state: 'opening' } }
export const Failed: Story = { name: 'Индекс недоступен', args: { state: 'failed' } }
export const Console: Story = { name: 'SQL-консоль', args: { surface: 'console' } }
export const ConsoleError: Story = { name: 'SQL: отказ', args: { surface: 'console', state: 'query-error' } }
export const Settings: Story = { name: 'Настройки индекса', args: { surface: 'settings' } }
export const SettingsError: Story = { name: 'Настройки недоступны', args: { surface: 'settings', state: 'failed' } }

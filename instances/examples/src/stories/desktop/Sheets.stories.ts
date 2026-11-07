import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/EditorsExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Desktop/Таблицы', tags: ['plugin:sheets'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Populated: Story = {
  name: 'Таблица с формулами',
  render: renderPlugin('desktop', Surface, { kind: 'sheets', state: 'populated' }),
}
export const Empty: Story = { name: 'Пустая таблица', render: renderPlugin('desktop', Surface, { kind: 'sheets', state: 'empty' }) }
export const ReadFailure: Story = { name: 'Ошибка чтения', render: renderPlugin('desktop', Surface, { kind: 'sheets', state: 'error' }) }
